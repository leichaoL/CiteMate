//! 让 eframe 的交换链进入合成树的前景，后台模糊不会采到正文和按钮。
use eframe::egui_wgpu::{WgpuSetupCreateNew, WgpuSetupExisting};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    pin::Pin,
    sync::Arc,
};
use wgpu::{
    custom::{
        DispatchInstance, DispatchSurface, EnumerateAdapterFuture, InstanceInterface,
        RequestAdapterFuture,
    },
    SurfaceTargetUnsafe,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateSurfaceHandle, COMPOSITIONOBJECT_READ, COMPOSITIONOBJECT_WRITE,
};

#[derive(Debug)]
struct Redirect {
    core: DispatchInstance,
    surface: Option<Arc<OwnedHandle>>,
}

impl InstanceInterface for Redirect {
    fn new(desc: wgpu::InstanceDescriptor) -> Self {
        Self {
            core: DispatchInstance::Core(Arc::new(InstanceInterface::new(desc))),
            surface: None,
        }
    }

    unsafe fn create_surface(
        &self,
        target: SurfaceTargetUnsafe,
    ) -> Result<DispatchSurface, wgpu::CreateSurfaceError> {
        let target = match (&self.surface, target) {
            (
                Some(handle),
                SurfaceTargetUnsafe::RawHandle {
                    raw_window_handle: raw_window_handle::RawWindowHandle::Win32(_),
                    ..
                },
            ) => SurfaceTargetUnsafe::SurfaceHandle(handle.as_raw_handle()),
            (_, target) => target,
        };
        // 主窗口的句柄由 run_native 外层持有，晚于最后一帧和交换链释放。
        unsafe { self.core.create_surface(target) }
    }
    fn request_adapter(
        &self,
        options: &wgpu::RequestAdapterOptions<'_, '_>,
    ) -> Pin<Box<dyn RequestAdapterFuture>> {
        self.core.request_adapter(options)
    }
    fn poll_all_devices(&self, wait: bool) -> bool {
        self.core.poll_all_devices(wait)
    }
    fn wgsl_language_features(&self) -> wgpu::WgslLanguageFeatures {
        self.core.wgsl_language_features()
    }
    fn enumerate_adapters(&self, backends: wgpu::Backends) -> Pin<Box<dyn EnumerateAdapterFuture>> {
        self.core.enumerate_adapters(backends)
    }
}

pub(super) fn create() -> anyhow::Result<(WgpuSetupExisting, Arc<OwnedHandle>)> {
    let opts = WgpuSetupCreateNew::without_display_handle();
    let mut desc = opts.instance_descriptor;
    anyhow::ensure!(
        desc.backends.contains(wgpu::Backends::DX12),
        "当前选择的图形后端不包括 DX12"
    );
    desc.backends = wgpu::Backends::DX12;
    let raw = unsafe {
        DCompositionCreateSurfaceHandle(
            (COMPOSITIONOBJECT_READ | COMPOSITIONOBJECT_WRITE) as u32,
            None,
        )
    }?;
    let surface = Arc::new(unsafe { OwnedHandle::from_raw_handle(raw.0) });
    let mut redirect = Redirect::new(desc);
    redirect.surface = Some(surface.clone());
    let instance = wgpu::Instance::from_custom(redirect);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: opts.power_preference,
        ..Default::default()
    }))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&(opts.device_descriptor)(&adapter)))?;
    Ok((
        WgpuSetupExisting {
            instance,
            adapter,
            device,
            queue,
        },
        surface,
    ))
}
