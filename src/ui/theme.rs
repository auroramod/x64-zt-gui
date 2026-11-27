use std::cell::Cell;
use tiny_skia::Color;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    Aurora,
    Plain,
}

thread_local! {
    static SCHEME: Cell<Scheme> = const { Cell::new(Scheme::Aurora) };
}

pub fn set_scheme(scheme: Scheme) {
    SCHEME.with(|cell| cell.set(scheme));
}

pub fn scheme() -> Scheme {
    SCHEME.with(|cell| cell.get())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Mode {
    Dark,
    Light,
    System,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Dark, Mode::Light, Mode::System];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Dark => "dark",
            Mode::Light => "light",
            Mode::System => "system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Dark => "Dark",
            Mode::Light => "Light",
            Mode::System => "System",
        }
    }

    pub fn from_name(name: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|mode| mode.name() == name)
    }

    pub fn scheme(self, system_light: bool) -> Scheme {
        match self {
            Mode::Dark => Scheme::Aurora,
            Mode::Light => Scheme::Plain,
            Mode::System => {
                if system_light {
                    Scheme::Plain
                } else {
                    Scheme::Aurora
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Accent {
    Green,
    Teal,
    Blue,
    Violet,
    Magenta,
}

impl Accent {
    pub const ALL: [Accent; 5] = [
        Accent::Green,
        Accent::Teal,
        Accent::Blue,
        Accent::Violet,
        Accent::Magenta,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Accent::Green => "green",
            Accent::Teal => "teal",
            Accent::Blue => "blue",
            Accent::Violet => "violet",
            Accent::Magenta => "magenta",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Accent::Green => "Green",
            Accent::Teal => "Teal",
            Accent::Blue => "Blue",
            Accent::Violet => "Violet",
            Accent::Magenta => "Magenta",
        }
    }

    pub fn from_name(name: &str) -> Accent {
        Accent::ALL
            .into_iter()
            .find(|accent| accent.name() == name)
            .unwrap_or(Accent::Green)
    }

    fn shades(self) -> (u32, u32) {
        match (scheme(), self) {
            (Scheme::Aurora, Accent::Green) => (0x2ecc71, 0x1f8a4c),
            (Scheme::Aurora, Accent::Teal) => (0x2cc5c0, 0x1c8582),
            (Scheme::Aurora, Accent::Blue) => (0x5aa9ff, 0x2f7fd6),
            (Scheme::Aurora, Accent::Violet) => (0xa78bfa, 0x7c5fe0),
            (Scheme::Aurora, Accent::Magenta) => (0xe879f9, 0xc04ad4),
            (Scheme::Plain, Accent::Green) => (0x167a3c, 0x126532),
            (Scheme::Plain, Accent::Teal) => (0x0e7a75, 0x0b6763),
            (Scheme::Plain, Accent::Blue) => (0x1d6ccb, 0x1859ad),
            (Scheme::Plain, Accent::Violet) => (0x6d4fd8, 0x5a3fbd),
            (Scheme::Plain, Accent::Magenta) => (0xa82d9a, 0x8c2480),
        }
    }

    pub fn color(self) -> Color {
        hex(self.shades().0, 1.0)
    }
}

thread_local! {
    static ACCENT: Cell<Accent> = const { Cell::new(Accent::Green) };
}

pub fn set_accent(accent: Accent) {
    ACCENT.with(|cell| cell.set(accent));
}

pub fn current_accent() -> Accent {
    ACCENT.with(|cell| cell.get())
}

thread_local! {
    static MOTION: Cell<f32> = const { Cell::new(1.0) };
}

pub const SPEED_MIN: f32 = 0.5;
pub const SPEED_MAX: f32 = 2.0;
pub const SPEED_STEP: f32 = 0.25;

pub fn set_motion(speed: f32) {
    MOTION.with(|cell| cell.set(speed));
}

pub fn motion_ms(milliseconds: u64) -> Option<u64> {
    let speed = MOTION.with(|cell| cell.get());
    (speed > 0.0).then(|| ((milliseconds as f32 / speed).round() as u64).max(1))
}

pub fn speed_label(speed: f32) -> String {
    format!("{speed}\u{d7}")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum TextSize {
    Small,
    #[default]
    Normal,
    Large,
}

impl TextSize {
    pub const ALL: [TextSize; 3] = [TextSize::Small, TextSize::Normal, TextSize::Large];

    pub fn name(self) -> &'static str {
        match self {
            TextSize::Small => "small",
            TextSize::Normal => "normal",
            TextSize::Large => "large",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TextSize::Small => "Small",
            TextSize::Normal => "Normal",
            TextSize::Large => "Large",
        }
    }

    pub fn scale(self) -> f32 {
        match self {
            TextSize::Small => 0.9,
            TextSize::Normal => 1.0,
            TextSize::Large => 1.15,
        }
    }

    pub fn from_name(name: &str) -> TextSize {
        TextSize::ALL
            .into_iter()
            .find(|size| size.name() == name)
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Appearance {
    pub mode: Mode,
    pub accent: Accent,
    pub text_scale: f32,
    pub motion: f32,
}

pub fn plain() -> bool {
    scheme() == Scheme::Plain
}

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba8(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn hex(value: u32, alpha: f32) -> Color {
    rgba((value >> 16) as u8, (value >> 8) as u8, value as u8, alpha)
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: f32, y: f32| x + (y - x) * t;
    Color::from_rgba(
        channel(a.red(), b.red()),
        channel(a.green(), b.green()),
        channel(a.blue(), b.blue()),
        channel(a.alpha(), b.alpha()),
    )
    .unwrap_or(a)
}

pub fn with_alpha(color: Color, alpha: f32) -> Color {
    let mut color = color;
    color.set_alpha((color.alpha() * alpha).clamp(0.0, 1.0));
    color
}

pub fn ink(alpha: f32) -> Color {
    match scheme() {
        Scheme::Aurora => hex(0xe0e0e0, alpha),
        Scheme::Plain => hex(0x1c1c1c, alpha),
    }
}

pub fn ink_secondary() -> Color {
    match scheme() {
        Scheme::Aurora => hex(0x9a9a9a, 1.0),
        Scheme::Plain => hex(0x5c5c5c, 1.0),
    }
}

pub fn ink_disabled() -> Color {
    match scheme() {
        Scheme::Aurora => hex(0x6a6a6a, 1.0),
        Scheme::Plain => hex(0xa0a0a0, 1.0),
    }
}

pub fn paper() -> Color {
    match scheme() {
        Scheme::Aurora => hex(0x000000, 1.0),
        Scheme::Plain => hex(0xffffff, 1.0),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Window,
    Tree,
    Log,
    Field,
    ButtonTop,
    ButtonBottom,
    Border,
    Card,
    Menu,
    RowHover,
}

pub fn surface(level: Level) -> Color {
    let aurora = scheme() == Scheme::Aurora;
    let value = match level {
        Level::Window => {
            if aurora {
                0x222222
            } else {
                0xf2f2f2
            }
        }
        Level::Tree => {
            if aurora {
                0x1a1a1a
            } else {
                0xffffff
            }
        }
        Level::Log => {
            if aurora {
                0x141414
            } else {
                0xfafafa
            }
        }
        Level::Field => {
            if aurora {
                0x2c2c2c
            } else {
                0xffffff
            }
        }
        Level::ButtonTop => {
            if aurora {
                0x363636
            } else {
                0xfdfdfd
            }
        }
        Level::ButtonBottom => {
            if aurora {
                0x2b2b2b
            } else {
                0xeaeaea
            }
        }
        Level::Border => {
            if aurora {
                0x1e1e1e
            } else {
                0xc4c4c4
            }
        }
        Level::Card => {
            if aurora {
                0x272727
            } else {
                0xfbfbfb
            }
        }
        Level::Menu => {
            if aurora {
                0x262626
            } else {
                0xffffff
            }
        }
        Level::RowHover => {
            if aurora {
                0x2a2a2a
            } else {
                0xececec
            }
        }
    };
    hex(value, 1.0)
}

pub fn scrim() -> f32 {
    match scheme() {
        Scheme::Aurora => 0.55,
        Scheme::Plain => 0.28,
    }
}

pub fn accent() -> Color {
    current_accent().color()
}

pub fn accent_deep() -> Color {
    hex(current_accent().shades().1, 1.0)
}

pub fn accent_alpha(alpha: f32) -> Color {
    with_alpha(accent(), alpha)
}

pub fn warning() -> Color {
    match scheme() {
        Scheme::Aurora => hex(0xf0b43c, 1.0),
        Scheme::Plain => hex(0x9a6200, 1.0),
    }
}

pub fn error() -> Color {
    match scheme() {
        Scheme::Aurora => hex(0xff6b6b, 1.0),
        Scheme::Plain => hex(0xc42b2b, 1.0),
    }
}

pub const MARGIN: f32 = 12.0;
pub const SPACING: f32 = 6.0;
pub const RADIUS: f32 = 6.0;
pub const BUTTON_HEIGHT: f32 = 28.0;
pub const FIELD_HEIGHT: f32 = 28.0;
pub const ROW_HEIGHT: f32 = 22.0;
pub const TAB_HEIGHT: f32 = 48.0;
pub const CHECK_SIZE: f32 = 14.0;
pub const TEXT_SIZE: f32 = 13.0;
pub const SMALL_TEXT_SIZE: f32 = 12.0;
pub const TITLE_TEXT_SIZE: f32 = 15.0;
pub const LOG_TEXT_SIZE: f32 = 12.5;
pub const LOG_ROW_HEIGHT: f32 = 18.0;
pub const RIGHT_PANEL_WIDTH: f32 = 200.0;
pub const STATUS_HEIGHT: f32 = 30.0;
pub const SPLITTER_HEIGHT: f32 = 8.0;
pub const SCROLLBAR_WIDTH: f32 = 8.0;
pub const CARD_HEADER: f32 = 48.0;
pub const CARD_PADDING: f32 = 16.0;
pub const CARD_WINDOW_MARGIN: f32 = 24.0;
pub const CARD_BUTTON_WIDTH: f32 = 84.0;

pub const HOVER_IN: u64 = 120;
pub const HOVER_OUT: u64 = 200;
pub const CARD_IN: u64 = 180;
pub const CARD_OUT: u64 = 130;
pub const CHECK_IN: u64 = 120;
pub const SCROLL_EASE: u64 = 160;
pub const GLIDE: u64 = 200;
pub const VIEW_FADE: u64 = 240;
pub const MENU_IN: u64 = 150;
pub const MENU_OUT: u64 = 110;
