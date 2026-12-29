//! Windows 在透明客户区底部模糊窗后内容。上层只合成应用输出，不回读桌面。
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    os::windows::io::{AsRawHandle, OwnedHandle},
    sync::Arc,
};
use windows::{
    core::{Interface, HSTRING},
    Foundation::Numerics::Vector2,
    System::DispatcherQueueController,
    Win32::{
        Foundation::{BOOL, HANDLE, HWND},
        Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED},
        System::WinRT::{
            Composition::{ICompositorDesktopInterop, ICompositorInterop},
            CreateDispatcherQueueController, DispatcherQueueOptions, RoInitialize, RoUninitialize,
            DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, RO_INIT_SINGLETHREADED,
        },
    },
    UI::Composition::{
        CompositionPropertySet, Compositor, ContainerVisual, Desktop::DesktopWindowTarget,
        SpriteVisual,
    },
};
mod effect;
mod surface;
#[cfg(test)]
mod tests;

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

#[derive(Clone)]
struct Blur {
    sprite: SpriteVisual,
    values: CompositionPropertySet,
    amount: HSTRING,
}

impl Blur {
    fn set(&self, value: f32, switch: bool) -> windows::core::Result<()> {
        if value > 0. {
            self.values.InsertScalar(&self.amount, value)?;
        }
        if switch {
            self.sprite.SetIsVisible(value > 0.)?;
        }
        Ok(())
    }
}

struct Scene {
    root: ContainerVisual,
    blur: Blur,
    compositor: Compositor,
    _controller: DispatcherQueueController,
    _apartment: Apartment,
    _handle: Arc<OwnedHandle>,
}

impl Scene {
    fn new(handle: Arc<OwnedHandle>) -> anyhow::Result<Self> {
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }?;
        let apartment = Apartment;
        let controller = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })
        }?;
        let compositor = Compositor::new()?;
        let full = Vector2 { X: 1., Y: 1. };
        let root = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(full)?;
        let blur = compositor.CreateSpriteVisual()?;
        blur.SetRelativeSizeAdjustment(full)?;
        let brush = effect::build(&compositor)?;
        let values = brush.Properties()?;
        blur.SetBrush(&brush)?;
        blur.SetIsVisible(false)?;
        root.Children()?.InsertAtBottom(&blur)?;

        let interop: ICompositorInterop = compositor.cast()?;
        let pixels =
            unsafe { interop.CreateCompositionSurfaceForHandle(HANDLE(handle.as_raw_handle())) }?;
        let front = compositor.CreateSpriteVisual()?;
        front.SetRelativeSizeAdjustment(full)?;
        // 尺寸切换时旧帧短暂沿用。按新客户区铺满，避免两种宽高比之间露出后窗。
        let foreground = compositor.CreateSurfaceBrushWithSurface(&pixels)?;
        foreground.SetStretch(windows::UI::Composition::CompositionStretch::Fill)?;
        front.SetBrush(&foreground)?;
        root.Children()?.InsertAtTop(&front)?;
        let blur = Blur {
            sprite: blur,
            values,
            amount: effect::AMOUNT.into(),
        };
        Ok(Self {
            root,
            blur,
            compositor,
            _controller: controller,
            _apartment: apartment,
            _handle: handle,
        })
    }
}

// 会话在 run_native 返回后释放，确保表面句柄和合成线程活得比交换链长。
pub(super) struct Session(Result<Scene, String>);

impl Session {
    pub(super) fn start() -> (eframe::WgpuConfiguration, Self) {
        match surface::create().and_then(|(setup, handle)| Ok((setup, Scene::new(handle)?))) {
            Ok((setup, scene)) => {
                let options = eframe::WgpuConfiguration {
                    wgpu_setup: setup.into(),
                    ..Default::default()
                }
                .with_surface_config(eframe::SurfaceConfig::LOW_LATENCY);
                (options, Self(Ok(scene)))
            }
            Err(error) => (renderer(), Self(Err(format!("{error:#}")))),
        }
    }

    pub(super) fn attach(&self, cc: &eframe::CreationContext<'_>) -> anyhow::Result<Window> {
        let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else {
            anyhow::bail!("缺少 Win32 窗口句柄")
        };
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        let layer = match &self.0 {
            Ok(scene) => {
                let interop: ICompositorDesktopInterop = scene.compositor.cast()?;
                let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false) }?;
                target.SetRoot(&scene.root)?;
                Ok((target, scene.blur.clone()))
            }
            Err(reason) => Err(reason.clone()),
        };
        Ok(Window {
            hwnd,
            layer,
            last: None,
        })
    }
}

pub(super) struct Window {
    hwnd: HWND,
    layer: Result<(DesktopWindowTarget, Blur), String>,
    last: Option<f32>,
}

impl Window {
    pub(super) fn fixed_reason(&self) -> Option<&str> {
        self.layer.as_ref().err().map(String::as_str)
    }

    pub(super) fn update(&mut self, value: f32) -> anyhow::Result<()> {
        if self.last == Some(value) {
            return Ok(());
        }
        let enabled = value > 0.;
        let switch = self.last.map(|v| v > 0.) != Some(enabled);
        match &self.layer {
            Ok((_, blur)) => blur.set(value, switch)?,
            Err(_) => apply_system(self.hwnd, enabled)?,
        }
        if switch {
            transitions(self.hwnd, enabled)?;
        }
        self.last = Some(value);
        Ok(())
    }
}

pub(super) fn renderer() -> eframe::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    // DX12 直连 HWND 的交换链忽略透明度。使用支持预乘透明度的合成表面。
    setup
        .instance_descriptor
        .backend_options
        .dx12
        .presentation_system = eframe::wgpu::Dx12SwapchainKind::DxgiFromVisual;
    eframe::WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
    .with_surface_config(eframe::SurfaceConfig::LOW_LATENCY)
}

fn apply_system(hwnd: HWND, enable: bool) -> anyhow::Result<()> {
    use windows::{
        core::{s, w},
        Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    };
    #[repr(C)]
    struct Attribute {
        attribute: i32,
        data: *const [i32; 4],
        length: usize,
    }
    type Apply = unsafe extern "system" fn(HWND, *const Attribute) -> BOOL;
    let user = unsafe { GetModuleHandleW(w!("user32.dll")) }?;
    let proc = unsafe { GetProcAddress(user, s!("SetWindowCompositionAttribute")) }
        .ok_or_else(|| anyhow::anyhow!("系统缺少 SetWindowCompositionAttribute"))?;
    // user32 的导出使用系统调用约定。策略与参数只在同步调用期间借用。
    let apply = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Apply>(proc) };
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: i32 = 4;
    const WCA_ACCENT_POLICY: i32 = 19;
    // 保留极低的非零色调，不叠加系统边框。应用本身控制透光度。
    let state = if enable {
        ACCENT_ENABLE_ACRYLICBLURBEHIND
    } else {
        0
    };
    let accent = [state, 0, 0x01FFFFFF, 0];
    let attr = Attribute {
        attribute: WCA_ACCENT_POLICY,
        data: &accent,
        length: size_of_val(&accent),
    };
    anyhow::ensure!(
        unsafe { apply(hwnd, &attr) }.as_bool(),
        "系统未接受窗口背景模糊请求"
    );
    Ok(())
}

fn transitions(hwnd: HWND, enable: bool) -> anyhow::Result<()> {
    // 系统缩放动画会短暂停用背景模糊，只在模糊开启时跳过此窗口的过渡。
    let immediate = BOOL::from(enable);
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            std::ptr::from_ref(&immediate).cast(),
            size_of_val(&immediate) as u32,
        )?;
    }
    Ok(())
}
