use super::theme::{self, Accent};
use std::cell::Cell;
use std::f32::consts::TAU;
use tiny_skia::{
    Color, GradientStop, LinearGradient, Pixmap, Point, Shader, SpreadMode, Transform,
};

pub const KEY: u32 = 0xff00ff;
const STOPS: u32 = 12;
const SECONDS_PER_TURN: f32 = 12.0;

thread_local! {
    static PHASE: Cell<f32> = const { Cell::new(0.0) };
}

pub fn flowing() -> bool {
    theme::current_accent() == Accent::Rainbow && theme::motion() > 0.0
}

pub fn flow(seconds: f32) {
    let turned = seconds * theme::motion() / SECONDS_PER_TURN;
    PHASE.set((PHASE.get() + turned).fract());
}

pub fn hue(turn: f32) -> [f32; 3] {
    let (lightness, chroma) = if theme::plain() {
        (0.50, 0.14)
    } else {
        (0.78, 0.13)
    };
    let (b, a) = (turn * TAU).sin_cos();
    let (a, b) = (a * chroma, b * chroma);
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_35 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
    .map(|light| light.clamp(0.0, 1.0).powf(1.0 / 2.2))
}

pub fn now(turn: f32) -> [f32; 3] {
    hue(turn - PHASE.get())
}

pub fn keyed(color: Color) -> bool {
    color.red() == color.blue() && color.red() > color.green()
}

fn recolor(color: Color, turn: f32) -> Color {
    let neutral = color.green();
    let key = color.red() - neutral;
    let [r, g, b] = now(turn).map(|c| (neutral + key * c).min(1.0));
    Color::from_rgba(r, g, b, color.alpha()).unwrap_or(color)
}

pub fn tint(pixmap: &Pixmap, color: Color, x: f32, y: f32) -> Color {
    if !keyed(color) {
        return color;
    }
    let (w, h) = (pixmap.width() as f32, pixmap.height() as f32);
    recolor(color, (x * w + y * h) / (w * w + h * h))
}

pub fn shader(pixmap: &Pixmap, color: Color) -> Shader<'static> {
    if !keyed(color) {
        return Shader::SolidColor(color);
    }
    let stop = |i| i as f32 / STOPS as f32;
    LinearGradient::new(
        Point::zero(),
        Point::from_xy(pixmap.width() as f32, pixmap.height() as f32),
        (0..=STOPS)
            .map(|i| GradientStop::new(stop(i), recolor(color, stop(i))))
            .collect(),
        SpreadMode::Repeat,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(color))
}
