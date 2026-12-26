use super::backdrop::{Colors, Style};
use super::rainbow;
use std::cell::Cell;
use tiny_skia::Color;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    Aurora,
    Black,
    Plain,
}

thread_local! {
    static SCHEME: Cell<Scheme> = const { Cell::new(Scheme::Aurora) };
}

thread_local! {
    static GLASS: Cell<bool> = const { Cell::new(false) };
}

pub fn set_glass(glass: bool) {
    GLASS.with(|cell| cell.set(glass));
}

pub fn glass() -> bool {
    GLASS.with(|cell| cell.get())
}

fn glass_surface(level: Level) -> Option<Color> {
    let dark = (0x00, 0x00, 0x00);
    let light = (0xff, 0xff, 0xff);
    let (tone, alpha) = match (scheme(), level) {
        (_, Level::Card | Level::Menu) => return None,
        (Scheme::Aurora, Level::Window) => (dark, 0.34),
        (Scheme::Black, Level::Window) => (dark, 0.5),
        (Scheme::Aurora | Scheme::Black, Level::Tree) => (dark, 0.42),
        (Scheme::Aurora | Scheme::Black, Level::Log) => (dark, 0.5),
        (Scheme::Aurora | Scheme::Black, Level::Field) => (light, 0.07),
        (Scheme::Aurora | Scheme::Black, Level::ButtonTop) => (light, 0.13),
        (Scheme::Aurora | Scheme::Black, Level::ButtonBottom) => (light, 0.08),
        (Scheme::Aurora | Scheme::Black, Level::Border) => (light, 0.1),
        (Scheme::Aurora | Scheme::Black, Level::RowHover) => (light, 0.08),
        (Scheme::Plain, Level::Window) => (light, 0.3),
        (Scheme::Plain, Level::Tree) => (light, 0.5),
        (Scheme::Plain, Level::Log) => (light, 0.58),
        (Scheme::Plain, Level::Field) => (light, 0.7),
        (Scheme::Plain, Level::ButtonTop) => (light, 0.72),
        (Scheme::Plain, Level::ButtonBottom) => (light, 0.5),
        (Scheme::Plain, Level::Border) => (dark, 0.14),
        (Scheme::Plain, Level::RowHover) => (dark, 0.06),
    };
    Some(rgba(tone.0, tone.1, tone.2, alpha))
}

pub fn faded(color: Color, amount: f32) -> Color {
    if glass() {
        with_alpha(color, 1.0 - amount)
    } else {
        mix(color, solid_window(), amount)
    }
}

pub fn solid_window() -> Color {
    let glass = glass();
    set_glass(false);
    let color = surface(Level::Window);
    set_glass(glass);
    color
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
    Black,
    Light,
    System,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Dark, Mode::Black, Mode::Light, Mode::System];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Dark => "dark",
            Mode::Black => "black",
            Mode::Light => "light",
            Mode::System => "system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Dark => "Dark",
            Mode::Black => "Black",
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
            Mode::Black => Scheme::Black,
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
    Red,
    Orange,
    Rainbow,
}

impl Accent {
    pub const ALL: [Accent; 8] = [
        Accent::Green,
        Accent::Teal,
        Accent::Blue,
        Accent::Violet,
        Accent::Magenta,
        Accent::Red,
        Accent::Orange,
        Accent::Rainbow,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Accent::Green => "green",
            Accent::Teal => "teal",
            Accent::Blue => "blue",
            Accent::Violet => "violet",
            Accent::Magenta => "magenta",
            Accent::Red => "red",
            Accent::Orange => "orange",
            Accent::Rainbow => "rainbow",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Accent::Green => "Green",
            Accent::Teal => "Teal",
            Accent::Blue => "Blue",
            Accent::Violet => "Violet",
            Accent::Magenta => "Magenta",
            Accent::Red => "Red",
            Accent::Orange => "Orange",
            Accent::Rainbow => "Rainbow",
        }
    }

    pub fn from_name(name: &str) -> Accent {
        Accent::ALL
            .into_iter()
            .find(|accent| accent.name() == name)
            .unwrap_or(Accent::Green)
    }

    fn shades(self) -> (u32, u32) {
        let scheme = match scheme() {
            Scheme::Black => Scheme::Aurora,
            scheme => scheme,
        };
        match (scheme, self) {
            (Scheme::Aurora | Scheme::Black, Accent::Green) => (0x2ecc71, 0x1f8a4c),
            (Scheme::Aurora | Scheme::Black, Accent::Teal) => (0x2cc5c0, 0x1c8582),
            (Scheme::Aurora | Scheme::Black, Accent::Blue) => (0x5aa9ff, 0x2f7fd6),
            (Scheme::Aurora | Scheme::Black, Accent::Violet) => (0xa78bfa, 0x7c5fe0),
            (Scheme::Aurora | Scheme::Black, Accent::Magenta) => (0xe879f9, 0xc04ad4),
            (Scheme::Aurora | Scheme::Black, Accent::Red) => (0xf87171, 0xd04848),
            (Scheme::Aurora | Scheme::Black, Accent::Orange) => (0xfb923c, 0xd86f1c),
            (Scheme::Aurora | Scheme::Black, Accent::Rainbow) => (rainbow::KEY, 0xab00ab),
            (Scheme::Plain, Accent::Green) => (0x167a3c, 0x126532),
            (Scheme::Plain, Accent::Teal) => (0x0e7a75, 0x0b6763),
            (Scheme::Plain, Accent::Blue) => (0x1d6ccb, 0x1859ad),
            (Scheme::Plain, Accent::Violet) => (0x6d4fd8, 0x5a3fbd),
            (Scheme::Plain, Accent::Magenta) => (0xa82d9a, 0x8c2480),
            (Scheme::Plain, Accent::Red) => (0xb42323, 0x961c1c),
            (Scheme::Plain, Accent::Orange) => (0xb4520a, 0x964408),
            (Scheme::Plain, Accent::Rainbow) => (rainbow::KEY, 0xd100d1),
        }
    }

    pub fn color(self) -> Color {
        hex(self.shades().0, 1.0)
    }

    pub fn light(self) -> [f32; 3] {
        let color = self.color();
        match self {
            Accent::Rainbow => rainbow::hue(0.0),
            _ => [color.red(), color.green(), color.blue()],
        }
        .map(|c| c * 255.0)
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

pub fn motion() -> f32 {
    MOTION.with(|cell| cell.get())
}

pub fn motion_ms(milliseconds: u64) -> Option<u64> {
    let speed = motion();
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
    pub backdrop: Style,
    pub backdrop_colors: Colors,
    pub backdrop_speed: f32,
    pub backdrop_brightness: f32,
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
        Scheme::Aurora | Scheme::Black => hex(0xe0e0e0, alpha),
        Scheme::Plain => hex(0x1c1c1c, alpha),
    }
}

pub fn ink_secondary() -> Color {
    match scheme() {
        Scheme::Aurora | Scheme::Black => hex(0x9a9a9a, 1.0),
        Scheme::Plain => hex(0x5c5c5c, 1.0),
    }
}

pub fn ink_disabled() -> Color {
    match scheme() {
        Scheme::Aurora | Scheme::Black => hex(0x6a6a6a, 1.0),
        Scheme::Plain => hex(0xa0a0a0, 1.0),
    }
}

pub fn paper() -> Color {
    match scheme() {
        Scheme::Aurora | Scheme::Black => hex(0x000000, 1.0),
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
    if glass() {
        if let Some(color) = glass_surface(level) {
            return color;
        }
    }
    if scheme() == Scheme::Black {
        return hex(black_surface(level), 1.0);
    }
    let aurora = scheme() == Scheme::Aurora;
    let value = match level {
        Level::Window => {
            if aurora {
                0x1e1e1e
            } else {
                0xf2f2f2
            }
        }
        Level::Tree => {
            if aurora {
                0x161616
            } else {
                0xffffff
            }
        }
        Level::Log => {
            if aurora {
                0x121212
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

fn black_surface(level: Level) -> u32 {
    match level {
        Level::Window => 0x0c0c0c,
        Level::Tree => 0x050505,
        Level::Log => 0x000000,
        Level::Field => 0x161616,
        Level::ButtonTop => 0x202020,
        Level::ButtonBottom => 0x171717,
        Level::Border => 0x1c1c1c,
        Level::Card => 0x111111,
        Level::Menu => 0x141414,
        Level::RowHover => 0x1a1a1a,
    }
}

pub fn scrim() -> f32 {
    match scheme() {
        Scheme::Aurora | Scheme::Black => 0.55,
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
        Scheme::Aurora | Scheme::Black => hex(0xf0b43c, 1.0),
        Scheme::Plain => hex(0x9a6200, 1.0),
    }
}

pub fn code_string() -> Color {
    match scheme() {
        Scheme::Aurora | Scheme::Black => hex(0x9fd28a, 1.0),
        Scheme::Plain => hex(0x2f7a33, 1.0),
    }
}

pub fn code_number() -> Color {
    match scheme() {
        Scheme::Aurora | Scheme::Black => hex(0x86b8ff, 1.0),
        Scheme::Plain => hex(0x1d5fb0, 1.0),
    }
}

pub fn primary() -> Color {
    match scheme() {
        Scheme::Aurora | Scheme::Black => hex(0xf2f2f2, 1.0),
        Scheme::Plain => ink(1.0),
    }
}

pub fn danger() -> Color {
    hex(0xc0302f, 1.0)
}

pub fn pure_white() -> Color {
    hex(0xffffff, 1.0)
}

pub fn error() -> Color {
    match scheme() {
        Scheme::Aurora | Scheme::Black => hex(0xff6b6b, 1.0),
        Scheme::Plain => hex(0xc42b2b, 1.0),
    }
}

pub const MARGIN: f32 = 12.0;
pub const SPACING: f32 = 6.0;
pub const RADIUS: f32 = 6.0;
pub const BUTTON_HEIGHT: f32 = 28.0;
pub const FIELD_HEIGHT: f32 = 28.0;
pub const ROW_HEIGHT: f32 = 22.0;
pub const TAB_HEIGHT: f32 = 56.0;
pub const CHECK_SIZE: f32 = 14.0;
pub const TEXT_SIZE: f32 = 13.0;
pub const SMALL_TEXT_SIZE: f32 = 12.0;
pub const TITLE_TEXT_SIZE: f32 = 15.0;
pub const LOG_TEXT_SIZE: f32 = 12.5;
pub const LOG_ROW_HEIGHT: f32 = 18.0;
pub const EDITOR_TEXT_SIZE: f32 = 12.5;
pub const EDITOR_ROW_HEIGHT: f32 = 18.0;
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
