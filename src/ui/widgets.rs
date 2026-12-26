use crate::ui::canvas::{self, Align, TextRenderer, Weight};
use crate::ui::text_edit::TextEdit;
use crate::ui::theme::{self, Level, Scheme};
use std::time::{Duration, Instant};
use tiny_skia::{Color, Pixmap};

pub struct Canvas {
    pub pixmap: Pixmap,
    pub text: TextRenderer,
    pub scale: f32,
    pub shadows: Vec<ShadowMask>,
}

pub fn px(scale: f32, logical: f32) -> f32 {
    (logical * scale).round()
}

impl Canvas {
    pub fn px(&self, logical: f32) -> f32 {
        (logical * self.scale).round()
    }

    pub fn text_size(&self, logical: f32) -> f32 {
        logical * self.scale
    }

    #[allow(clippy::too_many_arguments)]
    pub fn label(
        &mut self,
        text: &str,
        area: Area,
        size: f32,
        weight: Weight,
        color: Color,
        align: Align,
    ) -> f32 {
        let size = self.text_size(size);
        let top = self
            .text
            .top_for_middle(area.y + area.h / 2.0, size, weight)
            .round();
        self.text.draw(
            &mut self.pixmap,
            text,
            area.x,
            top,
            size,
            weight,
            color,
            area.w.max(0.0),
            align,
        )
    }

    pub fn measure(&self, text: &str, size: f32, weight: Weight) -> f32 {
        self.text.measure(text, self.text_size(size), weight)
    }

    pub fn snapshot(&self, area: Area) -> Option<Snapshot> {
        let x = area.x.floor().max(0.0) as i32;
        let y = area.y.floor().max(0.0) as i32;
        let right = (area.right().ceil() as i32).min(self.pixmap.width() as i32);
        let bottom = (area.bottom().ceil() as i32).min(self.pixmap.height() as i32);
        if right <= x || bottom <= y {
            return None;
        }
        let mut pixels = Pixmap::new((right - x) as u32, (bottom - y) as u32)?;
        let width = self.pixmap.width() as i32;
        let row = ((right - x) * 4) as usize;
        let data = self.pixmap.data();
        let out = pixels.data_mut();
        for line in 0..(bottom - y) {
            let from = (((y + line) * width + x) * 4) as usize;
            let to = line as usize * row;
            out[to..to + row].copy_from_slice(&data[from..from + row]);
        }
        Some(Snapshot { pixels, x, y })
    }

    pub fn restore(&mut self, snapshot: &Snapshot) {
        self.fade_over(snapshot, 0.0);
    }

    pub fn restore_rounded(&mut self, snapshot: &Snapshot, radius: f32) {
        let width = self.pixmap.width() as i32;
        let (w, h) = (
            snapshot.pixels.width() as i32,
            snapshot.pixels.height() as i32,
        );
        let past = |at: i32, size: i32| {
            let middle = at as f32 + 0.5;
            (radius - middle)
                .max(middle - (size as f32 - radius))
                .max(0.0)
        };
        let before = snapshot.pixels.data();
        let data = self.pixmap.data_mut();
        for line in 0..h {
            let down = past(line, h);
            for column in 0..w {
                let covered = (radius - past(column, w).hypot(down) + 0.5).clamp(0.0, 1.0);
                let keep = (covered * 256.0) as u32;
                let from = ((line * w + column) * 4) as usize;
                let to = (((snapshot.y + line) * width + snapshot.x + column) * 4) as usize;
                for (new, old) in data[to..to + 4].iter_mut().zip(&before[from..from + 4]) {
                    *new = ((*old as u32 * keep + *new as u32 * (256 - keep)) >> 8) as u8;
                }
            }
        }
    }

    pub fn fade_over(&mut self, snapshot: &Snapshot, opacity: f32) {
        if opacity >= 0.999 {
            return;
        }
        let keep = ((1.0 - opacity.clamp(0.0, 1.0)) * 256.0) as u32;
        let take = 256 - keep;
        let width = self.pixmap.width() as i32;
        let (sw, sh) = (
            snapshot.pixels.width() as i32,
            snapshot.pixels.height() as i32,
        );
        let before = snapshot.pixels.data();
        let data = self.pixmap.data_mut();
        let row = (sw * 4) as usize;
        for line in 0..sh {
            let from = (line * sw * 4) as usize;
            let to = (((snapshot.y + line) * width + snapshot.x) * 4) as usize;
            for (new, old) in data[to..to + row].iter_mut().zip(&before[from..from + row]) {
                *new = ((*old as u32 * keep + *new as u32 * take) >> 8) as u8;
            }
        }
    }
}

pub struct Snapshot {
    pixels: Pixmap,
    x: i32,
    y: i32,
}

impl Snapshot {
    pub fn fits(&self, pixmap: &Pixmap) -> bool {
        self.x + self.pixels.width() as i32 <= pixmap.width() as i32
            && self.y + self.pixels.height() as i32 <= pixmap.height() as i32
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area {
            x,
            y,
            w: w.max(0.0),
            h: h.max(0.0),
        }
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn inset(&self, by: f32) -> Area {
        Area::new(
            self.x + by,
            self.y + by,
            self.w - by * 2.0,
            self.h - by * 2.0,
        )
    }

    pub fn middle_y(&self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn clip(&self) -> (i32, i32, i32, i32) {
        (
            self.x.floor() as i32,
            self.y.floor() as i32,
            self.right().ceil() as i32,
            self.bottom().ceil() as i32,
        )
    }

    pub fn intersect(&self, other: &Area) -> Area {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Area::new(
            x,
            y,
            self.right().min(other.right()) - x,
            self.bottom().min(other.bottom()) - y,
        )
    }
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}

impl Default for Tween {
    fn default() -> Tween {
        Tween::settled(0.0)
    }
}

impl Tween {
    pub fn settled(value: f32) -> Tween {
        let start = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        Tween {
            from: value,
            to: value,
            start,
            duration: Duration::from_millis(1),
        }
    }

    pub fn toward(&mut self, target: f32, milliseconds: u64) {
        if (self.to - target).abs() < f32::EPSILON {
            return;
        }
        let Some(milliseconds) = theme::motion_ms(milliseconds) else {
            *self = Tween::settled(target);
            return;
        };
        *self = Tween {
            from: self.value(),
            to: target,
            start: Instant::now(),
            duration: Duration::from_millis(milliseconds.max(1)),
        };
    }

    pub fn value(&self) -> f32 {
        let t = (self.start.elapsed().as_secs_f32() / self.duration.as_secs_f32()).min(1.0);
        self.from + (self.to - self.from) * ease(t)
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn running(&self) -> bool {
        self.start.elapsed() < self.duration
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tone {
    #[default]
    Plain,
    Primary,
    Danger,
}

#[derive(Clone, Copy, Default)]
pub struct Look {
    pub tone: Tone,
    pub hover: f32,
    pub pressed: bool,
    pub enabled: bool,
    pub focused: bool,
}

impl Look {
    pub fn new(hover: f32, enabled: bool) -> Look {
        Look {
            hover,
            enabled,
            ..Look::default()
        }
    }
}

fn text_color(look: &Look) -> Color {
    match look.tone {
        Tone::Primary => theme::paper(),
        Tone::Danger => theme::pure_white(),
        Tone::Plain if look.enabled => theme::ink(1.0),
        Tone::Plain => theme::ink_disabled(),
    }
}

const BUTTON_GLOW: f32 = 0.16;

fn button_body(c: &mut Canvas, area: Area, look: &Look) {
    let radius = c.px(theme::RADIUS);
    let (mut top, mut bottom) = match look.tone {
        Tone::Plain => (
            theme::surface(Level::ButtonTop),
            theme::surface(Level::ButtonBottom),
        ),
        Tone::Primary => (theme::primary(), theme::primary()),
        Tone::Danger => (theme::danger(), theme::danger()),
    };
    let glow = match look.tone {
        Tone::Plain => theme::ink(1.0),
        Tone::Primary => theme::paper(),
        Tone::Danger => theme::pure_white(),
    };
    if look.enabled {
        let lit = look.hover.max(look.focused as u8 as f32) * BUTTON_GLOW;
        top = theme::mix(top, glow, lit);
        bottom = theme::mix(bottom, glow, lit);
    }
    if look.pressed && look.enabled {
        std::mem::swap(&mut top, &mut bottom);
    }
    if !look.enabled {
        top = theme::faded(top, 0.5);
        bottom = theme::faded(bottom, 0.5);
    }
    canvas::fill_rounded_gradient(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        top,
        bottom,
    );
    if look.tone == Tone::Plain && theme::scheme() == Scheme::Plain {
        let width = c.px(1.0).max(1.0);
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            radius,
            width,
            theme::surface(Level::Border),
        );
    }
}

pub fn button(c: &mut Canvas, area: Area, label: &str, look: Look) {
    button_body(c, area, &look);
    let color = if look.pressed && look.enabled && look.tone == Tone::Plain {
        theme::accent()
    } else {
        text_color(&look)
    };
    let weight = if look.tone == Tone::Primary {
        Weight::Bold
    } else {
        Weight::Regular
    };
    let inner = Area::new(area.x + c.px(8.0), area.y, area.w - c.px(16.0), area.h);
    c.label(label, inner, theme::TEXT_SIZE, weight, color, Align::Center);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Folder,
    Open,
}

pub fn icon_button(c: &mut Canvas, area: Area, glyph: Glyph, look: Look) {
    button_body(c, area, &look);
    let color = if look.pressed && look.enabled {
        theme::accent()
    } else {
        text_color(&look)
    };
    let u = c.scale;
    let line = (1.4 * u).max(1.0);
    let at = |x: f32, y: f32| (area.x + area.w / 2.0 + x * u, area.y + area.h / 2.0 + y * u);
    match glyph {
        Glyph::Folder => {
            let outline = [
                at(-7.0, -5.0),
                at(-2.5, -5.0),
                at(-1.0, -3.0),
                at(7.0, -3.0),
                at(7.0, 5.5),
                at(-7.0, 5.5),
                at(-7.0, -5.0),
            ];
            canvas::stroke_polyline(&mut c.pixmap, &outline, line, color);
        }
        Glyph::Open => {
            let frame = [
                at(-0.5, -4.0),
                at(-5.5, -4.0),
                at(-5.5, 5.5),
                at(4.0, 5.5),
                at(4.0, 0.5),
            ];
            canvas::stroke_polyline(&mut c.pixmap, &frame, line, color);
            canvas::stroke_polyline(&mut c.pixmap, &[at(-0.5, 0.5), at(6.0, -6.0)], line, color);
            canvas::stroke_polyline(
                &mut c.pixmap,
                &[at(1.5, -6.0), at(6.0, -6.0), at(6.0, -1.5)],
                line,
                color,
            );
        }
    }
}

pub fn quiet_button(c: &mut Canvas, area: Area, label: &str, look: Look, color: Color) {
    let radius = c.px(theme::RADIUS);
    if look.enabled && look.hover > 0.0 {
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            radius,
            theme::with_alpha(theme::ink(0.08), look.hover),
        );
    }
    let border = theme::mix(
        theme::ink(0.18),
        theme::accent(),
        if look.focused { 1.0 } else { look.hover * 0.7 },
    );
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        px(c.scale, 1.0).max(1.0),
        border,
    );
    let color = if look.enabled {
        color
    } else {
        theme::ink_disabled()
    };
    c.label(
        label,
        area,
        theme::SMALL_TEXT_SIZE,
        Weight::Bold,
        color,
        Align::Center,
    );
}

pub fn filter_strip(c: &mut Canvas, area: Area) {
    let line = px(c.scale, 1.0).max(1.0);
    if theme::glass() {
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            px(c.scale, theme::RADIUS),
            theme::surface(Level::Tree),
        );
    }
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        px(c.scale, theme::RADIUS),
        line,
        theme::ink(0.14),
    );
}

pub fn filter_segment(
    c: &mut Canvas,
    area: Area,
    name: &str,
    count: &str,
    look: Look,
    color: Color,
    shown: bool,
) {
    let inset = px(c.scale, 2.0);
    let side = px(c.scale, 1.0);
    let chip = Area::new(
        area.x + side,
        area.y + inset,
        area.w - side * 2.0,
        area.h - inset * 2.0,
    );
    let radius = (px(c.scale, theme::RADIUS) - inset).max(1.0);
    let lit = look.enabled && shown;
    if lit {
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            chip.x,
            chip.y,
            chip.w,
            chip.h,
            radius,
            theme::with_alpha(color, 0.16 + look.hover * 0.08),
        );
    } else if look.enabled && look.hover > 0.0 {
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            chip.x,
            chip.y,
            chip.w,
            chip.h,
            radius,
            theme::with_alpha(theme::ink(0.08), look.hover),
        );
    }
    if look.focused {
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            chip.x,
            chip.y,
            chip.w,
            chip.h,
            radius,
            px(c.scale, 1.0).max(1.0),
            theme::accent(),
        );
    }
    let (name_color, count_color) = if !look.enabled {
        (theme::ink_disabled(), theme::ink_disabled())
    } else if shown {
        (color, theme::ink_secondary())
    } else {
        (theme::ink_secondary(), theme::ink_secondary())
    };
    let pad = px(c.scale, 8.0);
    let name_w = c.measure(name, theme::SMALL_TEXT_SIZE, Weight::Bold);
    c.label(
        name,
        Area::new(area.x + pad, area.y, name_w + 1.0, area.h),
        theme::SMALL_TEXT_SIZE,
        Weight::Bold,
        name_color,
        Align::Left,
    );
    let x = area.x + pad + name_w + px(c.scale, 5.0);
    c.label(
        count,
        Area::new(x, area.y, (area.right() - x).max(1.0), area.h),
        theme::SMALL_TEXT_SIZE,
        Weight::Regular,
        count_color,
        Align::Left,
    );
}

pub fn filter_segment_width(c: &Canvas, name: &str, count: &str) -> f32 {
    (c.measure(name, theme::SMALL_TEXT_SIZE, Weight::Bold)
        + c.measure(count, theme::SMALL_TEXT_SIZE, Weight::Regular)
        + px(c.scale, 21.0))
    .ceil()
}

pub fn button_width(c: &Canvas, label: &str) -> f32 {
    (c.measure(label, theme::TEXT_SIZE, Weight::Regular) + c.px(28.0)).ceil()
}

pub fn checkbox(c: &mut Canvas, area: Area, label: &str, checked: f32, look: Look) {
    let size = c.px(theme::CHECK_SIZE);
    let x = area.x;
    let y = (area.middle_y() - size / 2.0).round();
    let radius = c.px(3.0);
    let field = theme::surface(Level::Tree);
    canvas::fill_rounded_rect(&mut c.pixmap, x, y, size, size, radius, field);
    if checked > 0.0 {
        let (top, bottom) = if look.enabled {
            (theme::accent(), theme::accent_deep())
        } else {
            (theme::ink_disabled(), theme::ink_disabled())
        };
        canvas::fill_rounded_gradient(
            &mut c.pixmap,
            x,
            y,
            size,
            size,
            radius,
            theme::with_alpha(top, checked),
            theme::with_alpha(bottom, checked),
        );
        let points = [
            (x + size * 0.24, y + size * 0.52),
            (x + size * 0.43, y + size * 0.70),
            (x + size * 0.77, y + size * 0.31),
        ];
        let first =
            ((points[1].0 - points[0].0).powi(2) + (points[1].1 - points[0].1).powi(2)).sqrt();
        let second =
            ((points[2].0 - points[1].0).powi(2) + (points[2].1 - points[1].1).powi(2)).sqrt();
        let drawn = (first + second) * checked;
        let mut tick = vec![points[0]];
        if drawn <= first {
            let t = drawn / first;
            tick.push((
                points[0].0 + (points[1].0 - points[0].0) * t,
                points[0].1 + (points[1].1 - points[0].1) * t,
            ));
        } else {
            let t = (drawn - first) / second;
            tick.push(points[1]);
            tick.push((
                points[1].0 + (points[2].0 - points[1].0) * t,
                points[1].1 + (points[2].1 - points[1].1) * t,
            ));
        }
        canvas::stroke_polyline(&mut c.pixmap, &tick, px(c.scale, 1.8), theme::paper());
    }
    let hover = if look.enabled { look.hover } else { 0.0 };
    let border = theme::mix(
        theme::mix(theme::surface(Level::Border), theme::ink(0.35), 0.5),
        theme::accent(),
        hover.max(look.focused as u8 as f32),
    );
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        x,
        y,
        size,
        size,
        radius,
        px(c.scale, 1.0).max(1.0),
        border,
    );
    let text = Area::new(
        x + size + c.px(8.0),
        area.y,
        area.w - size - c.px(8.0),
        area.h,
    );
    c.label(
        label,
        text,
        theme::TEXT_SIZE,
        Weight::Regular,
        text_color(&look),
        Align::Left,
    );
}

pub fn checkbox_width(c: &Canvas, label: &str) -> f32 {
    c.px(theme::CHECK_SIZE) + c.px(8.0) + c.measure(label, theme::TEXT_SIZE, Weight::Regular).ceil()
}

pub fn switch(c: &mut Canvas, area: Area, label: &str, on: f32, look: Look) {
    let (w, h) = (c.px(32.0), c.px(18.0));
    let x = area.right() - w;
    let y = (area.middle_y() - h / 2.0).round();
    let off_track = theme::mix(theme::surface(Level::Tree), theme::ink(1.0), 0.12);
    canvas::fill_rounded_rect(
        &mut c.pixmap,
        x,
        y,
        w,
        h,
        h / 2.0,
        theme::mix(off_track, theme::accent_deep(), on),
    );
    let border = theme::mix(
        theme::surface(Level::Border),
        theme::accent(),
        look.hover.max(look.focused as u8 as f32),
    );
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        x,
        y,
        w,
        h,
        h / 2.0,
        px(c.scale, 1.0).max(1.0),
        border,
    );
    let knob = h - c.px(6.0);
    let travel = w - knob - c.px(6.0);
    let knob_color = theme::mix(theme::ink(0.75), theme::accent(), on);
    canvas::fill_circle(
        &mut c.pixmap,
        x + px(c.scale, 3.0) + knob / 2.0 + travel * on,
        y + h / 2.0,
        knob / 2.0,
        knob_color,
    );
    let text = Area::new(area.x, area.y, area.w - w - c.px(12.0), area.h);
    c.label(
        label,
        text,
        theme::TEXT_SIZE,
        Weight::Regular,
        text_color(&look),
        Align::Left,
    );
}

pub const SWATCH: f32 = 24.0;

pub fn swatch(c: &mut Canvas, area: Area, color: Color, selected: f32, look: Look) {
    let radius = area.w / 2.0;
    let ring = (selected * 0.9).max(if look.focused { 0.6 } else { look.hover * 0.35 });
    if ring > 0.0 {
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            radius,
            px(c.scale, 1.5).max(1.0),
            theme::ink(ring),
        );
    }
    let Some(mut dot) = Pixmap::new(area.w.ceil() as u32, area.h.ceil() as u32) else {
        return;
    };
    canvas::fill_circle(&mut dot, radius, radius, radius - px(c.scale, 4.0), color);
    canvas::draw_image(&mut c.pixmap, &dot, area.x, area.y, area.w, area.h, 1.0);
}

pub fn slider(c: &mut Canvas, area: Area, fraction: f32, look: Look) {
    let knob = c.px(14.0);
    let line = c.px(4.0);
    let start = area.x + knob / 2.0;
    let span = area.w - knob;
    let y = (area.middle_y() - line / 2.0).round();
    let at = start + span * fraction.clamp(0.0, 1.0);
    let track = theme::mix(theme::surface(Level::Tree), theme::ink(1.0), 0.16);
    canvas::fill_rounded_rect(&mut c.pixmap, start, y, span, line, line / 2.0, track);
    let fill = if look.enabled {
        theme::accent_deep()
    } else {
        theme::ink_disabled()
    };
    canvas::fill_rounded_rect(&mut c.pixmap, start, y, at - start, line, line / 2.0, fill);
    let hover = if look.enabled { look.hover } else { 0.0 };
    let color = if look.enabled {
        theme::mix(theme::accent(), theme::ink(1.0), hover * 0.35)
    } else {
        theme::ink_disabled()
    };
    canvas::fill_circle(&mut c.pixmap, at, y + line / 2.0, knob / 2.0, color);
    if look.focused {
        let ring = knob + c.px(4.0);
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            at - ring / 2.0,
            y + line / 2.0 - ring / 2.0,
            ring,
            ring,
            ring / 2.0,
            px(c.scale, 1.0).max(1.0),
            theme::accent(),
        );
    }
}

pub fn slider_fraction(c: &Canvas, area: Area, x: f32) -> f32 {
    let knob = c.px(14.0);
    ((x - area.x - knob / 2.0) / (area.w - knob).max(1.0)).clamp(0.0, 1.0)
}

pub fn segmented(
    c: &mut Canvas,
    area: Area,
    options: &[&str],
    selected: usize,
    position: f32,
    hovers: &[f32],
    focused: bool,
) -> Vec<Area> {
    let radius = c.px(theme::RADIUS);
    canvas::fill_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        theme::surface(Level::Tree),
    );
    let border = if focused {
        theme::accent()
    } else {
        theme::surface(Level::Border)
    };
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        px(c.scale, 1.0).max(1.0),
        border,
    );
    let width = area.w / options.len().max(1) as f32;
    let mut areas = Vec::new();
    let pill = Area::new(
        (area.x + width * position).round(),
        area.y,
        width.round(),
        area.h,
    )
    .inset(c.px(2.0));
    for (i, hover) in hovers
        .iter()
        .enumerate()
        .filter(|(i, hover)| *i != selected && **hover > 0.0)
    {
        let inner = Area::new(
            (area.x + width * i as f32).round(),
            area.y,
            width.round(),
            area.h,
        )
        .inset(c.px(2.0));
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            inner.x,
            inner.y,
            inner.w,
            inner.h,
            radius - px(c.scale, 2.0),
            theme::with_alpha(theme::surface(Level::RowHover), *hover),
        );
    }
    canvas::fill_rounded_gradient(
        &mut c.pixmap,
        pill.x,
        pill.y,
        pill.w,
        pill.h,
        radius - px(c.scale, 2.0),
        theme::surface(Level::ButtonTop),
        theme::surface(Level::ButtonBottom),
    );
    for (i, option) in options.iter().enumerate() {
        let part = Area::new(
            (area.x + width * i as f32).round(),
            area.y,
            width.round(),
            area.h,
        );
        let near = (1.0 - (i as f32 - position).abs()).clamp(0.0, 1.0);
        let color = theme::mix(theme::ink_secondary(), theme::ink(1.0), near);
        c.label(
            option,
            part,
            theme::TEXT_SIZE,
            if i == selected {
                Weight::Bold
            } else {
                Weight::Regular
            },
            color,
            Align::Center,
        );
        areas.push(part);
    }
    areas
}

pub fn combo(c: &mut Canvas, area: Area, label: &str, look: Look, open: bool) {
    button_body(
        c,
        area,
        &Look {
            hover: if open { 1.0 } else { look.hover },
            ..look
        },
    );
    let arrow = c.px(10.0);
    let inner = Area::new(
        area.x + c.px(10.0),
        area.y,
        area.w - c.px(20.0) - arrow - c.px(6.0),
        area.h,
    );
    c.label(
        label,
        inner,
        theme::TEXT_SIZE,
        Weight::Regular,
        text_color(&look),
        Align::Left,
    );
    let ax = area.right() - c.px(10.0) - arrow;
    let ay = area.middle_y();
    let color = if look.enabled {
        theme::ink_secondary()
    } else {
        theme::ink_disabled()
    };
    let tip = if open { -1.0 } else { 1.0 } * arrow * 0.25;
    canvas::stroke_polyline(
        &mut c.pixmap,
        &[
            (ax, ay - tip),
            (ax + arrow / 2.0, ay + tip),
            (ax + arrow, ay - tip),
        ],
        px(c.scale, 1.5),
        color,
    );
}

pub struct TabLook<'a> {
    pub label: &'a str,
    pub icon: Option<&'a Pixmap>,
    pub glow: Option<&'a Pixmap>,
    pub selected: f32,
    pub hover: f32,
    pub dimmed: bool,
    pub focused: bool,
}

pub const TAB_ICON: f32 = 50.0;
pub const TAB_TEXT: f32 = 15.0;
pub const TAB_WIDTH: f32 = 68.0;

pub fn tab(c: &mut Canvas, area: Area, look: TabLook) {
    let radius = c.px(theme::RADIUS);
    if look.focused {
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            radius,
            px(c.scale, 1.0).max(1.0),
            theme::accent(),
        );
    }
    if look.selected > 0.0 {
        let bar_w = (area.w * 0.5 * (0.4 + 0.6 * look.selected)).round();
        let bar_h = px(c.scale, 3.0);
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            (area.x + (area.w - bar_w) / 2.0).round(),
            (area.bottom() - bar_h - px(c.scale, 2.0)).round(),
            bar_w,
            bar_h,
            bar_h / 2.0,
            theme::accent_alpha(look.selected),
        );
    }
    let body = Area::new(area.x, area.y, area.w, area.h - px(c.scale, 6.0));
    if let Some(icon) = look.icon {
        let size = icon.width() as f32;
        let x = (body.x + (body.w - size) / 2.0).round();
        let y = (body.y + (body.h - size) / 2.0).round();
        let lit = look.selected.max(look.hover * 0.8);
        let opacity = if look.dimmed {
            0.28 + 0.2 * look.hover
        } else {
            let idle = if theme::plain() { 0.85 } else { 0.65 };
            idle + (1.0 - idle) * lit
        };
        if let Some(glow) = look
            .glow
            .filter(|_| !look.dimmed && !theme::plain() && lit > 0.0)
        {
            let side = glow.width() as f32;
            let offset = ((side - size) / 2.0).round();
            canvas::draw_image(
                &mut c.pixmap,
                glow,
                x - offset,
                y - offset,
                side,
                side,
                0.9 * lit,
            );
        }
        canvas::draw_image(&mut c.pixmap, icon, x, y, size, size, opacity);
        return;
    }
    let color = if look.dimmed {
        theme::ink_disabled()
    } else {
        theme::mix(
            theme::ink_secondary(),
            theme::ink(1.0),
            look.selected.max(look.hover),
        )
    };
    c.label(
        look.label,
        body,
        TAB_TEXT,
        Weight::Bold,
        color,
        Align::Center,
    );
}

pub struct FieldLook<'a> {
    pub edit: &'a TextEdit,
    pub focused: bool,
    pub hover: f32,
    pub enabled: bool,
    pub invalid: bool,
    pub placeholder: &'a str,
    pub caret_on: bool,
}

pub fn field(c: &mut Canvas, area: Area, look: FieldLook) {
    let radius = c.px(theme::RADIUS);
    let fill = if look.enabled {
        theme::surface(Level::Field)
    } else {
        theme::faded(theme::surface(Level::Field), 0.6)
    };
    canvas::fill_rounded_rect(&mut c.pixmap, area.x, area.y, area.w, area.h, radius, fill);
    let border = if look.invalid {
        theme::error()
    } else if look.focused {
        theme::accent()
    } else {
        theme::mix(
            theme::surface(Level::Border),
            theme::accent(),
            if look.enabled { look.hover * 0.8 } else { 0.0 },
        )
    };
    let width = if look.focused || look.invalid {
        c.px(1.5)
    } else {
        c.px(1.0)
    };
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        width.max(1.0),
        border,
    );

    let pad = c.px(8.0);
    let inner = Area::new(area.x + pad, area.y, area.w - pad * 2.0, area.h);
    let size = c.text_size(theme::TEXT_SIZE);
    let text = &look.edit.text;
    let top = c
        .text
        .top_for_middle(area.middle_y(), size, Weight::Regular)
        .round();
    if text.is_empty() && !look.placeholder.is_empty() {
        let placeholder = look.placeholder;
        c.text.draw(
            &mut c.pixmap,
            placeholder,
            inner.x,
            top,
            size,
            Weight::Regular,
            theme::ink_disabled(),
            inner.w,
            Align::Left,
        );
    }
    let caret_x = c
        .text
        .measure(&text[..look.edit.caret], size, Weight::Regular);
    let full = c.text.measure(text, size, Weight::Regular);
    let shift = if look.focused {
        (caret_x - inner.w + c.px(2.0))
            .max(0.0)
            .min((full - inner.w + c.px(2.0)).max(0.0))
    } else {
        0.0
    };
    c.text.set_clip(Some(inner.clip()));
    if look.focused && look.edit.has_selection() {
        let (start, end) = look.edit.selection();
        let x0 = inner.x - shift + c.text.measure(&text[..start], size, Weight::Regular);
        let x1 = inner.x - shift + c.text.measure(&text[..end], size, Weight::Regular);
        let selection =
            Area::new(x0, area.y + c.px(5.0), x1 - x0, area.h - c.px(10.0)).intersect(&inner);
        canvas::fill_rect(
            &mut c.pixmap,
            selection.x,
            selection.y,
            selection.w,
            selection.h,
            theme::accent_alpha(0.35),
        );
    }
    let color = if look.enabled {
        theme::ink(1.0)
    } else {
        theme::ink_disabled()
    };
    c.text.draw_run(
        &mut c.pixmap,
        text,
        inner.x - shift,
        top,
        size,
        Weight::Regular,
        color,
    );
    c.text.set_clip(None);
    if look.focused && look.caret_on {
        let x = (inner.x - shift + caret_x).round();
        canvas::fill_rect(
            &mut c.pixmap,
            x,
            area.y + px(c.scale, 6.0),
            px(c.scale, 1.0).max(1.0),
            area.h - px(c.scale, 12.0),
            theme::ink(0.9),
        );
    }
}

pub fn field_offset(c: &Canvas, area: Area, edit: &TextEdit, focused: bool, x: f32) -> usize {
    let pad = c.px(8.0);
    let inner_w = area.w - pad * 2.0;
    let size = c.text_size(theme::TEXT_SIZE);
    let caret_x = c
        .text
        .measure(&edit.text[..edit.caret], size, Weight::Regular);
    let full = c.text.measure(&edit.text, size, Weight::Regular);
    let shift = if focused {
        (caret_x - inner_w + c.px(2.0))
            .max(0.0)
            .min((full - inner_w + c.px(2.0)).max(0.0))
    } else {
        0.0
    };
    c.text
        .offset_at(&edit.text, size, Weight::Regular, x - area.x - pad + shift)
}

pub fn scrollbar(
    c: &mut Canvas,
    track: Area,
    content: f32,
    view: f32,
    offset: f32,
    hover: f32,
    horizontal: bool,
) -> Option<Area> {
    if content <= view + 0.5 {
        return None;
    }
    let length = if horizontal { track.w } else { track.h };
    let handle_length = (length * view / content).max(c.px(24.0)).min(length);
    let position = (offset / (content - view)).clamp(0.0, 1.0) * (length - handle_length);
    let thickness = if horizontal { track.h } else { track.w };
    let thin = thickness * (0.5 + 0.5 * hover);
    let handle = if horizontal {
        Area::new(
            track.x + position,
            track.bottom() - thin - c.px(1.0),
            handle_length,
            thin,
        )
    } else {
        Area::new(
            track.right() - thin - c.px(1.0),
            track.y + position,
            thin,
            handle_length,
        )
    };
    let color = theme::mix(theme::accent_alpha(0.55), theme::accent(), hover);
    canvas::fill_rounded_rect(
        &mut c.pixmap,
        handle.x,
        handle.y,
        handle.w,
        handle.h,
        thin / 2.0,
        color,
    );
    Some(if horizontal {
        Area::new(handle.x, track.y, handle.w, track.h)
    } else {
        Area::new(track.x, handle.y, track.w, handle.h)
    })
}

const SHADOWS_KEPT: usize = 4;

pub struct ShadowMask {
    key: [u32; 7],
    width: usize,
    alpha: Vec<u8>,
}

fn div255(value: u32) -> u32 {
    (value + 128 + ((value + 128) >> 8)) >> 8
}

pub fn shadow(c: &mut Canvas, area: Area, radius: f32, strength: f32) {
    let steps = 6;
    let spread = c.px(10.0);
    let drop = px(c.scale, 3.0);
    let left = (area.x - spread).floor();
    let top = (area.y - spread + drop).floor();
    let (dx, dy) = (area.x - left, area.y + drop - top);
    let plain = theme::plain();
    let key = [
        area.w.to_bits(),
        area.h.to_bits(),
        radius.to_bits(),
        strength.to_bits(),
        spread.to_bits(),
        dx.to_bits() ^ dy.to_bits().rotate_left(16),
        plain as u32,
    ];
    let index = match c.shadows.iter().position(|mask| mask.key == key) {
        Some(index) => index,
        None => {
            let w = (area.w + spread * 2.0).ceil() as u32 + 2;
            let h = (area.h + spread * 2.0).ceil() as u32 + 2;
            let Some(mut layer) = Pixmap::new(w, h) else {
                return;
            };
            for i in (1..=steps).rev() {
                let grow = spread * i as f32 / steps as f32;
                let alpha = strength * 0.05 * (1.0 - i as f32 / (steps + 1) as f32);
                let color = theme::rgba(0, 0, 0, alpha * if plain { 0.6 } else { 1.6 });
                canvas::fill_rounded_rect(
                    &mut layer,
                    dx - grow,
                    dy - grow,
                    area.w + grow * 2.0,
                    area.h + grow * 2.0,
                    radius + grow,
                    color,
                );
            }
            if c.shadows.len() >= SHADOWS_KEPT {
                c.shadows.remove(0);
            }
            let alpha = layer.data().chunks_exact(4).map(|pixel| pixel[3]).collect();
            c.shadows.push(ShadowMask {
                key,
                width: w as usize,
                alpha,
            });
            c.shadows.len() - 1
        }
    };
    let mask = &c.shadows[index];
    let (cw, ch) = (c.pixmap.width() as i32, c.pixmap.height() as i32);
    let (mw, mh) = (
        mask.width as i32,
        (mask.alpha.len() / mask.width.max(1)) as i32,
    );
    let (left, top) = (left as i32, top as i32);
    let (inner_top, inner_bottom) = (area.y.ceil() as i32 + 1, area.bottom().floor() as i32 - 1);
    let (inner_left, inner_right) = (area.x.ceil() as i32 + 1, area.right().floor() as i32 - 1);
    let corner = radius.ceil() as i32;
    let data = c.pixmap.data_mut();
    for y in top.max(0)..(top + mh).min(ch) {
        let (skip_from, skip_to) = if y >= inner_top + corner && y < inner_bottom - corner {
            (inner_left, inner_right)
        } else if y >= inner_top && y < inner_bottom {
            (inner_left + corner, inner_right - corner)
        } else {
            (0, 0)
        };
        let row = &mask.alpha[((y - top) * mw) as usize..((y - top + 1) * mw) as usize];
        for x in left.max(0)..(left + mw).min(cw) {
            if x >= skip_from && x < skip_to {
                continue;
            }
            let a = row[(x - left) as usize] as u32;
            if a == 0 {
                continue;
            }
            let inv = 255 - a;
            let i = ((y * cw + x) * 4) as usize;
            let pixel = &mut data[i..i + 4];
            pixel[0] = div255(pixel[0] as u32 * inv) as u8;
            pixel[1] = div255(pixel[1] as u32 * inv) as u8;
            pixel[2] = div255(pixel[2] as u32 * inv) as u8;
            pixel[3] = (a + div255(pixel[3] as u32 * inv)) as u8;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub label: String,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub separator: bool,
}

impl MenuItem {
    pub fn new(label: impl Into<String>) -> MenuItem {
        MenuItem {
            label: label.into(),
            enabled: true,
            checked: None,
            separator: false,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> MenuItem {
        self.enabled = enabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> MenuItem {
        self.checked = Some(checked);
        self
    }

    pub fn separated(mut self) -> MenuItem {
        self.separator = true;
        self
    }
}

pub const MENU_ROW: f32 = 26.0;
pub const MENU_PAD: f32 = 4.0;

pub fn menu_size(c: &Canvas, items: &[MenuItem], minimum: f32) -> (f32, f32) {
    let text = items
        .iter()
        .map(|index| c.measure(&index.label, theme::TEXT_SIZE, Weight::Regular))
        .fold(0.0, f32::max);
    let separators = items.iter().filter(|index| index.separator).count() as f32;
    let w = (text + c.px(52.0)).max(minimum).ceil();
    let h = c.px(MENU_ROW) * items.len() as f32 + c.px(MENU_PAD) * 2.0 + separators * c.px(9.0);
    (w, h)
}

pub fn menu(
    c: &mut Canvas,
    area: Area,
    items: &[MenuItem],
    hovers: &[f32],
    selected: Option<usize>,
) -> Vec<Area> {
    let radius = c.px(theme::RADIUS);
    shadow(c, area, radius, 1.0);
    canvas::fill_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        theme::surface(Level::Menu),
    );
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        px(c.scale, 1.0).max(1.0),
        theme::surface(Level::Border),
    );
    let mut y = area.y + c.px(MENU_PAD);
    let mut areas = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if item.separator {
            canvas::fill_rect(
                &mut c.pixmap,
                area.x + px(c.scale, 8.0),
                y + px(c.scale, 4.0),
                area.w - px(c.scale, 16.0),
                px(c.scale, 1.0).max(1.0),
                theme::ink(0.10),
            );
            y += c.px(9.0);
        }
        let row = Area::new(
            area.x + c.px(MENU_PAD),
            y,
            area.w - c.px(MENU_PAD) * 2.0,
            c.px(MENU_ROW),
        );
        let hover = hovers.get(i).copied().unwrap_or(0.0) * if item.enabled { 1.0 } else { 0.0 };
        if hover > 0.0 {
            canvas::fill_rounded_gradient(
                &mut c.pixmap,
                row.x,
                row.y,
                row.w,
                row.h,
                px(c.scale, 4.0),
                theme::with_alpha(theme::accent(), hover),
                theme::with_alpha(theme::accent_deep(), hover),
            );
        }
        let ink = if item.enabled {
            theme::mix(theme::ink(1.0), theme::paper(), hover)
        } else {
            theme::ink_disabled()
        };
        let check = item.checked == Some(true) || selected == Some(i);
        if check {
            let x = row.x + c.px(9.0);
            let m = row.middle_y();
            let s = c.px(9.0);
            canvas::stroke_polyline(
                &mut c.pixmap,
                &[(x, m), (x + s * 0.35, m + s * 0.35), (x + s, m - s * 0.4)],
                px(c.scale, 1.6),
                if hover > 0.5 {
                    theme::paper()
                } else {
                    theme::accent()
                },
            );
        }
        let text = Area::new(row.x + c.px(26.0), row.y, row.w - c.px(32.0), row.h);
        c.label(
            &item.label,
            text,
            theme::TEXT_SIZE,
            Weight::Regular,
            ink,
            Align::Left,
        );
        areas.push(row);
        y += c.px(MENU_ROW);
    }
    areas
}

pub fn wrapped(c: &Canvas, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let current = &lines[lines.len() - 1];
        let longer = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if current.is_empty() || c.measure(&longer, size, Weight::Regular) <= width {
            *lines.last_mut().unwrap() = longer;
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

pub fn tooltip(c: &mut Canvas, anchor: Area, text: &str, bounds: Area) -> Area {
    let pad = c.px(8.0);
    let w = (c.measure(text, theme::SMALL_TEXT_SIZE, Weight::Regular) + pad * 2.0)
        .ceil()
        .min(bounds.w - c.px(8.0));
    let lines = wrapped(c, text, theme::SMALL_TEXT_SIZE, w - pad * 2.0 + 1.0);
    let line_h = c.px(16.0);
    let h = c.px(8.0) + line_h * lines.len() as f32;
    let mut x = (anchor.x + anchor.w / 2.0 - w / 2.0).round();
    x = x.clamp(bounds.x + c.px(4.0), bounds.right() - w - c.px(4.0));
    let mut y = anchor.bottom() + c.px(6.0);
    if y + h > bounds.bottom() - c.px(4.0) {
        y = anchor.y - h - c.px(6.0);
    }
    let area = Area::new(x, y.round(), w, h);
    let radius = c.px(5.0);
    shadow(c, area, radius, 0.6);
    canvas::fill_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        theme::surface(Level::Menu),
    );
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        px(c.scale, 1.0).max(1.0),
        theme::ink(0.2),
    );
    for (index, line) in lines.iter().enumerate() {
        c.label(
            line,
            Area::new(
                area.x + pad,
                area.y + c.px(4.0) + line_h * index as f32,
                area.w - pad * 2.0,
                line_h,
            ),
            theme::SMALL_TEXT_SIZE,
            Weight::Regular,
            theme::ink(1.0),
            Align::Left,
        );
    }
    area
}

pub fn card(c: &mut Canvas, area: Area, title: &str) -> Area {
    let radius = c.px(theme::RADIUS + 2.0);
    shadow(c, area, radius, 1.4);
    canvas::fill_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        theme::surface(Level::Card),
    );
    canvas::stroke_rounded_rect(
        &mut c.pixmap,
        area.x,
        area.y,
        area.w,
        area.h,
        radius,
        px(c.scale, 1.0).max(1.0),
        theme::surface(Level::Border),
    );
    let pad = c.px(theme::CARD_PADDING);
    let title_area = Area::new(
        area.x + pad,
        area.y + c.px(10.0),
        area.w - pad * 2.0,
        c.px(30.0),
    );
    c.label(
        title,
        title_area,
        theme::TITLE_TEXT_SIZE,
        Weight::Bold,
        theme::ink(1.0),
        Align::Left,
    );
    Area::new(
        area.x + pad,
        title_area.bottom() + c.px(8.0),
        area.w - pad * 2.0,
        area.bottom() - title_area.bottom() - c.px(8.0) - pad,
    )
}
