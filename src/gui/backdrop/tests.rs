use super::*;
use crate::gui::preferences::{BLUR_STEP, MAX_BLUR};
use eframe::egui_wgpu::{RenderState, WgpuSetup};

#[test]
#[ignore = "需要 Windows 合成器和 DX12 显卡，无需创建桌面窗口"]
fn live_blur_and_foreground_resize() -> anyhow::Result<()> {
    let (config, session) = Session::start();
    let scene = session.0.as_ref().map_err(|s| anyhow::anyhow!("{s}"))?;
    assert_eq!(scene.root.Children()?.Count()?, 2);
    let blur = &scene.blur;
    let front = scene
        .root
        .Children()?
        .into_iter()
        .map(|v| v.cast::<SpriteVisual>().unwrap())
        .find(|v| *v != blur.sprite)
        .unwrap();
    let brush: windows::UI::Composition::CompositionSurfaceBrush = front.Brush()?.cast()?;
    assert_eq!(
        brush.Stretch()?,
        windows::UI::Composition::CompositionStretch::Fill
    );
    assert!(!blur.sprite.IsVisible()?);
    for n in 1..=(MAX_BLUR / BLUR_STEP) as u32 {
        let value = n as f32 * BLUR_STEP;
        blur.set(value, n == 1)?;
        let mut actual = 0.;
        assert_eq!(
            blur.values.TryGetScalar(&blur.amount, &mut actual)?,
            windows::UI::Composition::CompositionGetValueStatus::Succeeded
        );
        assert!(blur.sprite.IsVisible()?);
        assert_eq!(actual, value);
    }
    blur.set(0., true)?;
    assert!(!blur.sprite.IsVisible()?);
    let WgpuSetup::Existing(setup) = &config.wgpu_setup else {
        panic!("没有使用合成表面")
    };
    let handle = scene._handle.as_raw_handle();
    // 表面在会话持有的句柄之前释放。
    let surface = unsafe {
        setup
            .instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::SurfaceHandle(handle))
    }?;
    let state = pollster::block_on(RenderState::create(
        &config,
        &setup.instance,
        Some(&surface),
        Default::default(),
    ))?;
    let adapter = &state.adapter;
    let dev = &state.device;
    let queue = &state.queue;
    println!(
        "adapter {} {:?}",
        adapter.get_info().name,
        surface.get_capabilities(adapter).alpha_modes
    );
    for (w, h) in [(128, 108), (634, 360), (128, 108), (256, 216), (178, 480)] {
        let mut cfg = surface.get_default_config(adapter, w, h).unwrap();
        cfg.format = state.target_format;
        cfg.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        surface.configure(dev, &cfg);
        println!("configured {w}x{h} {:?}", cfg.format);
        let tex = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            e => anyhow::bail!("frame {e:?}"),
        };
        let mut enc = dev.create_command_encoder(&Default::default());
        let view = tex.texture.create_view(&Default::default());
        enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        queue.submit([enc.finish()]);
        queue.present(tex);
        println!("presented");
    }
    Ok(())
}
