use super::widgets::{Area, Tween};
use super::{Application, CARET_BLINK, Control, STRIP_PERIOD, theme};
use std::time::{Duration, Instant};

impl Application {
    pub fn hover_amount(&self, control: Control) -> f32 {
        self.motion
            .fades
            .iter()
            .find(|(c, _)| *c == control)
            .map_or(0.0, |(_, t)| t.value())
    }

    pub fn toggle_amount(&self, control: Control, on: bool) -> f32 {
        self.motion
            .toggles
            .iter()
            .find(|(c, _)| *c == control)
            .map_or(on as u8 as f32, |(_, t)| t.value())
    }

    pub(super) fn toggled(&mut self, control: Control, on: bool) {
        let from = if on { 0.0 } else { 1.0 };
        let mut tween = Tween::settled(from);
        tween.toward(on as u8 as f32, theme::CHECK_IN);
        self.motion.toggles.retain(|(c, _)| *c != control);
        self.motion.toggles.push((control, tween));
    }

    pub fn eased(&mut self, key: Control, goal: f32) -> f32 {
        if let Some((_, tween)) = self.motion.eases.iter_mut().find(|(c, _)| *c == key) {
            tween.toward(goal, theme::GLIDE);
            return tween.value();
        }
        self.motion.eases.push((key, Tween::settled(goal)));
        goal
    }

    pub(super) fn cross_fade(&mut self, area: Area) {
        if theme::motion_ms(theme::VIEW_FADE).is_none() {
            self.motion.transition = None;
            return;
        }
        let Some(snapshot) = self
            .window
            .canvas
            .as_ref()
            .and_then(|canvas| canvas.snapshot(area))
        else {
            return;
        };
        let mut tween = Tween::settled(0.0);
        tween.toward(1.0, theme::VIEW_FADE);
        self.motion.transition = Some((snapshot, tween));
    }

    pub fn caret_on(&self) -> bool {
        (self.input.caret_since.elapsed().as_millis() / CARET_BLINK.as_millis()).is_multiple_of(2)
    }

    pub fn elapsed(&self) -> Duration {
        match &self.run {
            Some(run) => run.started.elapsed(),
            None => Duration::ZERO,
        }
    }

    pub fn strip_position(&self) -> f32 {
        let started = self
            .run
            .as_ref()
            .map_or_else(Instant::now, |run| run.started);
        (started.elapsed().as_secs_f32() / STRIP_PERIOD).fract()
    }

    pub(super) fn fade(&mut self, control: Control, to: f32, milliseconds: u64) {
        if let Some((_, tween)) = self.motion.fades.iter_mut().find(|(c, _)| *c == control) {
            tween.toward(to, milliseconds);
        } else if to > 0.0 {
            let mut tween = Tween::settled(0.0);
            tween.toward(to, milliseconds);
            self.motion.fades.push((control, tween));
        }
    }

    pub(super) fn animating(&self) -> bool {
        self.motion.fades.iter().any(|(_, t)| t.running())
            || self.motion.toggles.iter().any(|(_, t)| t.running())
            || self.overlay.card_fade.running()
            || self.overlay.menu_fade.running()
            || self.tree.scroll.running()
            || self.log_pane.scroll.running()
            || self.editor_scrolling()
            || self.motion.tab_fade.running()
            || self.motion.tab_scroll.running()
            || self.motion.eases.iter().any(|(_, t)| t.running())
            || self
                .motion
                .transition
                .as_ref()
                .is_some_and(|(_, t)| t.running())
    }

    pub(super) fn settle(&mut self) {
        self.motion
            .fades
            .retain(|(_, t)| t.running() || t.target() > 0.0);
        self.motion.toggles.retain(|(_, t)| t.running());
        if self
            .motion
            .transition
            .as_ref()
            .is_some_and(|(_, t)| !t.running())
        {
            self.motion.transition = None;
        }
        if self.overlay.card_closing && !self.overlay.card_fade.running() {
            self.overlay.card = None;
            self.overlay.card_closing = false;
        }
        if self.overlay.menu_closing && !self.overlay.menu_fade.running() {
            self.overlay.menu = None;
            self.overlay.menu_closing = false;
            self.update_hover();
        }
    }

    pub fn card_opacity(&self) -> f32 {
        self.overlay.card_fade.value()
    }

    pub fn menu_opacity(&self) -> f32 {
        self.overlay.menu_fade.value()
    }

    pub fn tab_amount(&self) -> f32 {
        self.motion.tab_fade.value()
    }
}
