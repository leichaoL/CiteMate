//! 按配色、主题和页面选取同一张图中的区域，图块周围保留同色边距。
use eframe::egui::{self, pos2, vec2, ColorImage, Rect};

use super::scene::{self, HEIGHT, SIDE};

pub(in crate::gui) enum Background {
    Home(BackgroundPalette),
    Reading(BackgroundPalette),
    Plain,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::gui) enum BackgroundPalette {
    #[default]
    Jade,
    Silver,
    Apricot,
}

impl BackgroundPalette {
    pub(in crate::gui) const OPTIONS: [(Self, &'static str); scene::PALETTES] = [
        (Self::Jade, "青瓷与浅金"),
        (Self::Silver, "暖银灰"),
        (Self::Apricot, "杏茶色"),
    ];
}

pub(in crate::gui) fn texture() -> ColorImage {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/glass.rgb.zst"));
    let rgb = zstd::bulk::decompress(bytes, SIDE * HEIGHT * 3).expect("解压内置光带");
    ColorImage::from_rgb([SIDE, HEIGHT], &rgb)
}

impl Background {
    fn tile(&self, dark: bool) -> Rect {
        let [x, y, w, h] = match self {
            Self::Home(palette) | Self::Reading(palette) => {
                let mut tile = scene::tile(dark, matches!(self, Self::Home(_)));
                tile[1] += *palette as usize * SIDE;
                tile
            }
            Self::Plain => {
                let top = if dark { SIDE / 2 } else { 0 };
                [
                    scene::SPLIT + 160,
                    top + scene::PLAIN_HEIGHT / 3,
                    SIDE - scene::SPLIT - 320,
                    scene::PLAIN_HEIGHT / 3,
                ]
            }
        };
        Rect::from_min_size(pos2(x as f32, y as f32), vec2(w as f32, h as f32))
    }

    #[cfg(test)]
    pub(in crate::gui) fn colors(
        &self,
        texture: &ColorImage,
        dark: bool,
        title_only: bool,
    ) -> std::collections::HashSet<egui::Color32> {
        let tile = self.tile(dark);
        let height = if title_only {
            tile.height() / 12.
        } else {
            tile.height()
        };
        texture
            .region_by_pixels(
                [tile.left() as usize, tile.top() as usize],
                [tile.width() as usize, height as usize],
            )
            .pixels
            .into_iter()
            .collect()
    }

    pub(super) fn mapping(&self, ctx: &egui::Context, viewport: Rect, dark: bool) -> Rect {
        let tile = self.tile(dark);
        // 每边预留的宽度就是最大位移，移到角落时也只采样当前图块。
        let margin = match self {
            Self::Home(_) => vec2(14., 10.),
            Self::Reading(_) => vec2(7., 5.),
            Self::Plain => egui::Vec2::ZERO,
        };
        let offset = if matches!(self, Self::Plain) {
            egui::Vec2::ZERO
        } else {
            parallax(ctx, viewport) * margin
        };
        let scale = viewport.expand2(margin).size() / tile.size();
        Rect::from_min_size(
            viewport.center() + offset - tile.center().to_vec2() * scale,
            scale * vec2(SIDE as f32, HEIGHT as f32),
        )
    }
}

fn parallax(ctx: &egui::Context, viewport: Rect) -> egui::Vec2 {
    let id = egui::Id::unique("glass_parallax");
    let target = ctx
        .input(|i| i.pointer.hover_pos())
        .map_or(egui::Vec2::ZERO, |p| {
            ((viewport.center() - p) / viewport.size() * 2.)
                .clamp(egui::Vec2::splat(-1.), egui::Vec2::splat(1.))
        });
    vec2(
        ctx.animate_value_with_time(id.with("x"), target.x, 0.135),
        ctx.animate_value_with_time(id.with("y"), target.y, 0.135),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::theme;

    fn crop_offset(ctx: &egui::Context, page: &Background, view: Rect, dark: bool) -> egui::Vec2 {
        let map = page.mapping(ctx, view, dark);
        let scale = map.size() / vec2(SIDE as f32, HEIGHT as f32);
        let tile = page.tile(dark);
        let displayed =
            Rect::from_min_size(map.min + tile.min.to_vec2() * scale, tile.size() * scale);
        assert!(displayed.expand(0.01).contains_rect(view));
        displayed.center() - view.center()
    }

    #[test]
    fn parallax_uses_the_original_travel_and_returns_to_center() {
        use egui::Event::{PointerGone, PointerMoved};
        for (w, h) in [(920., 732.), (1080., 872.), (1366., 800.), (1920., 1112.)] {
            let ctx = egui::Context::default();
            let view = Rect::from_min_size(pos2(18., 32.), vec2(w, h));
            let frame = |time, events, expected: egui::Vec2| {
                let input = egui::RawInput {
                    time: Some(time),
                    predicted_dt: 0.,
                    events,
                    screen_rect: Some(view),
                    ..Default::default()
                };
                crate::gui::test_frame::pass(ctx.clone(), input, |ctx| {
                    for dark in [false, true] {
                        let offset = |page| crop_offset(ctx, &page, view, dark);
                        for (palette, _) in BackgroundPalette::OPTIONS {
                            let home = offset(Background::Home(palette));
                            let reading = offset(Background::Reading(palette));
                            assert!((home - expected).length() < 0.01, "{home:?} / {expected:?}");
                            assert!((reading - expected * 0.5).length() < 0.01);
                        }
                        assert!(offset(Background::Plain).length() < 0.01);
                    }
                });
            };
            let corner = vec2(14., 10.);
            let outside = PointerMoved(view.right_bottom() + vec2(50., 30.));
            frame(0., vec![PointerMoved(view.left_top())], corner);
            frame(0.1, vec![outside], corner);
            frame(0.1675, vec![], egui::Vec2::ZERO);
            frame(0.235, vec![], -corner);
            let quarter = PointerMoved(view.center() + vec2(-w, h) * 0.25);
            frame(0.3, vec![quarter], -corner);
            frame(0.435, vec![], vec2(7., -5.));
            frame(0.5, vec![PointerGone], vec2(7., -5.));
            frame(0.635, vec![], egui::Vec2::ZERO);
            frame(0.8, vec![], egui::Vec2::ZERO);
            assert!(!ctx.has_requested_repaint());
        }
    }

    #[test]
    fn background_crop_stays_within_the_selected_theme_and_page() {
        let ctx = egui::Context::default();
        let texture = texture();
        for (dark, card) in [(false, theme::LIGHT.card), (true, theme::DARK.card)] {
            assert_eq!(
                Background::Plain.colors(&texture, dark, false),
                [card].into()
            );
            for (palette, _) in BackgroundPalette::OPTIONS {
                for page in [
                    Background::Home(palette),
                    Background::Reading(palette),
                    Background::Plain,
                ] {
                    for (w, h) in [(920., 732.), (1080., 872.), (1366., 800.), (1920., 1112.)] {
                        let view = Rect::from_min_size(pos2(0., 0.), vec2(w, h));
                        assert!(crop_offset(&ctx, &page, view, dark).length() < 0.01);
                    }
                }
            }
        }
    }
}
