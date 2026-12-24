use super::canvas::TextRenderer;
use super::theme::Mode;
use super::widgets::{Area, Canvas};
use super::{
    AppEvent, Application, CARET_BLINK, Card, MIN_HEIGHT, MIN_WIDTH, PARTIAL_AFTER, STRIP_FRAME,
    TOOLTIP_DELAY, theme,
};
use crate::tree::NodeKind;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Theme, Window, WindowId};

#[cfg(windows)]
pub(super) fn window_icon() -> Option<winit::window::Icon> {
    use winit::platform::windows::IconExtWindows;
    winit::window::Icon::from_resource(1, None).ok()
}

#[cfg(not(windows))]
pub(super) fn window_icon() -> Option<winit::window::Icon> {
    let image = super::canvas::pixmap_from_png(include_bytes!("../../assets/h1_icon.png"))?;
    let image = super::canvas::resized(&image, 64)?;
    let mut rgba = image.data().to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = pixel[3] as f32 / 255.0;
        if alpha > 0.0 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as f32 / alpha).round()).min(255.0) as u8;
            }
        }
    }
    winit::window::Icon::from_rgba(rgba, image.width(), image.height()).ok()
}

pub fn run() {
    let Ok(event_loop) = winit::event_loop::EventLoop::<AppEvent>::with_user_event().build() else {
        return;
    };
    let mut application = Application::new(event_loop.create_proxy());
    let _ = event_loop.run_app(&mut application);
}

impl Application {
    pub(super) fn ensure_canvas(&mut self) -> bool {
        let (w, h) = (self.window.width.max(1), self.window.height.max(1));
        let fits = self.window.canvas.as_ref().is_some_and(|canvas| {
            canvas.pixmap.width() == w
                && canvas.pixmap.height() == h
                && canvas.scale == self.window.scale
        });
        if fits {
            return true;
        }
        let (text, shadows) = self
            .window
            .canvas
            .take()
            .map(|canvas| (canvas.text, canvas.shadows))
            .unwrap_or_else(|| (TextRenderer::new(), Vec::new()));
        let Some(pixmap) = Pixmap::new(w, h) else {
            return false;
        };
        self.window.canvas = Some(Canvas {
            pixmap,
            text,
            scale: self.window.scale,
            shadows,
        });
        self.dirty.full = true;
        true
    }

    pub(super) fn redraw(&mut self) {
        if !self.ensure_canvas() {
            return;
        }
        let dirty = std::mem::take(&mut self.dirty);
        if dirty.clean() && self.window.backdrop.active() {
            if let Some(c) = self.window.canvas.take() {
                self.present(&c.pixmap, None);
                self.window.canvas = Some(c);
            }
            return;
        }
        let overlays = self.overlay.card.is_some()
            || self.overlay.menu.is_some()
            || self.tooltip_due()
            || self.motion.transition.is_some();
        let Some(mut c) = self.window.canvas.take() else {
            return;
        };
        let damage = if dirty.full || overlays || self.layout.log_region.w <= 0.0 {
            self.draw(&mut c);
            None
        } else if dirty.log {
            self.draw_log_region(&mut c);
            Some(self.layout.log_region)
        } else if dirty.strip {
            self.draw_strip(&mut c);
            Some(self.layout.strip)
        } else {
            self.draw(&mut c);
            None
        };
        self.present(&c.pixmap, damage);
        self.window.canvas = Some(c);
    }

    pub fn draw(&mut self, c: &mut Canvas) {
        self.regions.main.clear();
        self.regions.log.clear();
        self.regions.overlay.clear();
        self.draw_main(c);
        self.draw_log_region(c);
        self.draw_overlays(c);
        if let Some((snapshot, tween)) = self
            .motion
            .transition
            .as_ref()
            .filter(|(snapshot, _)| snapshot.fits(&c.pixmap))
        {
            c.fade_over(snapshot, tween.value());
        }
    }

    pub(super) fn present(&mut self, frame: &Pixmap, damage: Option<Area>) {
        let Some(surface) = self.window.surface.as_mut() else {
            return;
        };
        let (Some(w), Some(h)) = (
            NonZeroU32::new(self.window.width),
            NonZeroU32::new(self.window.height),
        ) else {
            return;
        };
        if self.window.surface_size != (self.window.width, self.window.height) {
            if surface.resize(w, h).is_err() {
                return;
            }
            self.window.surface_size = (self.window.width, self.window.height);
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        let width = self.window.width as usize;
        let height = self.window.height as usize;
        let data = frame.data();
        if self.window.backdrop.active() && data.len() == width * height * 4 {
            self.window.backdrop_at = Instant::now();
            let backdrop = &mut self.window.backdrop;
            let part = damage.filter(|_| buffer.age() == 1).and_then(|area| {
                let x0 = (area.x.floor().max(0.0) as usize).min(width);
                let y0 = (area.y.floor().max(0.0) as usize).min(height);
                let x1 = (area.right().ceil().max(0.0) as usize).min(width);
                let y1 = (area.bottom().ceil().max(0.0) as usize).min(height);
                backdrop
                    .compose_part(data, width, height, x0, x1, y0, y1, &mut buffer)
                    .then_some((x0 & !3, y0, x1, y1))
            });
            match part {
                Some((x0, y0, x1, y1)) => {
                    let rect = softbuffer::Rect {
                        x: x0 as u32,
                        y: y0 as u32,
                        width: NonZeroU32::new((x1 - x0) as u32).unwrap_or(NonZeroU32::MIN),
                        height: NonZeroU32::new((y1 - y0) as u32).unwrap_or(NonZeroU32::MIN),
                    };
                    let _ = buffer.present_with_damage(&[rect]);
                }
                None => {
                    backdrop.compose(data, width, height, &mut buffer);
                    let _ = buffer.present();
                }
            }
            return;
        }
        let copy = |buffer: &mut [u32], x0: usize, y0: usize, x1: usize, y1: usize| {
            for y in y0..y1 {
                let row = y * width;
                let to = &mut buffer[row + x0..row + x1];
                let from = &data[(row + x0) * 4..(row + x1) * 4];
                for (out, pixel) in to.iter_mut().zip(from.chunks_exact(4)) {
                    *out = (pixel[0] as u32) << 16 | (pixel[1] as u32) << 8 | pixel[2] as u32;
                }
            }
        };
        let part = damage.filter(|_| buffer.age() == 1).map(|area| {
            let x0 = (area.x.floor().max(0.0) as usize).min(width);
            let y0 = (area.y.floor().max(0.0) as usize).min(self.window.height as usize);
            let x1 = (area.right().ceil().max(0.0) as usize).min(width);
            let y1 = (area.bottom().ceil().max(0.0) as usize).min(self.window.height as usize);
            (x0, y0, x1, y1)
        });
        match part {
            Some((x0, y0, x1, y1)) if x1 > x0 && y1 > y0 => {
                copy(&mut buffer, x0, y0, x1, y1);
                let rect = softbuffer::Rect {
                    x: x0 as u32,
                    y: y0 as u32,
                    width: NonZeroU32::new((x1 - x0) as u32).unwrap_or(NonZeroU32::MIN),
                    height: NonZeroU32::new((y1 - y0) as u32).unwrap_or(NonZeroU32::MIN),
                };
                let _ = buffer.present_with_damage(&[rect]);
            }
            _ => {
                copy(&mut buffer, 0, 0, width, self.window.height as usize);
                let _ = buffer.present();
            }
        }
    }

    pub(super) fn follow_monitor(&mut self) {
        let Some(window) = &self.window.handle else {
            return;
        };
        let monitor = window.current_monitor();
        if monitor == self.window.monitor {
            return;
        }
        let hertz = monitor
            .as_ref()
            .and_then(|monitor| monitor.refresh_rate_millihertz())
            .map_or(120.0, |mhz| mhz as f64 / 1000.0);
        self.window.frame = Duration::from_secs_f64(1.0 / hertz.clamp(30.0, 360.0));
        self.window.monitor = monitor;
    }

    pub(super) fn tick(&mut self) {
        if self.window.handle.is_none() {
            return;
        }
        if self.run.is_some() {
            if self.motion.strip_at.elapsed() >= STRIP_FRAME {
                self.motion.strip_at = Instant::now();
                self.dirty.strip = true;
            }
            let before = self.log.provisional.clone();
            self.update_provisional();
            if before != self.log.provisional {
                self.dirty.log = true;
            }
            let second = self.elapsed().as_secs();
            if second != self.shown_second {
                self.shown_second = second;
                self.dirty.log = true;
            }
        }
        if self.input.focus.is_some_and(|focused| focused.takes_text())
            || self.tooltip_due()
            || self.downloads.zonetool
            || self.downloads.listing.is_some()
            || self.asset_search.indexing.is_some()
        {
            self.dirty.full = true;
        }
        if let Some(window) = &self.window.handle {
            window.request_redraw();
        }
    }
}

impl ApplicationHandler<AppEvent> for Application {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.handle.is_some() {
            return;
        }
        let saved = self.settings.window;
        let (width, height) = (
            saved[0].max(MIN_WIDTH as u32) as f32,
            saved[1].max(MIN_HEIGHT as u32) as f32,
        );
        let attributes = Window::default_attributes()
            .with_title("x64-zt-gui")
            .with_inner_size(LogicalSize::new(width, height))
            .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
            .with_theme(match self.settings.mode() {
                Mode::Dark | Mode::Black => Some(Theme::Dark),
                Mode::Light => Some(Theme::Light),
                Mode::System => None,
            })
            .with_window_icon(window_icon())
            .with_visible(false);
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Rc::new(window),
            Err(_) => return event_loop.exit(),
        };
        let Ok(context) = softbuffer::Context::new(window.clone()) else {
            return event_loop.exit();
        };
        let Ok(surface) = softbuffer::Surface::new(&context, window.clone()) else {
            return event_loop.exit();
        };
        let size = window.inner_size();
        self.window.width = size.width.max(1);
        self.window.height = size.height.max(1);
        self.window.system_scale = window.scale_factor() as f32;
        self.window.system_light = window.theme() == Some(Theme::Light);
        self.window.surface = Some(surface);
        self.follow_monitor();
        self.window.handle = Some(window.clone());
        self.apply_appearance(self.settings.appearance());
        self.redraw();
        window.set_visible(true);
        self.request_redraw();
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::Wake => self.take_inbox(),
            AppEvent::Casc(game, result) => {
                let view = match result {
                    Ok(names) => crate::tree::CascListing::Listed(names),
                    Err(reason) => crate::tree::CascListing::Failed(reason),
                };
                self.tree.casc.retain(|(g, _)| *g != game);
                self.tree.casc.push((game, view));
                self.refresh_tree(game);
            }
            AppEvent::Tree { game, rows } => {
                self.tree.loading.retain(|listed| *listed != game);
                let keep = (game == self.tab)
                    .then(|| {
                        self.tree
                            .selected
                            .and_then(|index| self.rows().get(index))
                            .map(|row| row.path.clone())
                    })
                    .flatten();
                let unlisted = game == self.tab
                    && !self.tree.casc.iter().any(|(g, _)| *g == game)
                    && rows.iter().any(|row| row.kind == NodeKind::ListZones);
                self.tree.loaded.retain(|(g, _)| *g != game);
                self.tree.loaded.push((game, rows));
                self.reshow();
                if unlisted {
                    self.list_casc(game);
                }
                if game == self.tab {
                    self.tree.selected = None;
                    if let Some((pending_game, path)) = self.tree.pending_select.take() {
                        if pending_game == game {
                            self.select_path(&path);
                        } else {
                            self.tree.pending_select = Some((pending_game, path));
                        }
                    } else if let Some(path) = keep {
                        self.select_path(&path);
                    }
                    self.tree.info = self.compute_info();
                }
                self.request_redraw();
            }
            AppEvent::Discovered(found) => {
                let mut changed = false;
                for (game, path) in found {
                    if self.settings.path(game).is_empty() {
                        self.settings
                            .set_path(game, crate::platform::path_text(&path));
                        changed = true;
                    }
                }
                if changed {
                    self.save();
                    self.exe = crate::zonetool::locate(&self.settings);
                    self.refresh_tree(self.tab);
                    self.request_redraw();
                }
            }
            AppEvent::Picked(pick, path) => self.picked(pick, path),
            AppEvent::Zonetool(result) => {
                self.downloads.zonetool = false;
                match result {
                    Ok(path) => {
                        self.settings.zonetool_path = crate::platform::path_text(&path);
                        self.save();
                        self.exe = crate::zonetool::locate(&self.settings);
                        self.tree.info = self.compute_info();
                        self.tree.casc.clear();
                        self.refresh_tree(self.tab);
                    }
                    Err(reason) => self.downloads.zonetool_fault = Some(reason),
                }
                self.request_redraw();
            }
            AppEvent::Assets { generation, found } => self.assets_found(generation, found),
            AppEvent::Indexed(path, result) => self.indexed(path, result),
            AppEvent::Listing(game, result) => self.listing_done(game, result),
            AppEvent::Opened(path, result) => self.opened(path, result),
            AppEvent::Saved {
                path,
                revision,
                result,
            } => self.saved(path, revision, result),
            AppEvent::Cache(game, items) => {
                if game == self.tab && self.run.is_none() {
                    self.open_card(Card::Cache { items });
                }
            }
            AppEvent::Transient(game, plan) => {
                if game == self.tab && self.run.is_none() {
                    self.show_transient_plan(plan);
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if self.asks_before_closing() {
                    return;
                }
                self.stop();
                if let Some(window) = &self.window.handle {
                    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                    self.settings.window = [size.width.round() as u32, size.height.round() as u32];
                }
                self.save();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                let (width, height) = (size.width.max(1), size.height.max(1));
                if (width, height) != (self.window.width, self.window.height) {
                    self.window.width = width;
                    self.window.height = height;
                    self.close_menu();
                }
                self.request_redraw();
            }
            WindowEvent::Moved(_) => self.follow_monitor(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.window.system_scale = scale_factor as f32;
                self.apply_appearance(self.shown_appearance());
            }
            WindowEvent::ThemeChanged(theme) => {
                self.window.system_light = theme == Theme::Light;
                self.apply_appearance(self.shown_appearance());
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
                self.settle();
                if self.input.rehover && !self.animating() {
                    self.input.rehover = false;
                    self.update_hover();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.input.pointer = (position.x as f32, position.y as f32);
                self.pointer_moved();
            }
            WindowEvent::CursorLeft { .. } => {
                if self.input.drag.is_none() {
                    self.input.pointer = (-1.0, -1.0);
                    self.update_hover();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => self.context_press(),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.press(),
                ElementState::Released => self.release(),
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let step = self.px(theme::ROW_HEIGHT) * 3.0;
                let (sideways, pixels) = match delta {
                    MouseScrollDelta::LineDelta(across, lines) => (across * step, lines * step),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32, p.y as f32),
                };
                self.wheel(pixels, sideways);
            }
            WindowEvent::ModifiersChanged(modifiers) => self.input.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } => self.handle_key(event),
            WindowEvent::Focused(true) => {
                self.input.caret_since = Instant::now();
                self.request_redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let mut wakes: Vec<Instant> = Vec::new();
        if self.animating() {
            self.window.moving = true;
            self.request_redraw();
            wakes.push(now + self.window.frame);
        } else if self.window.moving {
            self.window.moving = false;
            self.input.rehover = true;
            self.request_redraw();
        }
        let minimized = self
            .window
            .handle
            .as_ref()
            .is_some_and(|window| window.is_minimized() == Some(true));
        if self.window.backdrop.active() && !minimized {
            let at = self.window.backdrop_at + super::BACKDROP_FRAME;
            if at <= now {
                if let Some(window) = &self.window.handle {
                    window.request_redraw();
                }
                wakes.push(now + super::BACKDROP_FRAME);
            } else {
                wakes.push(at);
            }
        }
        let waiting = self.downloads.zonetool
            || self.downloads.listing.is_some()
            || self.asset_search.indexing.is_some();
        if waiting {
            wakes.push(now + Duration::from_millis(250));
        }
        if self.input.focus.is_some_and(|focused| focused.takes_text()) {
            let blinks = self.input.caret_since.elapsed().as_millis() / CARET_BLINK.as_millis() + 1;
            wakes.push(self.input.caret_since + CARET_BLINK * blinks as u32);
        }
        if let Some(run) = self.run.as_ref() {
            let seconds = run.started.elapsed().as_secs() + 1;
            wakes.push(run.started + Duration::from_secs(seconds));
            wakes.push(self.motion.strip_at + STRIP_FRAME);
            if let Some((_, at)) = run.partial.as_ref() {
                if self.log.provisional.is_none() {
                    wakes.push(*at + PARTIAL_AFTER);
                }
            }
        }
        if self.input.hover.is_some()
            && self.input.hover_since.elapsed() < TOOLTIP_DELAY
            && self
                .input
                .hover
                .is_some_and(|hovered| self.tooltip_text(hovered).is_some())
        {
            wakes.push(self.input.hover_since + TOOLTIP_DELAY);
        }
        if let Some(wake) = wakes.iter().min() {
            if *wake <= now + Duration::from_millis(1) {
                self.tick();
            }
        }
        event_loop.set_control_flow(match wakes.into_iter().min() {
            Some(at) => ControlFlow::WaitUntil(at.max(now + Duration::from_millis(1))),
            None => ControlFlow::Wait,
        });
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: winit::event::StartCause) {
        if matches!(cause, winit::event::StartCause::ResumeTimeReached { .. }) {
            self.tick();
        }
    }
}
