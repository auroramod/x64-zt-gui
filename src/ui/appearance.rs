use super::backdrop::{Theme as BackdropTheme, Tone};
use super::theme::{Appearance, Mode};
use super::widgets::Area;
use super::{Application, Card, Control, MIN_HEIGHT, MIN_WIDTH, Slider, theme};
use crate::settings::Settings;
use winit::dpi::LogicalSize;
use winit::window::Theme;

impl Application {
    pub(super) fn shown_appearance(&self) -> Appearance {
        match &self.overlay.card {
            Some(Card::Settings(card)) if !self.overlay.card_closing => card.draft.appearance(),
            _ => self.settings.appearance(),
        }
    }

    pub fn apply_appearance(&mut self, appearance: Appearance) {
        if let Some(window) = &self.window.handle {
            window.set_theme(match appearance.mode {
                Mode::Dark | Mode::Black => Some(Theme::Dark),
                Mode::Light => Some(Theme::Light),
                Mode::System => None,
            });
            if appearance.mode == Mode::System {
                self.window.system_light = window.theme() == Some(Theme::Light);
            }
            let minimum = LogicalSize::new(
                MIN_WIDTH * appearance.text_scale,
                MIN_HEIGHT * appearance.text_scale,
            );
            window.set_min_inner_size(Some(minimum));
            let size = window.inner_size().to_logical::<f32>(window.scale_factor());
            if size.width < minimum.width || size.height < minimum.height {
                let _ = window.request_inner_size(LogicalSize::new(
                    size.width.max(minimum.width),
                    size.height.max(minimum.height),
                ));
            }
        }
        theme::set_motion(appearance.motion);
        let scheme = appearance.mode.scheme(self.window.system_light);
        let look = (scheme, appearance.accent, appearance.text_scale);
        if self.motion.applied.is_some_and(|applied| applied != look) {
            self.cross_fade(Area::new(
                0.0,
                0.0,
                self.window.width as f32,
                self.window.height as f32,
            ));
        }
        self.motion.applied = Some(look);
        theme::set_scheme(scheme);
        theme::set_accent(appearance.accent);
        let accent = appearance.accent.color();
        let tone = match scheme {
            theme::Scheme::Aurora => Tone::Dark,
            theme::Scheme::Black => Tone::Black,
            theme::Scheme::Plain => Tone::Light,
        };
        self.window.backdrop.set_theme(BackdropTheme {
            style: appearance.backdrop,
            colors: appearance.backdrop_colors,
            speed: if appearance.motion > 0.0 {
                appearance.backdrop_speed
            } else {
                0.0
            },
            brightness: appearance.backdrop_brightness,
            tone,
            accent: [accent.red(), accent.green(), accent.blue()].map(|c| c * 255.0),
        });
        theme::set_glass(self.window.backdrop.active());
        self.window.scale = self.window.system_scale * appearance.text_scale;
        self.request_redraw();
    }

    pub(super) fn edit_appearance(&mut self, edit: impl FnOnce(&mut Settings)) {
        let Some(Card::Settings(card)) = self.overlay.card.as_mut() else {
            return;
        };
        edit(&mut card.draft);
        let appearance = card.draft.appearance();
        self.apply_appearance(appearance);
    }

    pub(super) fn slide(&mut self, slider: Slider) {
        let Some(area) = self.area_of(Control::Slider(slider)) else {
            return;
        };
        let Some(canvas) = self.window.canvas.as_ref() else {
            return;
        };
        let fraction = crate::ui::widgets::slider_fraction(canvas, area, self.input.pointer.0);
        let (low, high, _) = slider.range();
        self.set_slider(slider, low + fraction * (high - low));
    }

    pub(super) fn set_slider(&mut self, slider: Slider, value: f32) {
        self.edit_appearance(|draft| slider.set(draft, value));
    }
}
