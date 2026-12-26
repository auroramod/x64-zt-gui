use crate::game::Game;
use crate::ui::backdrop::{Colors, Style};
use crate::ui::theme::{self, Accent, Appearance, Mode, TextSize};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const DARK_THEME: &str = "aurora";
const LIGHT_THEME: &str = "plain";
const DEFAULT_ACCENT: &str = "green";
const DEFAULT_TEXT_SIZE: &str = "normal";
const DEFAULT_RUN_ARGUMENTS: &str = "+set fs_game mods/";
const DEFAULT_RUNNER: &str = "wine";
const DEFAULT_WINDOW: [u32; 2] = [720, 800];
const DEFAULT_BACKDROP: &str = "none";
const DEFAULT_BACKDROP_COLORS: &str = "accent";
const BACKDROP_SPEED_RANGE: (f32, f32) = (0.25, 3.0);
const BACKDROP_BRIGHTNESS_RANGE: (f32, f32) = (0.4, 1.6);
const DEFAULT_LOG_SPLIT: f32 = 0.42;
const LOG_SPLIT_RANGE: (f32, f32) = (0.15, 0.8);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum Threads {
    #[default]
    All,
    Half,
    Single,
}

impl Threads {
    pub const ALL: [Threads; 3] = [Threads::All, Threads::Half, Threads::Single];
}

impl From<u8> for Threads {
    fn from(stored: u8) -> Threads {
        Threads::ALL
            .get(usize::from(stored))
            .copied()
            .unwrap_or_default()
    }
}

impl From<Threads> for u8 {
    fn from(threads: Threads) -> u8 {
        threads as u8
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum ImageSize {
    #[default]
    Full,
    Large,
    Medium,
    Small,
}

impl ImageSize {
    pub const ALL: [ImageSize; 4] = [
        ImageSize::Full,
        ImageSize::Large,
        ImageSize::Medium,
        ImageSize::Small,
    ];

    pub fn pixels(self) -> Option<u32> {
        match self {
            ImageSize::Full => None,
            ImageSize::Large => Some(4096),
            ImageSize::Medium => Some(2048),
            ImageSize::Small => Some(1024),
        }
    }
}

impl From<u8> for ImageSize {
    fn from(stored: u8) -> ImageSize {
        ImageSize::ALL
            .get(usize::from(stored))
            .copied()
            .unwrap_or_default()
    }
}

impl From<ImageSize> for u8 {
    fn from(size: ImageSize) -> u8 {
        size as u8
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub paths: BTreeMap<String, String>,
    pub zonetool_path: String,
    pub update_zonetool: bool,
    pub offer_install: bool,
    pub welcomed: Option<bool>,
    pub theme: String,
    pub scheme: String,
    pub accent: String,
    pub text_size: String,
    pub animations: bool,
    pub animation_speed: f32,
    pub threads: Threads,
    pub build_cache: bool,
    pub dds: bool,
    pub streamed_images: bool,
    pub cast_files: bool,
    pub more_memory: bool,
    pub max_image_size: ImageSize,
    pub generate_csv: bool,
    pub move_to_usermaps: bool,
    pub usermap_preview: bool,
    pub auto_convert: bool,
    pub hide_transient_zones: bool,
    pub rebuild_after_reflections: bool,
    pub cheats: bool,
    pub developer: bool,
    pub run_arguments: String,
    pub last_tab: String,
    pub window: [u32; 2],
    pub log_split: f32,
    pub log_wrap: bool,
    pub runner: String,
    pub asset_listings: BTreeMap<String, String>,
    pub asset_references: bool,
    pub folder_games_only: bool,
    pub backdrop: String,
    pub backdrop_colors: String,
    pub backdrop_speed: f32,
    pub backdrop_brightness: f32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            paths: Game::ALL
                .into_iter()
                .map(|game| (game.name().to_string(), String::new()))
                .collect(),
            zonetool_path: String::new(),
            update_zonetool: true,
            offer_install: true,
            welcomed: None,
            theme: DARK_THEME.into(),
            scheme: String::new(),
            accent: DEFAULT_ACCENT.into(),
            text_size: DEFAULT_TEXT_SIZE.into(),
            animations: true,
            animation_speed: 1.0,
            threads: Threads::All,
            build_cache: true,
            dds: false,
            streamed_images: false,
            cast_files: false,
            more_memory: false,
            max_image_size: ImageSize::Full,
            generate_csv: true,
            move_to_usermaps: true,
            usermap_preview: true,
            auto_convert: false,
            hide_transient_zones: true,
            rebuild_after_reflections: false,
            cheats: true,
            developer: true,
            run_arguments: DEFAULT_RUN_ARGUMENTS.into(),
            last_tab: Game::H1.name().into(),
            window: DEFAULT_WINDOW,
            log_split: DEFAULT_LOG_SPLIT,
            log_wrap: true,
            runner: DEFAULT_RUNNER.into(),
            asset_listings: BTreeMap::new(),
            asset_references: false,
            folder_games_only: false,
            backdrop: DEFAULT_BACKDROP.into(),
            backdrop_colors: DEFAULT_BACKDROP_COLORS.into(),
            backdrop_speed: 1.0,
            backdrop_brightness: 1.0,
        }
    }
}

pub const BACKDROP_SPEED: (f32, f32, f32) = (BACKDROP_SPEED_RANGE.0, BACKDROP_SPEED_RANGE.1, 0.25);
pub const BACKDROP_BRIGHTNESS: (f32, f32, f32) = (
    BACKDROP_BRIGHTNESS_RANGE.0,
    BACKDROP_BRIGHTNESS_RANGE.1,
    0.1,
);

impl Settings {
    pub fn from_json(text: &str) -> Settings {
        let mut settings: Settings = serde_json::from_str(text).unwrap_or_default();
        for game in Game::ALL {
            let path = settings.path(game).to_string();
            settings.set_path(game, path);
        }
        settings.log_split = settings
            .log_split
            .clamp(LOG_SPLIT_RANGE.0, LOG_SPLIT_RANGE.1);
        settings
    }

    pub fn path(&self, game: Game) -> &str {
        self.paths.get(game.name()).map_or("", String::as_str)
    }

    pub fn set_path(&mut self, game: Game, path: String) {
        self.paths
            .insert(game.name().to_string(), game_root(game, path));
    }

    pub fn game_folder(&self, game: Game) -> Option<PathBuf> {
        let path = Path::new(self.path(game).trim());
        (!path.as_os_str().is_empty() && path.is_dir()).then(|| path.to_path_buf())
    }

    pub fn shown_games(&self, current: Game) -> impl Iterator<Item = Game> + '_ {
        Game::available().filter(move |game| {
            !self.folder_games_only || *game == current || !self.path(*game).trim().is_empty()
        })
    }

    pub fn asset_listing(&self, game: Game) -> Option<&str> {
        self.asset_listings
            .get(game.name())
            .map(|path| path.trim())
            .filter(|path| !path.is_empty())
    }

    pub fn mode(&self) -> Mode {
        Mode::from_name(&self.scheme).unwrap_or(if self.theme == LIGHT_THEME {
            Mode::Light
        } else {
            Mode::Dark
        })
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.scheme = mode.name().into();
        self.theme = if mode == Mode::Light {
            LIGHT_THEME.into()
        } else {
            DARK_THEME.into()
        };
    }

    pub fn text_size(&self) -> TextSize {
        TextSize::from_name(&self.text_size)
    }

    pub fn animation_speed(&self) -> f32 {
        self.animation_speed
            .clamp(theme::SPEED_MIN, theme::SPEED_MAX)
    }

    pub fn appearance(&self) -> Appearance {
        Appearance {
            mode: self.mode(),
            accent: Accent::from_name(&self.accent),
            text_scale: self.text_size().scale(),
            motion: if self.animations {
                self.animation_speed()
            } else {
                0.0
            },
            backdrop: Style::from_name(&self.backdrop),
            backdrop_colors: match (
                Accent::from_name(&self.accent),
                Colors::from_name(&self.backdrop_colors),
            ) {
                (Accent::Rainbow, Colors::Accent) => Colors::Rainbow,
                (_, colors) => colors,
            },
            backdrop_speed: self
                .backdrop_speed
                .clamp(BACKDROP_SPEED_RANGE.0, BACKDROP_SPEED_RANGE.1),
            backdrop_brightness: self
                .backdrop_brightness
                .clamp(BACKDROP_BRIGHTNESS_RANGE.0, BACKDROP_BRIGHTNESS_RANGE.1),
        }
    }
}

const OODLE_PREFIX: &str = "oo2core";

fn has_oodle(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with(OODLE_PREFIX) && name.ends_with(".dll")
        })
    })
}

fn game_root(game: Game, path: String) -> String {
    let root = Path::new(path.trim());
    if !game.info().stores_zones_in_casc || !root.is_dir() {
        return path;
    }
    let outermost = root
        .ancestors()
        .skip_while(|folder| !has_oodle(folder))
        .take_while(|folder| has_oodle(folder))
        .last();
    if let Some(folder) = outermost {
        return if folder == root {
            path
        } else {
            crate::platform::path_text(folder)
        };
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return path;
    };
    let mut inner = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|folder| folder.is_dir() && has_oodle(folder));
    match (inner.next(), inner.next()) {
        (Some(folder), None) => crate::platform::path_text(&folder),
        _ => path,
    }
}
