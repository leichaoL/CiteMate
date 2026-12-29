//! GUI SVG 图标资源与纹理缓存。
//!
//! 单色路径按主题着色，文稿插图和 Word 文件图标保留原色。
//! 这样主题切换不需要重复解析 SVG，同时完全避免依赖系统字体字符形状。

use eframe::egui;
use resvg::usvg;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum IconId {
    Docx,
    Manuscript,
    Shield,
    Back,
    List,
    Panel,
    Sun,
    Moon,
    HelpCircle,
    Close,
    Refresh,
    Search,
    AlertTriangle,
    Clipboard,
}

impl IconId {
    fn svg(self) -> &'static str {
        match self {
            Self::Manuscript => include_str!("../../assets/icons/manuscript.svg"),
            Self::Shield => include_str!("../../assets/icons/shield.svg"),
            Self::Back => include_str!("../../assets/icons/back.svg"),
            Self::List => include_str!("../../assets/icons/list.svg"),
            Self::Panel => include_str!("../../assets/icons/panel.svg"),
            Self::Docx => include_str!("../../assets/icons/docx.svg"),
            Self::Sun => include_str!("../../assets/icons/sun.svg"),
            Self::Moon => include_str!("../../assets/icons/moon.svg"),
            Self::HelpCircle => include_str!("../../assets/icons/help-circle.svg"),
            Self::Close => include_str!("../../assets/icons/close.svg"),
            Self::Refresh => include_str!("../../assets/icons/refresh.svg"),
            Self::Search => include_str!("../../assets/icons/search.svg"),
            Self::AlertTriangle => include_str!("../../assets/icons/alert-triangle.svg"),
            Self::Clipboard => include_str!("../../assets/icons/clipboard.svg"),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Manuscript => "manuscript",
            Self::Shield => "shield",
            Self::Back => "back",
            Self::List => "list",
            Self::Panel => "panel",
            Self::Docx => "docx",
            Self::Sun => "sun",
            Self::Moon => "moon",
            Self::HelpCircle => "help-circle",
            Self::Close => "close",
            Self::Refresh => "refresh",
            Self::Search => "search",
            Self::AlertTriangle => "alert-triangle",
            Self::Clipboard => "clipboard",
        }
    }

    fn preserves_color(self) -> bool {
        matches!(self, Self::Docx | Self::Manuscript)
    }
}

#[derive(Default)]
pub struct IconCache {
    textures: HashMap<(IconId, u16), egui::TextureHandle>,
}

impl IconCache {
    pub(super) fn paint(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        icon: IconId,
        tint: egui::Color32,
    ) {
        let logical_size = rect.width().max(rect.height()).round().max(1.0) as u16;
        let texture = self.texture(ui.ctx(), icon, logical_size);
        let tint = if icon.preserves_color() {
            egui::Color32::WHITE
        } else {
            tint
        };
        ui.painter().image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            tint,
        );
    }

    pub(super) fn image(
        &mut self,
        ui: &egui::Ui,
        icon: IconId,
        size: f32,
        tint: egui::Color32,
    ) -> egui::Image<'static> {
        let logical_size = size.round().max(1.0) as u16;
        let texture = self.texture(ui.ctx(), icon, logical_size);
        let tint = if icon.preserves_color() {
            egui::Color32::WHITE
        } else {
            tint
        };
        egui::Image::from_texture(egui::load::SizedTexture::from_handle(&texture))
            .fit_to_exact_size(egui::vec2(size, size))
            .tint(tint)
    }

    fn texture(
        &mut self,
        context: &egui::Context,
        icon: IconId,
        logical_size: u16,
    ) -> egui::TextureHandle {
        // 预览插画会随窗口调整大小。各尺寸共用同一张高分辨率纹理。
        let logical_size = match icon {
            IconId::Manuscript => 168,
            _ => logical_size,
        };
        let key = (icon, logical_size);
        if let Some(texture) = self.textures.get(&key) {
            return texture.clone();
        }

        let pixel_size = u32::from(logical_size).saturating_mul(4).max(16);
        let image =
            render_svg(icon.svg(), pixel_size, icon.preserves_color()).unwrap_or_else(|_| {
                egui::ColorImage::filled(
                    [pixel_size as usize, pixel_size as usize],
                    egui::Color32::TRANSPARENT,
                )
            });
        let texture = context.load_texture(
            format!("wrc-icon-{}-{logical_size}", icon.label()),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.textures.insert(key, texture.clone());
        texture
    }
}

#[cfg(windows)]
pub(super) fn caption_image(pixels: u32) -> egui::ColorImage {
    // 标题栏按实际像素绘制，避免把首页的大图直接缩到十几像素时丢失细线。
    render_svg(IconId::Manuscript.svg(), pixels, true).expect("标题栏文稿图标应能正常渲染")
}

fn render_svg(
    source: &str,
    pixel_size: u32,
    preserve_color: bool,
) -> Result<egui::ColorImage, String> {
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(source, &options).map_err(|error| error.to_string())?;
    let mut pixmap = tiny_skia::Pixmap::new(pixel_size, pixel_size)
        .ok_or_else(|| "无法分配 SVG 图标像素缓存。".to_owned())?;
    let source_size = tree.size();
    let scale = pixel_size as f32 / source_size.width().max(source_size.height());
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    if preserve_color {
        return Ok(egui::ColorImage::from_rgba_premultiplied(
            [pixel_size as usize, pixel_size as usize],
            pixmap.data(),
        ));
    }
    // `Painter::image` 的 tint 是与纹理颜色相乘。若保留 SVG 光栅化后的黑色
    // RGB，黑色乘以任何主题颜色仍然是黑色；改为白色并保留 alpha 覆盖率，
    // 才能让 egui tint 正确映射到亮/暗主题颜色。
    let mut rgba = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.data().chunks_exact(4) {
        rgba.extend_from_slice(&[255, 255, 255, pixel[3]]);
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [pixel_size as usize, pixel_size as usize],
        &rgba,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_svg_icons_render_to_non_empty_images() {
        let icons = [
            IconId::Manuscript,
            IconId::Shield,
            IconId::Back,
            IconId::List,
            IconId::Panel,
            IconId::Docx,
            IconId::Sun,
            IconId::Moon,
            IconId::HelpCircle,
            IconId::Close,
            IconId::Refresh,
            IconId::Search,
            IconId::AlertTriangle,
            IconId::Clipboard,
        ];
        for icon in icons {
            let image = render_svg(icon.svg(), 64, icon.preserves_color())
                .expect("SVG 图标应可被 resvg 渲染");
            assert_eq!(image.size, [64, 64]);
            assert!(
                image.pixels.iter().any(|pixel| pixel.a() > 0),
                "图标 {} 不应是完全透明的",
                icon.label()
            );
        }
    }

    #[test]
    #[cfg(windows)]
    fn caption_uses_home_artwork_at_native_resolution() {
        for size in [20, 23, 25, 30, 35, 40, 45, 50, 60] {
            let image = caption_image(size);
            let home = render_svg(IconId::Manuscript.svg(), size, true).unwrap();
            assert_eq!(image.pixels, home.pixels);
            assert!(image.pixels.iter().any(|px| px.b() > 180 && px.r() < 95));
            assert!(image.pixels.iter().any(|px| px.a() == 0));
        }
    }

    #[test]
    fn journal_preview_renders_at_caption_size() {
        let svg = include_str!("../../assets/icons/journal.svg");
        let icon = render_svg(svg, 16, false).unwrap();
        assert!(icon.pixels.iter().any(|p| p.a() > 0));
    }

    #[test]
    fn resizing_keeps_one_texture_for_the_manuscript() {
        let ctx = egui::Context::default();
        let mut icons = IconCache::default();
        let icon = IconId::Manuscript;
        let img = render_svg(icon.svg(), 128, true).unwrap();
        assert!(img.pixels.iter().any(|px| px.b() > 200 && px.r() < 90));
        let small = icons.texture(&ctx, icon, 152);
        let large = icons.texture(&ctx, icon, 221);
        assert_eq!(small.id(), large.id());
        assert_eq!(icons.textures.len(), 1);
    }

    #[test]
    fn docx_icon_keeps_its_brand_colors() {
        let image = render_svg(IconId::Docx.svg(), 64, true).expect("DOCX SVG 应可被渲染");
        assert!(
            image
                .pixels
                .iter()
                .any(|pixel| pixel.a() > 0 && pixel.b() > pixel.r() && pixel.g() > pixel.r()),
            "DOCX 图标应保留蓝色像素"
        );
    }
}
