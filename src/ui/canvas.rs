use crate::ui::{rainbow, theme};
use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};
use std::borrow::Cow;
use std::collections::HashMap;
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LinearGradient, Paint, Path, PathBuilder,
    Pattern, Pixmap, Point, Rect, SpreadMode, Stroke, Transform,
};

fn solid(pixmap: &Pixmap, color: Color) -> Paint<'static> {
    Paint {
        shader: rainbow::shader(pixmap, color),
        anti_alias: true,
        ..Paint::default()
    }
}

pub fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    let mut b = PathBuilder::new();
    push_rounded_rect(&mut b, x, y, w, h, radius);
    b.finish()
}

fn push_rounded_rect(b: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = r * 0.552_284_8;
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
}

pub fn fill_rounded_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: Color,
) {
    if let Some(path) = rounded_rect_path(x, y, w, h, radius) {
        pixmap.fill_path(
            &path,
            &solid(pixmap, color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn fill_rounded_gradient(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    top: Color,
    bottom: Color,
) {
    if rainbow::keyed(top) {
        let color = theme::mix(top, bottom, 0.5);
        return fill_rounded_rect(pixmap, x, y, w, h, radius, color);
    }
    let stops = vec![GradientStop::new(0.0, top), GradientStop::new(1.0, bottom)];
    let Some(shader) = LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x, y + h),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        fill_rounded_rect(pixmap, x, y, w, h, radius, top);
        return;
    };
    let paint = Paint {
        anti_alias: true,
        shader,
        ..Paint::default()
    };
    if let Some(path) = rounded_rect_path(x, y, w, h, radius) {
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_rounded_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    width: f32,
    color: Color,
) {
    let inset = width / 2.0;
    if let Some(path) = rounded_rect_path(x + inset, y + inset, w - width, h - width, radius) {
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(
            &path,
            &solid(pixmap, color),
            &stroke,
            Transform::identity(),
            None,
        );
    }
}

pub fn fill_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, color: Color) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, radius) {
        pixmap.fill_path(
            &path,
            &solid(pixmap, color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

pub fn fill_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Color) {
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        pixmap.fill_rect(rect, &solid(pixmap, color), Transform::identity(), None);
    }
}

pub fn replace_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Color) {
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        let mut paint = solid(pixmap, color);
        paint.blend_mode = tiny_skia::BlendMode::Source;
        paint.anti_alias = false;
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

pub fn darken(pixmap: &mut Pixmap, alpha: f32) {
    let keep = ((1.0 - alpha.clamp(0.0, 1.0)) * 256.0).round() as u32;
    let cover = 255 - ((255 * keep) >> 8);
    for pixel in pixmap.data_mut().chunks_exact_mut(4) {
        pixel[0] = ((pixel[0] as u32 * keep) >> 8) as u8;
        pixel[1] = ((pixel[1] as u32 * keep) >> 8) as u8;
        pixel[2] = ((pixel[2] as u32 * keep) >> 8) as u8;
        pixel[3] = (((pixel[3] as u32 * keep) >> 8) + cover).min(255) as u8;
    }
}

pub fn stroke_polyline(pixmap: &mut Pixmap, points: &[(f32, f32)], width: f32, color: Color) {
    let Some(&(x, y)) = points.first() else {
        return;
    };
    let mut b = PathBuilder::new();
    b.move_to(x, y);
    for &(x, y) in &points[1..] {
        b.line_to(x, y);
    }
    if let Some(path) = b.finish() {
        let stroke = Stroke {
            width,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(
            &path,
            &solid(pixmap, color),
            &stroke,
            Transform::identity(),
            None,
        );
    }
}

pub fn fill_rounded_image(
    pixmap: &mut Pixmap,
    image: &Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
) {
    let (sx, sy) = (w / image.width() as f32, h / image.height() as f32);
    let paint = Paint {
        anti_alias: true,
        shader: Pattern::new(
            image.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            1.0,
            Transform::from_row(sx, 0.0, 0.0, sy, x, y),
        ),
        ..Paint::default()
    };
    if let Some(path) = rounded_rect_path(x, y, w, h, radius) {
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

pub fn draw_image(
    pixmap: &mut Pixmap,
    image: &Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    opacity: f32,
) {
    let scale = (w / image.width() as f32).max(h / image.height() as f32);
    let paint = Paint {
        anti_alias: true,
        shader: Pattern::new(
            image.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bicubic,
            opacity.clamp(0.0, 1.0),
            Transform::from_row(scale, 0.0, 0.0, scale, x, y),
        ),
        ..Paint::default()
    };
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

pub fn pixmap_from_png(bytes: &[u8]) -> Option<Pixmap> {
    Pixmap::decode_png(bytes).ok()
}

pub fn resized(image: &Pixmap, size: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(size, size)?;
    let mut source = image.clone();
    while source.width() >= size * 4 {
        let half = source.width() / 2;
        let mut next = Pixmap::new(half, half)?;
        draw_image(&mut next, &source, 0.0, 0.0, half as f32, half as f32, 1.0);
        source = next;
    }
    draw_image(&mut out, &source, 0.0, 0.0, size as f32, size as f32, 1.0);
    Some(out)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Weight {
    Regular,
    Bold,
    Mono,
    MonoBold,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

struct GlyphImage {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    coverage: Vec<u8>,
}

const GLYPH_CACHE_LIMIT: usize = 4096;

pub struct TextRenderer {
    fonts: Vec<FontRef<'static>>,
    em_to_line: Vec<f32>,
    x_height: Vec<f32>,
    regular_chain: Vec<usize>,
    bold_chain: Vec<usize>,
    mono_chain: Vec<usize>,
    mono_bold_chain: Vec<usize>,
    cache: HashMap<(u8, u16, u16, u8), Option<GlyphImage>>,
    clip: Option<(i32, i32, i32, i32)>,
}

fn map_bytes(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    let map = unsafe { memmap2::Mmap::map(&file).ok()? };
    Some(&**Box::leak(Box::new(map)))
}

fn map_font(path: &std::path::Path, index: u32) -> Option<FontRef<'static>> {
    FontRef::try_from_slice_and_index(map_bytes(path)?, index).ok()
}

struct FontNames {
    folders: Vec<std::path::PathBuf>,
    regular: &'static [&'static str],
    bold: &'static [&'static str],
    mono: &'static [&'static str],
    mono_bold: &'static [&'static str],
    fallbacks: &'static [&'static [&'static str]],
}

fn font_names() -> FontNames {
    if cfg!(windows) {
        let folder = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "C:\\Windows".into())
            .join("Fonts");
        FontNames {
            folders: vec![folder],
            regular: &["SegUIVar.ttf", "segoeui.ttf", "arial.ttf"],
            bold: &["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"],
            mono: &["CascadiaMono.ttf", "consola.ttf", "cour.ttf"],
            mono_bold: &["consolab.ttf", "courbd.ttf"],
            fallbacks: &[
                &["seguisym.ttf"],
                &["msyh.ttc", "msyh.ttf"],
                &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
                &["malgun.ttf"],
            ],
        }
    } else if cfg!(target_os = "macos") {
        FontNames {
            folders: vec![
                "/System/Library/Fonts".into(),
                "/System/Library/Fonts/Supplemental".into(),
                "/Library/Fonts".into(),
            ],
            regular: &["SFNS.ttf", "Helvetica.ttc", "Arial.ttf"],
            bold: &["SFNS.ttf", "Arial Bold.ttf"],
            mono: &["Menlo.ttc", "Monaco.ttf", "Courier New.ttf"],
            mono_bold: &["Menlo.ttc"],
            fallbacks: &[
                &["PingFang.ttc", "Hiragino Sans GB.ttc"],
                &["AppleSDGothicNeo.ttc"],
            ],
        }
    } else {
        FontNames {
            folders: vec![
                "/usr/share/fonts/truetype/dejavu".into(),
                "/usr/share/fonts/TTF".into(),
                "/usr/share/fonts/dejavu".into(),
                "/usr/share/fonts/truetype/liberation".into(),
                "/usr/share/fonts/liberation".into(),
                "/usr/share/fonts/truetype/noto".into(),
                "/usr/share/fonts/noto".into(),
                "/usr/share/fonts/google-noto".into(),
            ],
            regular: &[
                "NotoSans-Regular.ttf",
                "DejaVuSans.ttf",
                "LiberationSans-Regular.ttf",
            ],
            bold: &[
                "NotoSans-SemiBold.ttf",
                "NotoSans-Bold.ttf",
                "DejaVuSans-Bold.ttf",
                "LiberationSans-Bold.ttf",
            ],
            mono: &[
                "DejaVuSansMono.ttf",
                "LiberationMono-Regular.ttf",
                "NotoSansMono-Regular.ttf",
            ],
            mono_bold: &[
                "DejaVuSansMono-Bold.ttf",
                "LiberationMono-Bold.ttf",
                "NotoSansMono-Bold.ttf",
            ],
            fallbacks: &[&["NotoSansCJK-Regular.ttc", "NotoSansCJKsc-Regular.otf"]],
        }
    }
}

impl TextRenderer {
    pub fn new() -> TextRenderer {
        let names = font_names();
        let mut fonts = Vec::new();
        let mut load = |list: &[&str]| -> Option<usize> {
            list.iter()
                .find_map(|name| {
                    names
                        .folders
                        .iter()
                        .find_map(|folder| map_font(&folder.join(name), 0))
                })
                .map(|font| {
                    fonts.push(font);
                    fonts.len() - 1
                })
        };
        let regular = load(names.regular);
        let bold = load(names.bold);
        let mono = load(names.mono);
        let mono_bold = load(names.mono_bold);
        let fallbacks: Vec<usize> = names
            .fallbacks
            .iter()
            .filter_map(|list| load(list))
            .collect();
        let chain = |primary: Option<usize>, second: Option<usize>| {
            primary
                .into_iter()
                .chain(second)
                .chain(fallbacks.iter().copied())
                .collect::<Vec<_>>()
        };
        let regular_chain = chain(regular, None);
        let bold_chain = chain(bold.or(regular), None);
        let mono_chain = chain(mono.or(regular), regular);
        let mono_bold_chain = chain(mono_bold.or(mono).or(bold), regular);
        let em_to_line = fonts
            .iter()
            .map(|face| face.height_unscaled() / face.units_per_em().unwrap_or(1000.0))
            .collect();
        let x_height = fonts
            .iter()
            .map(|face| {
                let id = face.glyph_id('x');
                face.outline(id).map_or(0.0, |shape| {
                    (shape.bounds.max.y - shape.bounds.min.y).abs() / face.height_unscaled()
                })
            })
            .collect();
        TextRenderer {
            fonts,
            em_to_line,
            x_height,
            regular_chain,
            bold_chain,
            mono_chain,
            mono_bold_chain,
            cache: HashMap::new(),
            clip: None,
        }
    }

    pub fn set_clip(&mut self, clip: Option<(i32, i32, i32, i32)>) {
        self.clip = clip;
    }

    fn scale(&self, font: usize, size: f32) -> PxScale {
        PxScale::from(size * self.em_to_line[font])
    }

    fn draw_scale(&self, font: usize, size: f32) -> PxScale {
        let scale = self.scale(font, size);
        let x_height = self.x_height[font] * scale.y;
        if !(3.0..=40.0).contains(&x_height) {
            return scale;
        }
        let snapped = x_height.round().max(1.0);
        PxScale {
            x: scale.x,
            y: scale.y * snapped / x_height,
        }
    }

    fn chain(&self, weight: Weight) -> &[usize] {
        match weight {
            Weight::Regular => &self.regular_chain,
            Weight::Bold => &self.bold_chain,
            Weight::Mono => &self.mono_chain,
            Weight::MonoBold => &self.mono_bold_chain,
        }
    }

    fn glyph_for(&self, c: char, weight: Weight) -> Option<(usize, GlyphId)> {
        if c == '\u{200B}' || c == '\u{FEFF}' || c.is_control() {
            return None;
        }
        let chain = self.chain(weight);
        for &index in chain {
            let id = self.fonts[index].glyph_id(c);
            if id.0 != 0 {
                return Some((index, id));
            }
        }
        chain
            .first()
            .map(|&index| (index, self.fonts[index].glyph_id(c)))
    }

    pub fn ascent(&self, size: f32, weight: Weight) -> f32 {
        self.chain(weight)
            .first()
            .map(|&i| self.fonts[i].as_scaled(self.scale(i, size)).ascent())
            .unwrap_or(size)
    }

    pub fn top_for_middle(&self, middle: f32, size: f32, weight: Weight) -> f32 {
        let cap = self
            .glyph_for('H', weight)
            .and_then(|(font, id)| {
                let scaled = self.fonts[font].as_scaled(self.scale(font, size));
                self.fonts[font].outline(id).map(|outline| {
                    (outline.bounds.max.y - outline.bounds.min.y).abs() * scaled.scale().y
                        / self.fonts[font].height_unscaled()
                })
            })
            .unwrap_or(size * 0.7);
        middle + cap / 2.0 - self.ascent(size, weight)
    }

    pub fn mono_advance(&self, size: f32) -> f32 {
        self.measure("M", size, Weight::Mono).max(1.0)
    }

    pub fn measure(&self, text: &str, size: f32, weight: Weight) -> f32 {
        let mut previous: Option<(usize, GlyphId)> = None;
        let mut width = 0.0;
        for c in text.chars() {
            let Some((font, id)) = self.glyph_for(c, weight) else {
                continue;
            };
            let scaled = self.fonts[font].as_scaled(self.scale(font, size));
            if let Some((_, before)) = previous.filter(|(f, _)| *f == font) {
                width += scaled.kern(before, id);
            }
            previous = Some((font, id));
            width += scaled.h_advance(id);
        }
        width
    }

    pub fn offset_at(&self, text: &str, size: f32, weight: Weight, x: f32) -> usize {
        let mut pen = 0.0;
        for (i, c) in text.char_indices() {
            let advance = self.measure(c.encode_utf8(&mut [0; 4]), size, weight);
            if x < pen + advance / 2.0 {
                return i;
            }
            pen += advance;
        }
        text.len()
    }

    pub fn fit<'t>(
        &self,
        text: &'t str,
        size: f32,
        weight: Weight,
        max_width: f32,
    ) -> Cow<'t, str> {
        if self.measure(text, size, weight) <= max_width {
            return Cow::Borrowed(text);
        }
        let ellipsis = self.measure("\u{2026}", size, weight);
        let mut width = 0.0;
        let mut end = 0;
        for (i, c) in text.char_indices() {
            let Some((f, id)) = self.glyph_for(c, weight) else {
                continue;
            };
            let advance = self.fonts[f].as_scaled(self.scale(f, size)).h_advance(id);
            if width + advance + ellipsis > max_width {
                break;
            }
            width += advance;
            end = i + c.len_utf8();
        }
        Cow::Owned(format!("{}\u{2026}", text[..end].trim_end()))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        weight: Weight,
        color: Color,
        max_width: f32,
        align: Align,
    ) -> f32 {
        let fitted = self.fit(text, size, weight, max_width).into_owned();
        let width = self.measure(&fitted, size, weight);
        let start = match align {
            Align::Left => x,
            Align::Center => x + (max_width - width) / 2.0,
            Align::Right => x + max_width - width,
        };
        self.draw_run(pixmap, &fitted, start, y, size, weight, color);
        width
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_run(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        weight: Weight,
        color: Color,
    ) -> f32 {
        if self.fonts.is_empty() {
            return x;
        }
        let baseline = (y + self.ascent(size, weight)).round();
        let size_key = (size * 4.0).round() as u16;
        let mut pen = x;
        let mut previous: Option<(usize, GlyphId)> = None;
        let right_edge = self
            .clip
            .map_or(pixmap.width() as f32, |clip| clip.2 as f32);
        for c in text.chars() {
            if pen > right_edge {
                break;
            }
            let Some((font, id)) = self.glyph_for(c, weight) else {
                continue;
            };
            let scale = self.scale(font, size);
            let advance = self.fonts[font].as_scaled(scale).h_advance(id);
            if let Some((_, previous_id)) = previous.filter(|(f, _)| *f == font) {
                pen += self.fonts[font].as_scaled(scale).kern(previous_id, id);
            }
            previous = Some((font, id));
            if c == ' ' {
                pen += advance;
                continue;
            }
            let quarters = (pen * 4.0).round();
            let whole = (quarters / 4.0).floor();
            let quarter = (quarters - whole * 4.0) as u8;
            let key = (font as u8, id.0, size_key, quarter);
            if !self.cache.contains_key(&key) {
                if self.cache.len() >= GLYPH_CACHE_LIMIT {
                    self.cache.clear();
                }
                let glyph = id.with_scale_and_position(
                    self.draw_scale(font, size),
                    ab_glyph::point(quarter as f32 / 4.0, 0.0),
                );
                let image = self.fonts[font].outline_glyph(glyph).map(|outlined| {
                    let bounds = outlined.px_bounds();
                    let (w, h) = (bounds.width() as usize, bounds.height() as usize);
                    let mut coverage = vec![0u8; w * h];
                    outlined.draw(|gx, gy, value| {
                        let index = gy as usize * w + gx as usize;
                        if index < coverage.len() {
                            coverage[index] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
                        }
                    });
                    GlyphImage {
                        left: bounds.min.x as i32,
                        top: bounds.min.y as i32,
                        width: w,
                        height: h,
                        coverage,
                    }
                });
                self.cache.insert(key, image);
            }
            if let Some(Some(image)) = self.cache.get(&key) {
                let tinted = rainbow::tint(pixmap, color, pen, baseline);
                blend_coverage(
                    pixmap,
                    image,
                    whole as i32 + image.left,
                    baseline as i32 + image.top,
                    tinted.premultiply().to_color_u8(),
                    self.clip,
                );
            }
            pen += advance;
        }
        pen
    }
}

const TEXT_GAMMA: f32 = 1.8;

struct GammaTables {
    to_light: [u16; 256],
    to_value: Vec<u8>,
}

fn gamma_tables() -> &'static GammaTables {
    static TABLES: std::sync::OnceLock<GammaTables> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| {
        let mut to_light = [0u16; 256];
        for (v, light) in to_light.iter_mut().enumerate() {
            *light = ((v as f32 / 255.0).powf(TEXT_GAMMA) * 4095.0).round() as u16;
        }
        let to_value = (0..4096)
            .map(|level| ((level as f32 / 4095.0).powf(1.0 / TEXT_GAMMA) * 255.0).round() as u8)
            .collect();
        GammaTables { to_light, to_value }
    })
}

fn blend_coverage(
    pixmap: &mut Pixmap,
    glyph: &GlyphImage,
    x: i32,
    y: i32,
    color: tiny_skia::PremultipliedColorU8,
    clip: Option<(i32, i32, i32, i32)>,
) {
    let (pw, ph) = (pixmap.width() as i32, pixmap.height() as i32);
    let (cx0, cy0, cx1, cy1) = clip.map_or((0, 0, pw, ph), |(a, b, c, d)| {
        (a.max(0), b.max(0), c.min(pw), d.min(ph))
    });
    let data = pixmap.data_mut();
    let source = [
        color.red() as u32,
        color.green() as u32,
        color.blue() as u32,
        color.alpha() as u32,
    ];
    let tables = gamma_tables();
    let straight = |channel: u32| {
        (channel * 255)
            .checked_div(source[3])
            .map_or(0, |value| tables.to_light[value.min(255) as usize] as u32)
    };
    let light = [
        straight(source[0]),
        straight(source[1]),
        straight(source[2]),
    ];
    let dark_ink = theme::plain() && source[0] + source[1] + source[2] < 3 * source[3] / 2;
    for gy in 0..glyph.height as i32 {
        let py = y + gy;
        if py < cy0 || py >= cy1 {
            continue;
        }
        for gx in 0..glyph.width as i32 {
            let px = x + gx;
            if px < cx0 || px >= cx1 {
                continue;
            }
            let coverage = glyph.coverage[(gy as usize) * glyph.width + gx as usize] as u32;
            if coverage == 0 {
                continue;
            }
            let i = ((py * pw + px) * 4) as usize;
            let alpha = source[3] * coverage / 255;
            let keep = 255 - alpha;
            if data[i + 3] == 255 && !dark_ink {
                for channel in 0..3 {
                    let under = tables.to_light[data[i + channel] as usize] as u32;
                    let mixed = (light[channel] * alpha + under * keep) / 255;
                    data[i + channel] = tables.to_value[mixed.min(4095) as usize];
                }
                continue;
            }
            for channel in 0..4 {
                let src = source[channel] * coverage / 255;
                data[i + channel] = (src + data[i + channel] as u32 * keep / 255).min(255) as u8;
            }
        }
    }
}
