//! 无窗口复用正式渲染器和自绘标题栏，不读取桌面、用户偏好或真实文稿。
use super::Caption;
use crate::gui::*;
use eframe::{
    egui_wgpu::{RenderState, ScreenDescriptor},
    wgpu,
};
use egui::{vec2, Theme};
use image::RgbaImage;

fn render(rs: &RenderState, ctx: &egui::Context, mut out: egui::FullOutput) -> RgbaImage {
    let size = ctx.viewport_rect().size() * out.pixels_per_point;
    let (width, height) = (size.x.round() as u32, size.y.round() as u32);
    let target = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let (device, queue) = (&rs.device, &rs.queue);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("glass test"),
        size: target,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: rs.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
    let screen = ScreenDescriptor {
        size_in_pixels: [width, height],
        pixels_per_point: out.pixels_per_point,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = rs.renderer.write();
    for (id, deltas) in &out.textures_delta.set {
        for data in deltas {
            renderer.update_texture(device, queue, *id, data);
        }
    }
    let commands = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
    }
    let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(height),
        mapped_at_creation: false,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                bytes_per_row: Some(stride),
                ..Default::default()
            },
        },
        target,
    );
    queue.submit(commands.into_iter().chain([encoder.finish()]));
    for id in &out.textures_delta.free {
        renderer.free_texture(id);
    }
    out.textures_delta.clear();
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = slice.get_mapped_range().unwrap();
    let bytes = data
        .chunks_exact(stride as usize)
        .flat_map(|r| r[..4 * width as usize].iter().copied())
        .collect();
    RgbaImage::from_raw(width, height, bytes).unwrap()
}

fn sample_manuscript() -> PathBuf {
    let paragraphs = [
        "公共交通与社区步行可达性研究",
        "摘要　从家门口到车站要走多久？本文考察步行路径、街道连通性与社区公共服务之间的关系。我们沿日常出行路线记录居民等待信号灯、穿过街区和抵达站台的时间，以比较地图距离相近的社区在实际使用上的差别。研究将步行时间分为连续行走与沿途等候两个部分，逐段比较各次行程。复杂路口附近的居民有时会选择距离更长却更便于通行的小路。本文从这些具体的路线选择出发，讨论街区尺度上的公共交通改善措施。",
        "一、问题的提出",
        "以车站为圆心绘制的服务圈，往往把近在街道对面的住宅和沿街直达站台的住宅划入同一范围。已有研究（林远，2021）关注车站与住宅的直线距离。周宁（2022）将街道交叉口纳入分析，发现相邻街区的居民常常选择不同的步行路线。以河道两侧的住宅为例，两栋楼在地图上的间距很小，但最近的行人过桥处可能位于街区另一端。访谈中有居民提到，下雨时他们还会沿有屋檐的街道绕行。",
        "同一路段在一天中也有不同的使用条件。学校开放侧门时，居民可沿河岸直接抵达车站。侧门关闭以后，行人需绕到街区南端。街道开放时间与出行时段之间的关系也见于另一项社区观察（罗欣，2019）。如果只记录车站与住宅之间的距离，就很难分析每天早晚反复出现的通行差异。为此，我们将道路的开放时间与到达路口的时刻一并写入调查表，并请住户标出日常通行的出入口。",
        "二、研究设计",
        "我们从河岸两侧选取三个街区，在每个社区选择靠近主街、临近支路和位于街区内部的住宅作为起点。各组沿居民惯用的路线步行，分别记录出门、到达路口、通过路口和抵达车站的时刻。样本分布见表一。为保持比较口径一致，步行终点设在乘客实际候车的站牌前，起点设在住宅单元的出口。每次出发前，记录员都会先到达现场，检查人行道和相邻路口是否有施工围挡。",
        "参照许晨和梁秋（2020）的做法，我们将路线分成连续行走与原地等待两部分。两位记录员在相同时间独立出发，完成后核对时间与路线。遇到临时施工时，记录员标出绕行起点，并在施工结束后按原方案重新测量。最后将同一路段在各时段的通行时间排列在一起，分别标出穿越道路和沿街步行的用时。记录表还保留了沿途需要上下台阶、短距离折返和等待电梯的位置，便于核对居民提出的特殊情况。",
        "为识别步行环境的影响，调查同时记录路面的平整程度、沿途座椅、过街设施和遮阴情况。每条路线分别在工作日和休息日重复观察。关于沿街界面与步行体验之间的联系，可参见陈禾（2023）的讨论。",
        "三、结果与讨论",
        "在沿河街区，绕行主要发生在桥梁出入口。在靠近学校的街区，等候时间集中在早高峰的两个路口。对照各组路线可以看到，两地居民对同一段距离的感受差别，部分来自行人抵达路口时所处的信号周期。",
        "在住宅区北面增设一处通道，可以缩短前往车站的步行距离。对接近车站的家庭来说，改善路口通行条件的作用可能更大。后续研究可进一步记录雨天与夜间出行，比较这些变化能否持续。",
        "参考文献",
        "林远，2020，《城市空间与公共交通》，《城市研究》第2期。",
        "周宁，2022，《社区街道与步行路径》，《发展研究》第6期。",
        "许晨、梁秋，2020，《街区空间与出行时间》，《城市研究》第3期。",
        "陈禾，2024，《沿街环境与社区步行》，《交通研究》第1期。",
        "白川，2018，《步行网络的空间结构》，《交通研究》第5期。",
    ];
    test_frame::manuscript(
        &paragraphs
            .iter()
            .map(|t| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>"))
            .collect::<String>(),
    )
}

fn input(time: f64, event: egui::Event, dragging: bool) -> egui::RawInput {
    let mut input = egui::RawInput {
        time: Some(time),
        events: vec![event],
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(1080., 840. + super::HEIGHT),
        )),
        ..Default::default()
    };
    if dragging {
        input.hovered_files.push(egui::HoveredFile {
            path: Some("虚构稿.docx".into()),
            ..Default::default()
        });
    }
    input
}

// 在光带、纯色和预览条纹上分别切换折射强度，排除描边或阴影带来的差异。
fn check_refraction(
    rs: &RenderState,
    ctx: &egui::Context,
    app: &ReferenceCheckerApp,
    time: &mut f64,
    page: &str,
) {
    let rect = egui::Rect::from_center_size(egui::pos2(540., 466.), vec2(488., 438.));
    let mut surface = |refract: bool, stripes: bool| {
        *time += 0.25;
        let out = ctx.run_ui(input(*time, egui::Event::PointerGone, false), |root| {
            app.paint_backdrop(root);
            if stripes {
                app.optics.as_ref().unwrap().preview(root, |ui| {
                    for x in (0..1080).step_by(80) {
                        let band =
                            egui::Rect::from_min_size(egui::pos2(x as f32, 0.), vec2(40., 872.));
                        ui.painter().rect_filled(band, 0., egui::Color32::BLACK);
                        ui.painter().rect_filled(
                            band.translate(vec2(40., 0.)),
                            0.,
                            egui::Color32::WHITE,
                        );
                    }
                });
            }
            let mut style = match page {
                "home" => glass::landing_style(
                    root.visuals().dark_mode,
                    56.,
                    0.,
                    app.display.background_image,
                ),
                "results" => glass::reading_style(root),
                _ => unreachable!(),
            };
            if !refract {
                style.refraction = 0.;
            }
            egui_glass::paint_glass(root, rect, &style);
        });
        render(rs, ctx, out)
    };
    let static_changed = surface(false, false) != surface(true, false);
    assert_eq!(
        static_changed, app.display.background_image,
        "背景取样与开关不符"
    );
    let flat = surface(false, true);
    let lens = surface(true, true);
    let mut changed = 0;
    for (x, y, pixel) in lens.enumerate_pixels() {
        let before = flat.get_pixel(x, y);
        if pixel
            .0
            .into_iter()
            .zip(before.0)
            .any(|(a, b)| a.abs_diff(b) >= 2)
        {
            let p = egui::pos2(x as f32, y as f32);
            assert!(
                rect.expand(1.).contains(p) && !rect.shrink(48.).contains(p),
                "{p:?}"
            );
            changed += 1;
        }
    }
    println!("{page} · Refracted pixels {changed}");
    assert!(changed > 1000);
}

// 实际选稿页只改变折射位移。中心文案、图标、卡片外阴影必须逐像素相同。
fn compare_landing(tag: &str, picture: bool, flat: &RgbaImage, lens: &RgbaImage) {
    let mut strong = 0;
    let mut peak = 0;
    for (x, y, pixel) in lens.enumerate_pixels() {
        let base = flat.get_pixel(x, y);
        if pixel == base {
            continue;
        }
        assert!(picture, "{tag} 纯色底发生变化");
        assert!(
            (295..785).contains(&x) && (246..687).contains(&y),
            "{x}, {y}"
        );
        assert!(
            !(344..736).contains(&x) || !(295..637).contains(&y),
            "{x}, {y}"
        );
        let delta = (0..3).map(|i| pixel[i].abs_diff(base[i])).max().unwrap();
        peak = peak.max(delta);
        strong += usize::from(delta >= 8);
    }
    println!("{tag} · landing delta >= 8: {strong} pixels, peak {peak}");
    if picture {
        assert!(strong >= 850 && peak >= 24, "{tag} 选稿卡片边缘折射过弱");
    }
}

fn save_frame(path: std::path::PathBuf, mut img: RgbaImage) {
    let mut save = std::io::BufWriter::new(std::fs::File::create_new(path).unwrap());
    for pix in img.pixels_mut() {
        let [r, g, b, a] = pix.0;
        pix.0 = egui::Color32::from_rgba_premultiplied(r, g, b, a).to_srgba_unmultiplied();
    }
    img.write_to(&mut save, image::ImageFormat::Png).unwrap();
}

// 按需记录 30 fps 的预乘 RGBA 帧，供本机逐帧查看高光的移动。
fn motion(
    page: &str,
    path: PathBuf,
    time: &mut f64,
    mut frame: impl FnMut(egui::RawInput) -> RgbaImage,
) {
    use egui::{pos2, Event::PointerMoved};
    use std::io::Write;
    let file = std::fs::File::create_new(path).unwrap();
    let mut frames = zstd::stream::write::Encoder::new(file, 2).unwrap();
    let (mut from, path): (_, &[(egui::Pos2, usize, bool)]) = match page {
        "home" => (
            pos2(110., 450.),
            &[
                (pos2(334., 307.), 26, false),
                (pos2(721., 274.), 34, false),
                (pos2(758., 551.), 22, false),
                (pos2(544., 623.), 22, false),
                (pos2(1082., 490.), 24, false),
                (pos2(685., 467.), 24, true),
                (pos2(633., 500.), 13, true),
                (pos2(679., 498.), 15, false),
            ],
        ),
        "results" => (
            pos2(445., 126.),
            &[
                (pos2(183., 132.), 20, true),
                (pos2(305., 132.), 26, true),
                (pos2(82., 132.), 28, true),
                (pos2(212., 190.), 16, false),
            ],
        ),
        "settings" => (
            pos2(563., 362.),
            &[
                (pos2(482., 434.), 18, true),
                (pos2(368., 434.), 24, true),
                (pos2(270., 434.), 24, true),
                (pos2(482., 476.), 18, true),
                (pos2(270., 476.), 26, true),
                (pos2(368., 476.), 24, true),
                (pos2(267., 532.), 22, false),
            ],
        ),
        _ => unreachable!(),
    };
    for &(to, steps, action) in path {
        let click = page != "home" && action;
        // 到达后再按下，手势保持在点击距离内。
        let movement = if click { steps - 4 } else { steps };
        for i in 1..=steps {
            let t = i.min(movement) as f32 / movement as f32;
            let pos = from.lerp(to, t * t * (3. - 2. * t));
            *time += 1. / 30.;
            let mut events = input(*time, PointerMoved(pos), page == "home" && action);
            if click && (i == steps - 3 || i == steps) {
                events.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: i != steps,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            frames.write_all(frame(events).as_raw()).unwrap();
        }
        from = to;
    }
    frames.finish().unwrap();
}

// 只标出测试的输入坐标，不控制系统指针。
fn pointer(ctx: &egui::Context) {
    use egui::{Color32, Shape, Stroke};
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    let painter = ctx.layer_painter(egui::LayerId::debug());
    let stem = [p + vec2(6., 12.), p + vec2(11., 23.)];
    painter.line_segment(stem, Stroke::new(6., Color32::WHITE));
    painter.add(Shape::convex_polygon(
        vec![p, p + vec2(1., 20.), p + vec2(7., 14.), p + vec2(16., 13.)],
        Color32::BLACK,
        Stroke::new(1.4, Color32::WHITE),
    ));
    painter.line_segment(stem, Stroke::new(3., Color32::BLACK));
}

#[test]
#[ignore = "需要 wgpu 设备，按需生成本地画面对照"]
fn inspect_liquid_glass() {
    use glass::BackgroundPalette::{Apricot, Jade, Silver};
    let folder = PathBuf::from("verification").join(format!(
        "glass-frames-{}",
        time::OffsetDateTime::now_local()
            .unwrap()
            .format(time::macros::format_description!(
                "[year][month][day]-[hour][minute][second]-[subsecond digits:3]"
            ))
            .unwrap()
    ));
    std::fs::create_dir(&folder).unwrap();
    let config = backdrop::renderer();
    let instance = pollster::block_on(config.wgpu_setup.new_instance());
    let rs = pollster::block_on(RenderState::create(
        &config,
        &instance,
        None,
        Default::default(),
    ))
    .unwrap();
    assert_eq!(rs.target_format, wgpu::TextureFormat::Rgba8Unorm);
    println!(
        "Frames {} · {:?}",
        folder.display(),
        rs.adapter.get_info().name
    );
    let ctx = egui::Context::default();
    let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
    cc.wgpu_render_state = Some(rs.clone());
    let mut caption = Caption::with_window(&ctx, std::ptr::null_mut());
    let mut app = ReferenceCheckerApp {
        session: DocumentSession::default(),
        display: WindowAppearance {
            transparency: 26,
            blur: true,
            ..Default::default()
        },
        optics: Some(glass::Optics::new(&cc).unwrap()),
        reading: 16,
        ..Default::default()
    };
    let sample = sample_manuscript();
    let record = std::env::var("WRC_GLASS_MOTION");
    assert!(app.preference_path.is_none());
    let mut time = 0.;
    for (theme, tag, picture, palette) in [
        (Theme::Light, "light", true, Jade),
        (Theme::Dark, "dark", true, Jade),
        (Theme::Light, "silver-light", true, Silver),
        (Theme::Dark, "silver-dark", true, Silver),
        (Theme::Light, "apricot-light", true, Apricot),
        (Theme::Dark, "apricot-dark", true, Apricot),
        (Theme::Light, "plain-light", false, Apricot),
        (Theme::Dark, "plain-dark", false, Apricot),
    ] {
        app.display.background_image = picture;
        app.display.background_palette = palette;
        ctx.set_theme(theme);
        app.display.active_theme = theme;
        glass::set_effects(&ctx, false, true);
        apply_style(&ctx, theme);
        app.app_settings = false;
        app.session.screen = AppScreen::Setup;
        app.session.path.clear();
        app.session.result = None;
        app.display.transparency = 26;
        app.display.blur = true;
        let mut preview = None;
        let mut before_recolor = None;
        for page in [
            "home",
            "preview",
            "return",
            "recolor",
            "clear-preview",
            "clear-settings",
            "clear-palette",
            "restore-blur",
            "preview-switch",
            "switch",
            "hover",
            "drag",
            "options",
            "numbers",
            "results",
            "margin",
            "fulltext",
            "settings",
            "compact",
            "wide",
            "clear",
            "solid",
        ] {
            let frame_theme = if page == "switch" {
                Theme::from_dark_mode(theme == Theme::Light)
            } else {
                theme
            };
            ctx.set_theme(frame_theme);
            match page {
                "preview" | "preview-switch" | "clear-preview" => {
                    app.app_settings = false;
                    app.display.blur = page != "clear-preview";
                    app.display.background_palette = palette;
                    app.set_document_path(sample.clone());
                }
                "clear-settings" => app.app_settings = true,
                "restore-blur" => app.display.blur = true,
                "recolor" | "clear-palette" => {
                    app.display.background_palette = match palette {
                        Jade => Silver,
                        Silver => Apricot,
                        Apricot => Jade,
                    };
                }
                "return" | "switch" => app.set_document_path(PathBuf::new()),
                "options" => {
                    app.set_document_path(sample.clone());
                    app.settings_open = true;
                }
                "numbers" => {
                    app.form.citation_style = CitationStyle::Numeric;
                    app.form.numeric_delimiter = NumericDelimiter::Both;
                }
                "results" => {
                    app.form.citation_style = CitationStyle::Auto;
                    app.form.numeric_delimiter = NumericDelimiter::Bracket;
                    app.settings_open = false;
                    app.start_check();
                    let start = std::time::Instant::now();
                    while app.checking() {
                        assert!(start.elapsed().as_secs() < 20);
                        app.poll_job();
                        std::thread::yield_now();
                    }
                    assert!(app.session.result.is_some());
                }
                "margin" => app.desk.margin = true,
                "fulltext" => app.desk.full_text = true,
                "settings" => {
                    app.desk.full_text = false;
                    app.desk.margin = false;
                    app.app_settings = true;
                }
                "compact" => {
                    app.app_settings = false;
                    app.session.screen = AppScreen::Setup;
                    app.set_document_path(PathBuf::new());
                }
                "clear" => {
                    app.display.blur = false;
                    app.display.transparency = 70;
                }
                "solid" => app.display.opaque = true,
                _ => {}
            }
            let mut clicks = 0;
            let mut frame = |input: egui::RawInput| {
                let released = input
                    .events
                    .iter()
                    .any(|e| matches!(e, egui::Event::PointerButton { pressed: false, .. }));
                let out = ctx.run_ui(input, |root| {
                    app.sync_display(root, frame_theme);
                    app.paint_backdrop(root);
                    caption.draw(root, 0, app.display.transparency);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(root, |ui| app.draw_page(ui));
                    app.draw_dialogs(&ctx);
                    if matches!(page, "home" | "results" | "settings") {
                        pointer(&ctx);
                    }
                });
                let image = render(&rs, &ctx, out);
                if released {
                    match page {
                        "settings" if clicks < 3 => {
                            assert_eq!(
                                app.display.background_palette,
                                [Apricot, Silver, Jade][clicks]
                            );
                        }
                        "settings" => assert_eq!(app.reading, [18, 14, 16][clicks - 3]),
                        "results" => assert_eq!(
                            (app.desk.margin, app.desk.full_text),
                            [(true, false), (true, true), (false, false)][clicks]
                        ),
                        _ => unreachable!(),
                    }
                    clicks += 1;
                }
                image
            };
            let mut still = || {
                time += 0.25;
                let event = match page {
                    "hover" => egui::Event::PointerMoved(egui::pos2(724., 266.)),
                    "drag" => egui::Event::PointerMoved(egui::pos2(354., 610.)),
                    _ => egui::Event::PointerGone,
                };
                let mut input = input(time, event, page == "drag");
                let (width, height, scale) = match page {
                    "compact" => (920., 732., 2.),
                    "wide" => (1366., 800., 1.25),
                    _ => (1080., 872., 1.),
                };
                input.screen_rect = Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(width, height),
                ));
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                frame(input)
            };
            let first = still();
            still();
            let img = still();
            if matches!(page, "clear-preview" | "clear-settings" | "clear-palette") {
                continue;
            }
            // 预览异步读取。两次切回首页前都要画出相同的正文和悬浮底栏。
            if page == "preview" {
                preview = Some(img.clone());
            } else if page == "preview-switch" {
                assert!(preview.as_ref() == Some(&img));
                continue;
            }
            if !picture
                && matches!(
                    page,
                    "home" | "return" | "switch" | "hover" | "drag" | "clear" | "compact" | "wide"
                )
            {
                let expected =
                    glass::window_fill(&ctx, if page == "clear" { 70 } else { 26 }).to_array();
                for frame in [&first, &img] {
                    for (x, y) in [(6, 16), (92, 16), (6, 76), (92, 76)] {
                        let pixel =
                            frame.get_pixel(frame.width() * x / 100, frame.height() * y / 100);
                        // 显卡抖动允许相邻的量化值，四个通道均须符合主题底色。
                        assert!(
                            pixel
                                .0
                                .into_iter()
                                .zip(expected)
                                .all(|(a, b)| a.abs_diff(b) <= 1),
                            "{tag} {page} ({x}%, {y}%) {pixel:?} / {expected:?}"
                        );
                    }
                }
            }
            if matches!(page, "return" | "switch" | "recolor" | "restore-blur") {
                let changed = first
                    .pixels()
                    .zip(img.pixels())
                    .filter(|(x, y)| x != y)
                    .count();
                println!("{tag} {page} first frame changes {changed}");
                assert_eq!(
                    changed, 0,
                    "退出预览、切换主题或配色、恢复模糊时应立即显示稳定的画面"
                );
                if page == "restore-blur" {
                    continue;
                } else if page == "return" {
                    before_recolor = Some(img.clone());
                } else if page == "recolor" {
                    assert_eq!(
                        before_recolor.take().unwrap() != img,
                        picture,
                        "{tag} 配色只影响启用光带的窗口"
                    );
                    continue;
                }
            }
            let alpha = img.get_pixel(64, 140)[3];
            if picture
                && matches!(
                    page,
                    "home"
                        | "return"
                        | "switch"
                        | "drag"
                        | "hover"
                        | "compact"
                        | "wide"
                        | "clear"
                        | "solid"
                )
            {
                for frame in [&first, &img] {
                    let top = frame.get_pixel(frame.width() / 12, frame.height() / 6);
                    let bottom = frame.get_pixel(frame.width() / 12, frame.height() * 5 / 6);
                    assert_eq!(top[3], bottom[3]);
                    assert!(
                        (0..3).any(|i| top[i].abs_diff(bottom[i]) >= 3),
                        "{tag} {page} {top:?} {bottom:?}"
                    );
                }
            }
            match page {
                "switch" => continue,
                "home" => {
                    assert!(alpha.abs_diff(189) <= 1, "{alpha}");
                    assert!(img.get_pixel(389, 365)[3] > alpha);
                    assert!(img.as_raw() == still().as_raw(), "idle scene");
                    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, glass::FlatLanding));
                    let flat = still();
                    ctx.data_mut(|d| d.remove::<glass::FlatLanding>(egui::Id::NULL));
                    compare_landing(tag, picture, &flat, &img);
                    if picture {
                        save_frame(folder.join(format!("{tag}-home-flat.png")), flat);
                    }
                    if picture && palette == Jade && record.as_deref() == Ok("1") {
                        motion(
                            page,
                            folder.join(format!("{tag}.rgba.zst")),
                            &mut time,
                            &mut frame,
                        );
                        for _ in 0..3 {
                            time += 0.25;
                            frame(input(time, egui::Event::PointerGone, false));
                        }
                    }
                    check_refraction(&rs, &ctx, &app, &mut time, page);
                }
                "results" | "settings" => {
                    if picture && palette == Jade && record.as_deref() == Ok("controls") {
                        motion(
                            page,
                            folder.join(format!("{tag}-{page}.rgba.zst")),
                            &mut time,
                            &mut frame,
                        );
                        for _ in 0..3 {
                            time += 0.25;
                            frame(input(time, egui::Event::PointerGone, false));
                        }
                        assert_eq!(clicks, if page == "settings" { 6 } else { 3 });
                    }
                    if page == "results" {
                        check_refraction(&rs, &ctx, &app, &mut time, page);
                    }
                }
                "compact" => assert_eq!(img.dimensions(), (1840, 1464)),
                "wide" => {
                    assert_eq!(img.dimensions(), (1708, 1000));
                    // 1366 × 1.25 的半像素边界也应覆盖最后一列。
                    assert!(img.get_pixel(1707, 500)[3] >= 188);
                }
                "clear" => assert!(alpha.abs_diff(77) <= 1, "{alpha}"),
                "solid" => {
                    assert!(img.pixels().all(|p| p[3] == 255));
                    let card = theme::for_theme(theme).card.to_array();
                    for x in [392, 540, 695] {
                        assert_eq!(img.get_pixel(x, 558).0, card, "{tag} 选稿文案底色");
                    }
                }
                _ => {}
            }
            if matches!(page, "home" | "results" | "solid") {
                // 单独画正式背景，排除卡片悬停和控件高光的影响。
                let mut backdrop = |event| {
                    time += 0.25;
                    let out =
                        ctx.run_ui(input(time, event, false), |root| app.paint_backdrop(root));
                    render(&rs, &ctx, out)
                };
                let center = backdrop(egui::Event::PointerGone);
                let corner = egui::Event::PointerMoved(egui::pos2(0., 0.));
                backdrop(corner.clone());
                let moved = backdrop(corner);
                // 窗框的 10 像素高光也会跟随指针，纯色时同样保留。
                let inner = ctx.viewport_rect().shrink(16.);
                let changed = moved
                    .enumerate_pixels()
                    .filter(|&(x, y, pixel)| {
                        center.get_pixel(x, y) != pixel
                            && inner.contains(egui::pos2(x as f32, y as f32))
                    })
                    .count();
                println!("{tag} {page} parallax pixels {changed}");
                assert_eq!(changed > 0, picture, "{tag} {page} 背景视差");
                backdrop(egui::Event::PointerGone);
                assert!(
                    center == backdrop(egui::Event::PointerGone),
                    "{tag} {page} 回中"
                );
            }
            save_frame(folder.join(format!("{tag}-{page}.png")), img);
        }
        app.display.opaque = false;
    }
}
