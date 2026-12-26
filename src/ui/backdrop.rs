use super::rainbow;
use std::time::{Duration, Instant};

const BLOBS: usize = 4;
const BUBBLES: usize = 8;
const CELL: u32 = 20;
const WAVE_ROWS: usize = 5;
const PALETTE_CHANGE: Duration = Duration::from_millis(1500);
const CYCLE_DEGREES_PER_SECOND: f32 = 6.0;
const DAY_STARTS: f32 = 8.0;
const DAY_ENDS: f32 = 20.0;
const PATHS: [(f32, f32, f32); BLOBS] = [
    (0.21, 0.17, 0.0),
    (0.16, 0.23, 1.9),
    (0.25, 0.14, 3.7),
    (0.13, 0.19, 5.1),
];
const BUBBLE_PATHS: [(f32, f32, f32, f32, f32); BUBBLES] = [
    (0.12, 0.020, 0.00, 0.31, 1.00),
    (0.30, 0.014, 0.55, 0.23, 0.70),
    (0.47, 0.024, 0.25, 0.27, 1.20),
    (0.63, 0.017, 0.80, 0.19, 0.85),
    (0.81, 0.022, 0.40, 0.35, 1.05),
    (0.93, 0.012, 0.10, 0.21, 0.60),
    (0.22, 0.026, 0.68, 0.29, 0.55),
    (0.72, 0.016, 0.92, 0.25, 0.75),
];
const BLOB_HUES: [f32; BLOBS] = [-38.0, -12.0, 18.0, 44.0];
const DITHER: [[u32; 4]; 4] = [
    [8, 136, 40, 168],
    [200, 72, 232, 104],
    [56, 184, 24, 152],
    [248, 120, 216, 88],
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Style {
    #[default]
    None,
    Gradient,
    Bubbles,
    Aurora,
    Silk,
    Mist,
    Tide,
    Rays,
    Daylight,
}

impl Style {
    pub const ALL: [Style; 9] = [
        Style::None,
        Style::Gradient,
        Style::Bubbles,
        Style::Aurora,
        Style::Silk,
        Style::Mist,
        Style::Tide,
        Style::Rays,
        Style::Daylight,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Style::None => "none",
            Style::Gradient => "gradient",
            Style::Bubbles => "bubbles",
            Style::Aurora => "aurora",
            Style::Silk => "silk",
            Style::Mist => "mist",
            Style::Tide => "tide",
            Style::Rays => "rays",
            Style::Daylight => "daylight",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Style::None => "None",
            Style::Gradient => "Gradient",
            Style::Bubbles => "Bubbles",
            Style::Aurora => "Aurora",
            Style::Silk => "Silk",
            Style::Mist => "Mist",
            Style::Tide => "Tide",
            Style::Rays => "Rays",
            Style::Daylight => "Daylight",
        }
    }

    pub fn from_name(name: &str) -> Style {
        Style::ALL
            .into_iter()
            .find(|style| style.name() == name)
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Colors {
    #[default]
    Accent,
    Cycle,
    Rainbow,
}

impl Colors {
    pub const ALL: [Colors; 2] = [Colors::Accent, Colors::Cycle];

    pub fn name(self) -> &'static str {
        match self {
            Colors::Accent => "accent",
            Colors::Cycle => "cycle",
            Colors::Rainbow => "rainbow",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Colors::Accent => "Accent",
            Colors::Cycle => "Cycle",
            Colors::Rainbow => "Rainbow",
        }
    }

    pub fn from_name(name: &str) -> Colors {
        Colors::ALL
            .into_iter()
            .find(|colors| colors.name() == name)
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone {
    #[default]
    Dark,
    Black,
    Light,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub style: Style,
    pub colors: Colors,
    pub speed: f32,
    pub brightness: f32,
    pub tone: Tone,
    pub accent: [f32; 3],
}

impl Default for Theme {
    fn default() -> Theme {
        Theme {
            style: Style::None,
            colors: Colors::Accent,
            speed: 1.0,
            brightness: 1.0,
            tone: Tone::Dark,
            accent: [46.0, 204.0, 113.0],
        }
    }
}

fn hash(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B) ^ 0x27D4_EB2F;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn noise(x: f32, y: f32) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - left), ease(y - top));
    let at = |dx: i32, dy: i32| hash((left as i32 + dx) as u32, (top as i32 + dy) as u32);
    let upper = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let lower = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    upper + (lower - upper) * ty
}

fn smooth_step(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

fn saturate(color: [f32; 3], amount: f32) -> [f32; 3] {
    let gray = 0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2];
    color.map(|c| (gray + (c - gray) * amount).clamp(0.0, 255.0))
}

fn rotate_hue(color: [f32; 3], degrees: f32) -> [f32; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let third: f32 = 1.0 / 3.0;
    let root = third.sqrt();
    let a = cos + (1.0 - cos) * third;
    let b = third * (1.0 - cos) - root * sin;
    let c = third * (1.0 - cos) + root * sin;
    let [r, g, bl] = color;
    [
        (r * a + g * b + bl * c).clamp(0.0, 255.0),
        (r * c + g * a + bl * b).clamp(0.0, 255.0),
        (r * b + g * c + bl * a).clamp(0.0, 255.0),
    ]
}

#[derive(Clone, Copy)]
struct Palette {
    base: [f32; 3],
    blobs: [[f32; 3]; BLOBS],
}

impl Palette {
    fn rainbow() -> Palette {
        let blobs = [0.0, 0.25, 0.5, 0.75].map(|turn| rainbow::now(turn).map(|c| c * 150.0));
        Palette {
            base: blobs[0].map(|c| c * 0.16 + 6.0),
            blobs,
        }
    }

    fn from_accent(accent: [f32; 3], shift: f32) -> Palette {
        let accent = rotate_hue(saturate(accent, 1.1), shift);
        let peak = accent.iter().copied().fold(1.0f32, f32::max);
        let lifted = accent.map(|c| c * (200.0 / peak).min(1.6));
        Palette {
            base: lifted.map(|c| c * 0.10 + 6.0),
            blobs: BLOB_HUES.map(|hue| saturate(rotate_hue(lifted, hue), 1.15).map(|c| c * 0.62)),
        }
    }

    fn mix(&self, other: &Palette, t: f32) -> Palette {
        Palette {
            base: lerp(self.base, other.base, t),
            blobs: [0, 1, 2, 3].map(|i| lerp(self.blobs[i], other.blobs[i], t)),
        }
    }
}

struct Scene {
    palette: Palette,
    time: f32,
    aspect: f32,
    centers: [(f32, f32); BLOBS],
    inverse: f32,
    bubbles: [(f32, f32, f32); BUBBLES],
    day: bool,
    day_top: [f32; 3],
    day_horizon: [f32; 3],
    day_glow: [f32; 3],
    day_center: (f32, f32),
    day_inv_radius_sq: f32,
    rays_lamp: (f32, f32),
}

pub struct Backdrop {
    theme: Theme,
    from: Palette,
    to: Palette,
    changed_at: Instant,
    clock: f32,
    last_tick: Instant,
    width: usize,
    height: usize,
    grid_w: usize,
    grid_h: usize,
    columns: Vec<(u32, u32)>,
    rows: Vec<(u32, u32)>,
    widened: Vec<[u16; 4]>,
    grid: Vec<[u32; 3]>,
    vignette: Vec<f32>,
}

impl Default for Backdrop {
    fn default() -> Backdrop {
        Backdrop::new()
    }
}

impl Backdrop {
    pub fn new() -> Backdrop {
        let now = Instant::now();
        let theme = Theme::default();
        let palette = Palette::from_accent(theme.accent, 0.0);
        Backdrop {
            theme,
            from: palette,
            to: palette,
            changed_at: now - PALETTE_CHANGE,
            clock: 0.0,
            last_tick: now,
            width: 0,
            height: 0,
            grid_w: 0,
            grid_h: 0,
            columns: Vec::new(),
            rows: Vec::new(),
            widened: Vec::new(),
            grid: Vec::new(),
            vignette: Vec::new(),
        }
    }

    pub fn active(&self) -> bool {
        self.theme.style != Style::None
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if theme == self.theme {
            return;
        }
        let now = Instant::now();
        self.advance(now);
        if theme.accent != self.theme.accent
            || theme.tone != self.theme.tone
            || (theme.colors == Colors::Rainbow) != (self.theme.colors == Colors::Rainbow)
        {
            self.to = Palette::from_accent(theme.accent, 0.0);
            if self.active() {
                self.from = self.palette_at(now);
                self.changed_at = now;
            } else {
                self.from = self.to;
                self.changed_at = now - PALETTE_CHANGE;
            }
        }
        if theme.style == Style::None {
            self.release();
        }
        self.theme = theme;
    }

    fn release(&mut self) {
        self.width = 0;
        self.height = 0;
        self.columns = Vec::new();
        self.rows = Vec::new();
        self.widened = Vec::new();
        self.grid = Vec::new();
        self.vignette = Vec::new();
    }

    fn advance(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.last_tick).as_secs_f32();
        self.clock += elapsed.min(0.25) * self.theme.speed.max(0.0);
        self.last_tick = now;
    }

    fn palette_at(&self, now: Instant) -> Palette {
        let t = smooth_step(
            now.saturating_duration_since(self.changed_at).as_secs_f32()
                / PALETTE_CHANGE.as_secs_f32(),
        );
        let palette = self.from.mix(&self.to, t);
        match self.theme.colors {
            Colors::Accent => palette,
            Colors::Rainbow => self.from.mix(&Palette::rainbow(), t),
            Colors::Cycle => {
                let shift = self.clock * CYCLE_DEGREES_PER_SECOND;
                Palette {
                    base: rotate_hue(palette.base, shift),
                    blobs: palette.blobs.map(|blob| rotate_hue(blob, shift)),
                }
            }
        }
    }

    fn resize(&mut self, width: usize, height: usize) {
        if width == self.width && height == self.height {
            return;
        }
        self.width = width;
        self.height = height;
        self.grid_w = (width as u32 / CELL).max(4) as usize + 1;
        self.grid_h = (height as u32 / CELL).max(4) as usize + 1;
        let mapping = |count: usize, cells: usize| -> Vec<(u32, u32)> {
            (0..count)
                .map(|i| {
                    let position = ((i as f32 + 0.5) / count as f32 * (cells - 1) as f32)
                        .clamp(0.0, (cells - 1) as f32);
                    let first = (position as u32).min(cells as u32 - 2);
                    (first, ((position - first as f32) * 256.0) as u32)
                })
                .collect()
        };
        self.columns = mapping(width, self.grid_w);
        self.rows = mapping(height, self.grid_h);
        self.widened = vec![[0; 4]; self.grid_h * width];
        self.vignette = (0..self.grid_h)
            .flat_map(|gy| {
                let v = gy as f32 / (self.grid_h - 1) as f32;
                let grid_w = self.grid_w;
                (0..grid_w).map(move |gx| {
                    let u = gx as f32 / (grid_w - 1) as f32;
                    let edge = ((u - 0.45) * (u - 0.45) + (v - 0.4) * (v - 0.4)).sqrt();
                    (1.0 - 0.40 * v * v) * (1.0 - 0.25 * (edge * 1.3).min(1.0))
                })
            })
            .collect();
    }

    fn scene(&self, palette: Palette, aspect: f32) -> Scene {
        let time = self.clock;
        let centers = PATHS.map(|(sx, sy, phase)| {
            (
                aspect * (0.5 + 0.42 * (time * sx + phase).sin()),
                0.5 + 0.40 * (time * sy + phase * 1.7).cos(),
            )
        });
        let radius = 0.55f32.max(aspect * 0.32);
        let bubbles = BUBBLE_PATHS.map(|(home, rise, offset, sway, size)| {
            let r = 0.15 * size;
            let travel = 1.0 + 4.0 * r;
            let progress = (offset + time * rise).fract();
            let cy = 1.0 + 2.0 * r - progress * travel;
            let cx = aspect * home + 0.06 * (time * sway + offset * 6.0).sin();
            (cx, cy, r)
        });
        let hour = local_hour();
        let day = (DAY_STARTS..DAY_ENDS).contains(&hour);
        let through = if day {
            (hour - DAY_STARTS) / (DAY_ENDS - DAY_STARTS)
        } else {
            (hour - DAY_ENDS).rem_euclid(24.0) / (24.0 - DAY_ENDS + DAY_STARTS)
        };
        let high = (through * std::f32::consts::PI).sin();
        let (day_top, day_horizon, day_glow) = if day {
            let low = lerp([255.0, 214.0, 178.0], [255.0, 186.0, 158.0], through);
            (
                lerp([150.0, 170.0, 226.0], [92.0, 158.0, 240.0], high),
                lerp(low, [206.0, 230.0, 255.0], high),
                lerp([255.0, 226.0, 180.0], [255.0, 250.0, 232.0], high),
            )
        } else {
            let low = lerp([104.0, 58.0, 82.0], [84.0, 66.0, 98.0], through);
            (
                lerp([36.0, 38.0, 82.0], [9.0, 13.0, 32.0], high),
                lerp(low, [24.0, 36.0, 74.0], high),
                [150.0, 172.0, 226.0],
            )
        };
        let day_radius = if day { 0.34 } else { 0.20 };
        Scene {
            palette,
            time,
            aspect,
            centers,
            inverse: 1.0 / (radius * radius),
            bubbles,
            day,
            day_top,
            day_horizon,
            day_glow,
            day_center: (aspect * (0.14 + 0.72 * through), 0.74 - 0.56 * high),
            day_inv_radius_sq: 1.0 / (day_radius * day_radius),
            rays_lamp: (aspect * (0.34 + 0.05 * (time * 0.023).sin()), -0.45),
        }
    }

    fn gradient(scene: &Scene, px: f32, py: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let mut color = palette.base.map(|c| c * 0.3);
        let mut total = 0.3;
        for (blob, &(cx, cy)) in scene.centers.iter().enumerate() {
            let d = (px - cx) * (px - cx) + (py - cy) * (py - cy);
            let weight = (-d * scene.inverse * 1.4).exp() * 1.3;
            for c in 0..3 {
                color[c] += palette.blobs[blob][c] * weight;
            }
            total += weight;
        }
        color.map(|c| c / total)
    }

    fn bubbles(scene: &Scene, px: f32, py: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let (top, bottom) = (palette.blobs[0], palette.blobs[3]);
        let mut color =
            [0, 1, 2].map(|c| palette.base[c] * 0.6 + (top[c] + (bottom[c] - top[c]) * py) * 0.22);
        for (i, &(cx, cy, radius)) in scene.bubbles.iter().enumerate() {
            let d = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt() / radius;
            if d >= 1.0 {
                continue;
            }
            let edge = ((1.0 - d) / 0.35).min(1.0);
            let alpha = edge * edge * (3.0 - 2.0 * edge) * 0.85;
            let tint = palette.blobs[i % BLOBS];
            for c in 0..3 {
                color[c] += (tint[c] - color[c]) * alpha;
            }
        }
        color
    }

    fn aurora(scene: &Scene, u: f32, v: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let time = scene.time;
        let mut color = palette.base.map(|c| c * 0.8);
        for (band, blob) in palette.blobs.iter().enumerate() {
            let b = band as f32;
            let centre = 0.22
                + 0.17 * b
                + 0.06 * (u * (3.0 + b) + time * (0.21 + 0.05 * b) + b * 1.9).sin()
                + 0.03 * (u * 7.0 - time * 0.13 + b).sin();
            let d = (v - centre) / 0.075;
            let glow =
                (-d * d).exp() * (0.55 + 0.45 * (u * 5.0 + time * 0.17 + b * 2.3).sin().abs());
            for c in 0..3 {
                color[c] += blob[c] * glow * 1.1;
            }
        }
        color
    }

    fn silk(scene: &Scene, x: f32, y: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let time = scene.time;
        let across = x * 0.55
            + y
            + 0.20 * (x * 2.1 + time * 0.10).sin()
            + 0.11 * (y * 3.3 - x * 1.4 - time * 0.07 + 1.3).sin();
        let phase = across * 8.6 + 0.9 * (x * 1.3 - y * 0.9 + time * 0.06).sin();
        let fold = (0.5 + 0.37 * phase.sin() + 0.13 * (phase * 2.3 + 1.1).sin()).clamp(0.0, 1.0);
        let along = 0.5 + 0.5 * (x * 1.1 - y * 1.6 + time * 0.05).sin();
        let side = fold * fold * (3.0 - 2.0 * fold);
        let shade = 0.44 + 0.40 * side;
        let sheen = side.powi(3) * 0.10;
        [0, 1, 2].map(|c| {
            let first = palette.blobs[0][c] + (palette.blobs[1][c] - palette.blobs[0][c]) * along;
            let second = palette.blobs[2][c] + (palette.blobs[3][c] - palette.blobs[2][c]) * along;
            let cloth = (first + (second - first) * side) * shade;
            cloth + (255.0 - cloth) * sheen
        })
    }

    fn mist(scene: &Scene, x: f32, y: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let time = scene.time;
        let far = noise(x * 0.8 + time * 0.021, y * 1.5 + 7.0 + time * 0.004);
        let near = noise(
            x * 1.3 - time * 0.034 + far * 0.7,
            y * 2.3 + 40.0 - time * 0.007,
        );
        let wisps = noise(x * 2.6 + time * 0.05 + near * 0.6, y * 4.4 + 90.0);
        let density = smooth_step((far * 0.55 + near * 0.50 + wisps * 0.16 - 0.30) / 0.62);
        let tint = lerp(
            lerp(palette.blobs[0], palette.blobs[1], smooth_step(x / 1.6)),
            palette.blobs[2],
            0.45 * y,
        );
        let ground = [0, 1, 2].map(|c| palette.base[c] * 0.75 + tint[c] * 0.20);
        let lit = 0.74 + 0.26 * (1.0 - y);
        [0, 1, 2].map(|c| {
            let fog = (tint[c] * 0.80 + 30.0) * lit;
            ground[c] + (fog - ground[c]) * density * 0.80
        })
    }

    fn tide(scene: &Scene, px: f32, py: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let time = scene.time;
        let glow = (-(py - 0.24) * (py - 0.24) * 22.0).exp();
        let sky = lerp(
            palette.blobs[1],
            palette.blobs[0],
            0.5 + 0.5 * (px * 1.3 + time * 0.03).sin(),
        );
        let mut color = [0, 1, 2].map(|c| palette.base[c] * 0.9 + sky[c] * (0.10 + 0.56 * glow));
        let far_water = lerp(palette.blobs[1], palette.blobs[2], 0.6);
        for row in 0..WAVE_ROWS {
            let r = row as f32;
            let near = r / (WAVE_ROWS - 1) as f32;
            let length = 0.55 + 0.60 * near;
            let swell = 0.012 + 0.022 * near;
            let pace = 0.16 + 0.20 * near;
            let along = px / length;
            let line = 0.27
                + 0.15 * r
                + swell * (along * 6.3 + time * pace + r * 1.7).sin()
                + swell * 0.4 * (along * 11.9 - time * pace * 0.7 + r * 4.1).sin()
                + 0.008 * (time * 0.21 + r * 2.3).sin();
            let under = py - line;
            if under <= 0.0 {
                continue;
            }
            let tint = lerp(
                far_water,
                palette.blobs[3],
                near * (0.75 + 0.25 * (along * 1.3 + r).sin()),
            )
            .map(|c| c + 22.0);
            let face = 0.96 - 0.22 * near - 0.58 * smooth_step(under / 0.15);
            let foam = (-under / (0.05 + 0.02 * near)).exp() * (0.30 - 0.08 * near);
            let cover = smooth_step(under / (0.06 + 0.02 * near));
            for c in 0..3 {
                let water = tint[c] * face;
                color[c] += (water + (255.0 - water) * foam - color[c]) * cover;
            }
        }
        color
    }

    fn rays(scene: &Scene, px: f32, py: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let (lamp_x, lamp_y) = scene.rays_lamp;
        let (dx, dy) = (px - lamp_x, py - lamp_y);
        let (angle, distance) = (dx.atan2(dy), (dx * dx + dy * dy).sqrt());
        let wide = noise(angle * 4.2 + scene.time * 0.012 + 20.0, 3.0);
        let narrow = noise(angle * 9.0 - scene.time * 0.019 + 50.0, 11.0);
        let shaft = smooth_step((wide * 0.68 + narrow * 0.32 - 0.30) / 0.50);
        let reach = (-(distance - 0.45).max(0.0) * 1.05).exp() * (-angle * angle * 0.55).exp();
        let glow = (-distance * distance * 2.4).exp();
        let tint = lerp(
            palette.blobs[0],
            palette.blobs[1],
            smooth_step(0.5 + angle * 0.55),
        );
        let haze = lerp(palette.blobs[2], palette.blobs[3], py);
        [0, 1, 2].map(|c| {
            let ground = palette.base[c] * 0.78 + haze[c] * 0.16;
            let light = tint[c] * 0.82 + 38.0;
            ground + light * (shaft * reach * 0.62 + glow * 0.50)
        })
    }

    fn daylight(scene: &Scene, px: f32, py: f32) -> [f32; 3] {
        let palette = &scene.palette;
        let mut color = lerp(scene.day_top, scene.day_horizon, py * py * (1.6 - 0.6 * py));
        let wisp = 0.5
            + 0.5
                * (px * 2.6 + scene.time * 0.05 + 1.4 * (py * 3.7 - scene.time * 0.03).sin()).sin();
        let wisp = wisp * wisp * (0.35 + 0.65 * py);
        let tint = lerp(palette.blobs[0], palette.blobs[3], px / scene.aspect);
        color = if scene.day {
            lerp(color, lerp(tint, [255.0; 3], 0.55), 0.30 * wisp)
        } else {
            lerp(color, tint, 0.22 * wisp)
        };
        let (cx, cy) = scene.day_center;
        let d = ((px - cx) * (px - cx) + (py - cy) * (py - cy)) * scene.day_inv_radius_sq;
        let light = (-d).exp() * if scene.day { 0.78 } else { 0.34 }
            + (-d * 9.0).exp() * if scene.day { 0.2 } else { 0.4 };
        let color = lerp(color, scene.day_glow, light.min(1.0));
        if scene.day {
            color.map(|c| c * 0.42)
        } else {
            color
        }
    }

    fn finish(theme: &Theme, color: [f32; 3], vignette: f32) -> [f32; 3] {
        let brightness = theme.brightness.max(0.0);
        let color = match theme.tone {
            Tone::Light => color.map(|c| {
                let lit = (c * 1.5 * brightness).min(255.0);
                (255.0 - (255.0 - lit) * 0.24) * (0.94 + 0.06 * vignette)
            }),
            Tone::Black => color.map(|c| c * vignette * brightness * 0.5),
            Tone::Dark => color.map(|c| c * vignette * brightness),
        };
        color.map(|c| c.clamp(0.0, 255.0))
    }

    fn color(&self, scene: &Scene, u: f32, v: f32) -> [f32; 3] {
        let (px, py) = (u * scene.aspect, v);
        match self.theme.style {
            Style::Bubbles => Self::bubbles(scene, px, py),
            Style::Aurora => Self::aurora(scene, u, v),
            Style::Silk => Self::silk(scene, px, py),
            Style::Mist => Self::mist(scene, px, py),
            Style::Tide => Self::tide(scene, px, py),
            Style::Rays => Self::rays(scene, px, py),
            Style::Daylight => Self::daylight(scene, px, py),
            Style::Gradient | Style::None => Self::gradient(scene, px, py),
        }
    }

    pub fn preview(theme: Theme, style: Style, width: usize, height: usize) -> Vec<u8> {
        let mut backdrop = Backdrop::new();
        backdrop.theme = Theme { style, ..theme };
        backdrop.from = Palette::from_accent(theme.accent, 0.0);
        backdrop.to = backdrop.from;
        backdrop.clock = 11.0;
        let palette = backdrop.palette_at(Instant::now());
        let scene = backdrop.scene(palette, width as f32 / height.max(1) as f32);
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let (u, v) = (
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                );
                let edge = ((u - 0.45) * (u - 0.45) + (v - 0.4) * (v - 0.4)).sqrt();
                let vignette = (1.0 - 0.40 * v * v) * (1.0 - 0.25 * (edge * 1.3).min(1.0));
                let color = Self::finish(&backdrop.theme, backdrop.color(&scene, u, v), vignette);
                pixels.extend(color.map(|c| c as u8));
                pixels.push(255);
            }
        }
        pixels
    }

    fn prepare(&mut self, now: Instant) {
        self.advance(now);
        let palette = self.palette_at(now);
        let scene = self.scene(palette, self.width as f32 / self.height.max(1) as f32);
        let mut grid = std::mem::take(&mut self.grid);
        grid.resize(self.grid_w * self.grid_h, [0; 3]);
        for gy in 0..self.grid_h {
            let v = gy as f32 / (self.grid_h - 1) as f32;
            let start = gy * self.grid_w;
            for gx in 0..self.grid_w {
                let u = gx as f32 / (self.grid_w - 1) as f32;
                let color = self.color(&scene, u, v);
                grid[start + gx] = Self::finish(&self.theme, color, self.vignette[start + gx])
                    .map(|c| (c * 256.0) as u32);
            }
        }
        for gy in 0..self.grid_h {
            let source = &grid[gy * self.grid_w..(gy + 1) * self.grid_w];
            let target = &mut self.widened[gy * self.width..(gy + 1) * self.width];
            for (out, &(first, weight)) in target.iter_mut().zip(&self.columns) {
                let (a, b) = (source[first as usize], source[first as usize + 1]);
                let mix = |c: usize| ((a[c] * (256 - weight) + b[c] * weight) >> 8) as u16;
                *out = [mix(2), mix(1), mix(0), 0];
            }
        }
        self.grid = grid;
    }

    pub fn compose(&mut self, foreground: &[u8], width: usize, height: usize, out: &mut [u32]) {
        self.resize(width, height);
        self.prepare(Instant::now());
        compose_area(
            &self.widened,
            &self.rows,
            foreground,
            width,
            0..width,
            0..height,
            out,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compose_part(
        &self,
        foreground: &[u8],
        width: usize,
        height: usize,
        left: usize,
        right: usize,
        top: usize,
        bottom: usize,
        out: &mut [u32],
    ) -> bool {
        let fits = width == self.width
            && height == self.height
            && self.rows.len() == height
            && out.len() == width * height
            && foreground.len() == width * height * 4;
        if !fits || left >= right || right > width || top >= bottom || bottom > height {
            return false;
        }
        compose_area(
            &self.widened,
            &self.rows,
            foreground,
            width,
            left & !3..right,
            top..bottom,
            out,
        );
        true
    }
}

fn local_hour() -> f32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut time = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut time) };
        let time: windows_sys::Win32::Foundation::SYSTEMTIME = time;
        time.wHour as f32 + time.wMinute as f32 / 60.0
    }
    #[cfg(not(windows))]
    {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        (seconds % 86_400) as f32 / 3600.0
    }
}

fn compose_area(
    widened: &[[u16; 4]],
    rows: &[(u32, u32)],
    foreground: &[u8],
    width: usize,
    columns: std::ops::Range<usize>,
    lines: std::ops::Range<usize>,
    out: &mut [u32],
) {
    #[cfg(target_arch = "x86_64")]
    let wide = std::arch::is_x86_feature_detected!("avx2");
    for y in lines {
        let (first, weight) = rows[y];
        let first = first as usize;
        let mut upper = &widened[first * width + columns.start..first * width + columns.end];
        let mut lower =
            &widened[(first + 1) * width + columns.start..(first + 1) * width + columns.end];
        let (upper_weight, lower_weight) = match weight {
            0 => {
                lower = upper;
                (0x8000, 0x8000)
            }
            256.. => {
                upper = lower;
                (0x8000, 0x8000)
            }
            _ => (((256 - weight) << 8) as u16, (weight << 8) as u16),
        };
        let dither = DITHER[y & 3].map(|d| d as u16);
        let row_out = &mut out[y * width + columns.start..y * width + columns.end];
        let row_in = &foreground[(y * width + columns.start) * 4..(y * width + columns.end) * 4];
        #[cfg(target_arch = "x86_64")]
        let done = unsafe {
            if wide {
                compose_row_avx2(
                    upper,
                    lower,
                    upper_weight,
                    lower_weight,
                    dither,
                    row_in,
                    row_out,
                )
            } else {
                compose_row_sse2(
                    upper,
                    lower,
                    upper_weight,
                    lower_weight,
                    dither,
                    row_in,
                    row_out,
                )
            }
        };
        #[cfg(not(target_arch = "x86_64"))]
        let done = 0;
        for x in done..columns.len() {
            row_out[x] = compose_pixel(
                upper[x],
                lower[x],
                upper_weight,
                lower_weight,
                dither[x & 3],
                &row_in[x * 4..x * 4 + 4],
            );
        }
    }
}

fn compose_pixel(
    upper: [u16; 4],
    lower: [u16; 4],
    upper_weight: u16,
    lower_weight: u16,
    dither: u16,
    pixel: &[u8],
) -> u32 {
    let high = |value: u16, factor: u16| ((value as u32 * factor as u32) >> 16) as u16;
    let keep = 255 - pixel[3] as u16;
    let channel = |c: usize, p: u8| {
        let field = (high(upper[c], upper_weight) + high(lower[c], lower_weight))
            .saturating_add(dither)
            >> 8;
        (p as u32 + high(field * keep + 128, 257) as u32).min(255)
    };
    channel(2, pixel[0]) << 16 | channel(1, pixel[1]) << 8 | channel(0, pixel[2])
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn compose_row_sse2(
    upper: &[[u16; 4]],
    lower: &[[u16; 4]],
    upper_weight: u16,
    lower_weight: u16,
    dither: [u16; 4],
    row_in: &[u8],
    row_out: &mut [u32],
) -> usize {
    use std::arch::x86_64::*;
    let steps = row_out.len() / 4;
    let zero = _mm_setzero_si128();
    let upper_factor = _mm_set1_epi16(upper_weight as i16);
    let lower_factor = _mm_set1_epi16(lower_weight as i16);
    let full = _mm_set1_epi16(255);
    let rounding = _mm_set1_epi16(128);
    let spread = _mm_set1_epi16(257);
    let color_only = _mm_set1_epi32(0x00FF_FFFF);
    let d = dither.map(|v| v as i16);
    let dither_first = _mm_set_epi16(0, d[1], d[1], d[1], 0, d[0], d[0], d[0]);
    let dither_second = _mm_set_epi16(0, d[3], d[3], d[3], 0, d[2], d[2], d[2]);
    let blend = |upper: __m128i, lower: __m128i, dither: __m128i, pixels: __m128i| {
        let field = _mm_add_epi16(
            _mm_mulhi_epu16(upper, upper_factor),
            _mm_mulhi_epu16(lower, lower_factor),
        );
        let field = _mm_srli_epi16(_mm_adds_epu16(field, dither), 8);
        let alpha = _mm_shufflehi_epi16(_mm_shufflelo_epi16(pixels, 0xFF), 0xFF);
        let keep = _mm_sub_epi16(full, alpha);
        let ordered = _mm_shufflehi_epi16(_mm_shufflelo_epi16(pixels, 0xC6), 0xC6);
        let under = _mm_mulhi_epu16(
            _mm_add_epi16(_mm_mullo_epi16(field, keep), rounding),
            spread,
        );
        _mm_add_epi16(ordered, under)
    };
    for step in 0..steps {
        let x = step * 4;
        unsafe {
            let pixels = _mm_loadu_si128(row_in.as_ptr().add(x * 4) as *const __m128i);
            let upper_first = _mm_loadu_si128(upper.as_ptr().add(x) as *const __m128i);
            let upper_second = _mm_loadu_si128(upper.as_ptr().add(x + 2) as *const __m128i);
            let lower_first = _mm_loadu_si128(lower.as_ptr().add(x) as *const __m128i);
            let lower_second = _mm_loadu_si128(lower.as_ptr().add(x + 2) as *const __m128i);
            let first = blend(
                upper_first,
                lower_first,
                dither_first,
                _mm_unpacklo_epi8(pixels, zero),
            );
            let second = blend(
                upper_second,
                lower_second,
                dither_second,
                _mm_unpackhi_epi8(pixels, zero),
            );
            let packed = _mm_and_si128(_mm_packus_epi16(first, second), color_only);
            _mm_storeu_si128(row_out.as_mut_ptr().add(x) as *mut __m128i, packed);
        }
    }
    steps * 4
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn compose_row_avx2(
    upper: &[[u16; 4]],
    lower: &[[u16; 4]],
    upper_weight: u16,
    lower_weight: u16,
    dither: [u16; 4],
    row_in: &[u8],
    row_out: &mut [u32],
) -> usize {
    use std::arch::x86_64::*;
    let steps = row_out.len() / 8;
    let upper_factor = _mm256_set1_epi16(upper_weight as i16);
    let lower_factor = _mm256_set1_epi16(lower_weight as i16);
    let full = _mm256_set1_epi16(255);
    let rounding = _mm256_set1_epi16(128);
    let spread = _mm256_set1_epi16(257);
    let color_only = _mm256_set1_epi32(0x00FF_FFFF);
    let d = dither.map(|v| v as i16);
    let dither = _mm256_set_epi16(
        0, d[3], d[3], d[3], 0, d[2], d[2], d[2], 0, d[1], d[1], d[1], 0, d[0], d[0], d[0],
    );
    let blend = |upper: __m256i, lower: __m256i, pixels: __m256i| {
        let field = _mm256_add_epi16(
            _mm256_mulhi_epu16(upper, upper_factor),
            _mm256_mulhi_epu16(lower, lower_factor),
        );
        let field = _mm256_srli_epi16(_mm256_adds_epu16(field, dither), 8);
        let alpha = _mm256_shufflehi_epi16(_mm256_shufflelo_epi16(pixels, 0xFF), 0xFF);
        let keep = _mm256_sub_epi16(full, alpha);
        let ordered = _mm256_shufflehi_epi16(_mm256_shufflelo_epi16(pixels, 0xC6), 0xC6);
        let under = _mm256_mulhi_epu16(
            _mm256_add_epi16(_mm256_mullo_epi16(field, keep), rounding),
            spread,
        );
        _mm256_add_epi16(ordered, under)
    };
    for step in 0..steps {
        let x = step * 8;
        unsafe {
            let load = |row: &[[u16; 4]], x: usize| {
                _mm256_loadu_si256(row.as_ptr().add(x) as *const __m256i)
            };
            let first_pixels =
                _mm256_cvtepu8_epi16(_mm_loadu_si128(row_in.as_ptr().add(x * 4) as *const __m128i));
            let second_pixels = _mm256_cvtepu8_epi16(_mm_loadu_si128(
                row_in.as_ptr().add(x * 4 + 16) as *const __m128i,
            ));
            let first = blend(load(upper, x), load(lower, x), first_pixels);
            let second = blend(load(upper, x + 4), load(lower, x + 4), second_pixels);
            let packed =
                _mm256_permute4x64_epi64(_mm256_packus_epi16(first, second), 0b11_01_10_00);
            _mm256_storeu_si256(
                row_out.as_mut_ptr().add(x) as *mut __m256i,
                _mm256_and_si256(packed, color_only),
            );
        }
    }
    steps * 8
}
