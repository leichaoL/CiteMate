use super::*;

pub(super) struct WindowAppearance {
    pub theme_choice: settings::Appearance,
    pub active_theme: egui::Theme,
    pub background_image: bool,
    pub background_palette: glass::BackgroundPalette,
    pub opaque: bool,
    pub blur: bool,
    pub blur_amount: f32,
    pub transparency: u8,
    pub blur_error: Option<String>,
}

impl Default for WindowAppearance {
    fn default() -> Self {
        Self {
            theme_choice: Default::default(),
            active_theme: egui::Theme::Dark,
            background_image: preferences::initial_background_image(),
            background_palette: Default::default(),
            opaque: false,
            blur: preferences::initial_blur(),
            blur_amount: preferences::initial_blur_amount(),
            transparency: preferences::initial_transparency(),
            blur_error: None,
        }
    }
}

impl WindowAppearance {
    pub(super) fn paint_opaque(&self) -> bool {
        self.opaque || self.blur_error.is_some()
    }

    // 合成器出错时仅绘制实色，下一帧仍按用户选择请求模糊。
    pub(super) fn effective_blur(&self) -> f32 {
        if self.blur && !self.opaque {
            self.blur_amount
        } else {
            0.
        }
    }

    pub(super) fn adjust_blur(&mut self, amount: f32) {
        self.blur = amount > 0.;
        if self.blur {
            self.blur_amount = amount;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_blur_or_transparency_preserves_the_last_nonzero_amount() {
        let mut display = WindowAppearance::default();
        display.adjust_blur(9.5);
        display.adjust_blur(0.);
        assert!(!display.blur);
        assert_eq!(display.effective_blur(), 0.);
        display.blur = true;
        assert_eq!(display.effective_blur(), 9.5);
        display.opaque = true;
        assert_eq!(display.effective_blur(), 0.);
        display.opaque = false;
        display.blur_error = Some("合成失败".into());
        assert!(display.paint_opaque());
        assert_eq!(display.effective_blur(), 9.5);
        display.blur_error = None;
        assert!(!display.paint_opaque());
    }
}
