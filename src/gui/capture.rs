//! 仅调试构建启用。按测试指定的页面保存一次客户区画面，便于检查 wgpu 实际输出。
use super::*;
use image::{codecs::png::PngEncoder, ImageEncoder};

impl ReferenceCheckerApp {
    pub(super) fn capture_preview(&mut self, ctx: &egui::Context) {
        let Some(path) = std::env::var_os("WRC_SNAPSHOT").map(PathBuf::from) else {
            return;
        };
        if self.checking() {
            return;
        }
        let id = egui::Id::unique("capture_frames");
        let n = ctx.data_mut(|d| {
            let count = d.get_temp_mut_or_default::<usize>(id);
            *count += 1;
            *count
        });
        if n == 1 {
            match path.file_stem().and_then(|s| s.to_str()) {
                Some("help") => self.show_help = true,
                Some("options" | "scope") => self.settings_open = true,
                Some("preferences") => self.app_settings = true,
                #[cfg(windows)]
                Some("updates") => {
                    self.app_settings = true;
                    self.updates.check_style(None, "zh:管理世界");
                }
                Some("batch") => self.preview_batch(),
                Some("library" | "filters") => {
                    self.style_picker = Some(StylePicker::new(None, &[]))
                }
                Some("reader") => self.desk.full_text = true,
                Some("export") => self.export.open(),
                Some("evidence") => self.desk.margin = true,
                Some("references") => self
                    .desk
                    .show_references(&self.session.result.as_ref().unwrap().document.result),
                Some("audit") => self.show_audit(DetailFilter::All, String::new()),
                _ => {}
            }
        }
        if n == 6 {
            let window = ctx.clone();
            ctx.request_screenshot(move |image| {
                let file = std::fs::File::create_new(path).expect("界面快照需要新的文件名");
                // wgpu 的预乘色转为 PNG 使用的直通透明度。
                let rgba: Vec<u8> = image
                    .pixels
                    .iter()
                    .flat_map(|p| p.to_srgba_unmultiplied())
                    .collect();
                PngEncoder::new(std::io::BufWriter::new(file))
                    .write_image(
                        &rgba,
                        image.width() as u32,
                        image.height() as u32,
                        image::ExtendedColorType::Rgba8,
                    )
                    .expect("写入界面快照失败");
                window.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(90));
    }
}
