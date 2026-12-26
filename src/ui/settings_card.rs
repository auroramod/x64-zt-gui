use super::control::Slider;
use super::{Application, CardButton, Control, Switch};
use crate::game::Game;
use crate::settings::Settings;
use crate::settings::{ImageSize, Threads};
use crate::ui::backdrop::{Backdrop, Colors, Style};
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::text_edit::TextEdit;
use crate::ui::theme::{self, Accent, Level, Mode, TextSize};
use crate::ui::widgets::{self, Area, Canvas, FieldLook, Glyph, Look};
use std::path::PathBuf;

pub struct SettingsCard {
    pub draft: Settings,
    pub section: Section,
    pub paths: Vec<(Game, TextEdit)>,
    pub zonetool: TextEdit,
    pub invalid: Option<(Control, String)>,
    pub start_menu: bool,
    pub original_start_menu: bool,
}

const LINK_BUTTON_WIDTH: f32 = 72.0;

const SWITCHES: [(Switch, &str); 7] = [
    (Switch::UpdateZonetool, "Automatic updates"),
    (Switch::BuildCache, "Build cache"),
    (Switch::Dds, "DDS images"),
    (Switch::StreamedImages, "Streamed images"),
    (Switch::CastFiles, "Cast files"),
    (Switch::MoreMemory, "More memory"),
    (Switch::HideTransient, "Hide transient (_tr) zones"),
];

const THREADS: [(Threads, &str); 3] = [
    (Threads::All, "All"),
    (Threads::Half, "Half"),
    (Threads::Single, "1"),
];

const IMAGE_SIZES: [(ImageSize, &str); 4] = [
    (ImageSize::Full, "Full"),
    (ImageSize::Large, "4096"),
    (ImageSize::Medium, "2048"),
    (ImageSize::Small, "1024"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Section {
    #[default]
    GameFolders,
    Zonetool,
    Appearance,
    About,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::GameFolders,
        Section::Zonetool,
        Section::Appearance,
        Section::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::GameFolders => "Game folders",
            Section::Zonetool => "x64-zt",
            Section::Appearance => "Appearance",
            Section::About => "About",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

pub const LINKS: [(&str, &str); 6] = [
    ("GitHub", "https://github.com/auroramod/x64-zt-gui"),
    ("GitHub", "https://github.com/auroramod/x64-zt"),
    ("GitHub", "https://github.com/auroramod"),
    ("Website", "https://auroramod.dev/"),
    ("Docs", "https://docs.auroramod.dev/"),
    ("Discord", "https://discord.gg/RzzXu5EVnh"),
];

const LINK_ROWS: [(&str, std::ops::Range<usize>); 3] =
    [("x64-zt-gui", 0..1), ("x64-zt", 1..2), ("Aurora", 2..6)];

impl SettingsCard {
    pub fn new(settings: &Settings) -> SettingsCard {
        let start_menu = crate::shortcut::is_present();
        SettingsCard {
            start_menu,
            original_start_menu: start_menu,
            draft: settings.clone(),
            section: Section::default(),
            paths: Game::available()
                .map(|game| (game, TextEdit::new(settings.path(game).to_string())))
                .collect(),
            zonetool: TextEdit::new(settings.zonetool_path.clone()),
            invalid: None,
        }
    }

    pub fn edit(&self, control: Control) -> Option<&TextEdit> {
        match control {
            Control::PathField(game) => self.paths.iter().find(|(g, _)| *g == game).map(|(_, e)| e),
            Control::ZonetoolField => Some(&self.zonetool),
            _ => None,
        }
    }

    pub fn edit_mut(&mut self, control: Control) -> Option<&mut TextEdit> {
        match control {
            Control::PathField(game) => self
                .paths
                .iter_mut()
                .find(|(g, _)| *g == game)
                .map(|(_, e)| e),
            Control::ZonetoolField => Some(&mut self.zonetool),
            _ => None,
        }
    }

    pub fn set_path(&mut self, game: Game, text: String) {
        if let Some((_, edit)) = self.paths.iter_mut().find(|(g, _)| *g == game) {
            edit.set(text);
        }
        self.invalid = None;
    }

    pub fn switch_on(&self, switch: Switch) -> bool {
        let d = &self.draft;
        match switch {
            Switch::BuildCache => d.build_cache,
            Switch::Dds => d.dds,
            Switch::StreamedImages => d.streamed_images,
            Switch::CastFiles => d.cast_files,
            Switch::MoreMemory => d.more_memory,
            Switch::StartMenu => self.start_menu,
            Switch::Animations => d.animations,
            Switch::FolderGamesOnly => d.folder_games_only,
            Switch::HideTransient => d.hide_transient_zones,
            Switch::UpdateZonetool => d.update_zonetool,
        }
    }

    pub fn flip(&mut self, switch: Switch) -> bool {
        let d = &mut self.draft;
        match switch {
            Switch::BuildCache => d.build_cache = !d.build_cache,
            Switch::Dds => d.dds = !d.dds,
            Switch::StreamedImages => d.streamed_images = !d.streamed_images,
            Switch::CastFiles => d.cast_files = !d.cast_files,
            Switch::MoreMemory => d.more_memory = !d.more_memory,
            Switch::StartMenu => self.start_menu = !self.start_menu,
            Switch::Animations => d.animations = !d.animations,
            Switch::FolderGamesOnly => d.folder_games_only = !d.folder_games_only,
            Switch::HideTransient => d.hide_transient_zones = !d.hide_transient_zones,
            Switch::UpdateZonetool => d.update_zonetool = !d.update_zonetool,
        }
        self.switch_on(switch)
    }

    pub fn validate(&mut self) -> Result<(), (Control, String)> {
        for (game, edit) in &self.paths {
            let text = clean_path(&edit.text);
            if !text.is_empty() && !std::path::Path::new(text).is_dir() {
                self.section = Section::GameFolders;
                return Err((
                    Control::PathField(*game),
                    format!("{} path does not exist", game.label()),
                ));
            }
        }
        let zonetool = clean_path(&self.zonetool.text);
        if !zonetool.is_empty() && !std::path::Path::new(zonetool).exists() {
            self.section = Section::Zonetool;
            return Err((
                Control::ZonetoolField,
                "zonetool path does not exist".into(),
            ));
        }
        Ok(())
    }

    pub fn finish(&self) -> Settings {
        let mut settings = self.draft.clone();
        for (game, edit) in &self.paths {
            settings.set_path(*game, clean_path(&edit.text).to_string());
        }
        settings.zonetool_path = clean_path(&self.zonetool.text).to_string();
        settings
    }

    pub fn open_target(&self, control: Control) -> Result<PathBuf, String> {
        let (field, name) = match control {
            Control::OpenPath(game) => (Control::PathField(game), "Folder"),
            _ => (Control::ZonetoolField, "zonetool"),
        };
        let text = self.edit(field).map_or("", |edit| clean_path(&edit.text));
        if text.is_empty() {
            return Err(format!("{name} not set"));
        }
        let path = PathBuf::from(text);
        if !path.exists() {
            return Err(format!("{name} does not exist"));
        }
        Ok(path)
    }
}

/// Trims whitespace and the quotes Explorer's "Copy as path" adds.
fn clean_path(text: &str) -> &str {
    text.trim().trim_matches('"').trim()
}

const ROW: f32 = 34.0;
/// Extra room under a field whose path is invalid, so the message has its own line.
const FAULT: f32 = 14.0;
const FAULT_LINE: f32 = 16.0;
const LABEL: f32 = 78.0;
const SETTING: f32 = 38.0;
const CHOICE: f32 = 216.0;
const SLIDER: f32 = 150.0;
const APPEARANCE_ROWS: usize = 6;
const BACKDROP_ROWS: usize = 3;
const TILE_COLUMNS: usize = 9;
const TILE_HEIGHT: f32 = 34.0;
const TILE_LABEL: f32 = 20.0;
const TILE_GAP: f32 = 6.0;
const PREVIEW_SHRINK: f32 = 3.0;

fn backdrop_tiles_height(c: &Canvas) -> f32 {
    let rows = Style::ALL.len().div_ceil(TILE_COLUMNS) as f32;
    rows * c.px(TILE_HEIGHT + TILE_LABEL) + (rows + 1.0) * c.px(TILE_GAP)
}

fn appearance_rows(draft: &Settings) -> usize {
    let shown = draft.appearance().backdrop != Style::None;
    APPEARANCE_ROWS + if shown { BACKDROP_ROWS } else { 0 }
}

fn offers_install() -> bool {
    crate::install::IS_SUPPORTED && !crate::install::is_running_installed()
}

fn about_rows() -> usize {
    LINK_ROWS.len() + 2 + offers_install() as usize + crate::shortcut::IS_SUPPORTED as usize
}

impl Application {
    pub(super) fn settings_card_area(&mut self, c: &Canvas) -> Area {
        let Some(super::Card::Settings(card)) = &self.overlay.card else {
            return Area::default();
        };
        let fault = |zonetool: bool| match &card.invalid {
            Some((Control::ZonetoolField, _)) if zonetool => c.px(FAULT),
            Some((Control::PathField(_), _)) if !zonetool => c.px(FAULT),
            _ => 0.0,
        };
        let bodies = [
            c.px(ROW) * card.paths.len() as f32 + fault(false),
            c.px(SETTING) * (2 + 2 + SWITCHES.len()) as f32 + fault(true),
            c.px(SETTING) * appearance_rows(&card.draft) as f32 + backdrop_tiles_height(c),
            c.px(SETTING) * about_rows() as f32,
        ];
        let chrome = c.px(theme::CARD_HEADER)
            + c.px(30.0)
            + c.px(14.0)
            + c.px(22.0)
            + c.px(theme::BUTTON_HEIGHT)
            + c.px(theme::CARD_PADDING);
        let limit = self.window.height as f32 - c.px(theme::CARD_WINDOW_MARGIN);
        let goal = (chrome + bodies[card.section.index()]).min(limit);
        let w = c
            .px(540.0)
            .min(self.window.width as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        let h = self.eased(Control::CardArea, goal).round();
        Area::new(
            ((self.window.width as f32 - w) / 2.0).round(),
            ((self.window.height as f32 - h) / 2.0).round(),
            w,
            h,
        )
    }

    pub(super) fn draw_settings_card(&mut self, c: &mut Canvas, area: Area) {
        let content = widgets::card(c, area, "Settings");
        let Some(super::Card::Settings(card)) = self.overlay.card.take() else {
            return;
        };
        let card = *card;

        let segment = Area::new(content.x, content.y, content.w, c.px(30.0));
        let hovers = Section::ALL.map(|section| self.hover_amount(Control::Section(section)));
        let position = self.eased(
            Control::Section(Section::default()),
            card.section.index() as f32,
        );
        let parts = widgets::segmented(
            c,
            segment,
            &Section::ALL.map(Section::label),
            card.section.index(),
            position,
            &hovers,
            self.ring(Control::Section(card.section)),
        );
        let spill = c.px(24.0);
        self.section_area = Area::new(
            area.x - spill,
            segment.bottom(),
            area.w + spill * 2.0,
            area.bottom() + spill - segment.bottom(),
        );
        let setting_h = c.px(SETTING);
        let titled = |c: &mut Canvas, y: f32, label: &str, enabled: bool, first: bool| {
            if !first {
                canvas::fill_rect(
                    &mut c.pixmap,
                    content.x,
                    y.round(),
                    content.w,
                    widgets::px(c.scale, 1.0).max(1.0),
                    theme::ink(0.08),
                );
            }
            let color = if enabled {
                theme::ink(1.0)
            } else {
                theme::ink_disabled()
            };
            c.label(
                label,
                Area::new(content.x, y, content.w, setting_h),
                theme::TEXT_SIZE,
                Weight::Regular,
                color,
                Align::Left,
            );
        };
        self.regions
            .overlay
            .extend(parts.into_iter().zip(Section::ALL.map(Control::Section)));

        let mut y = segment.bottom() + c.px(14.0);
        let row_h = c.px(ROW);
        let field_h = c.px(theme::FIELD_HEIGHT);
        let label_w = c.px(LABEL);
        let invalid = card.invalid.clone();
        let field_row = |app: &mut Application,
                         c: &mut Canvas,
                         y: f32,
                         row_h: f32,
                         label: &str,
                         icon: Option<Game>,
                         control: Control,
                         edit: &TextEdit,
                         buttons: [(Control, Glyph); 2]| {
            let mut text_x = content.x;
            if let Some(game) = icon {
                let side = c.px(22.0).round();
                if let Some(image) = app.tab_icon(game, side as u32) {
                    canvas::draw_image(
                        &mut c.pixmap,
                        &image,
                        content.x,
                        (y + (row_h - side) / 2.0).round(),
                        side,
                        side,
                        1.0,
                    );
                }
                text_x += side + c.px(10.0);
            }
            let label_area = Area::new(text_x, y, content.x + label_w - text_x, row_h);
            c.label(
                label,
                label_area,
                theme::TEXT_SIZE,
                Weight::Regular,
                theme::ink(1.0),
                Align::Left,
            );
            let gap = c.px(theme::SPACING);
            let button_w = field_h + c.px(4.0);
            let field = Area::new(
                content.x + label_w,
                y + (row_h - field_h) / 2.0,
                content.w - label_w - (button_w + gap) * 2.0,
                field_h,
            );
            let bad = invalid.as_ref().is_some_and(|(c, _)| *c == control);
            widgets::field(
                c,
                field,
                FieldLook {
                    edit,
                    focused: app.focused(control),
                    hover: app.hover_amount(control),
                    enabled: true,
                    invalid: bad,
                    placeholder: if control == Control::ZonetoolField {
                        "Latest build"
                    } else {
                        ""
                    },
                    caret_on: app.caret_on(),
                },
            );
            app.regions.overlay.push((field, control));
            let mut x = field.right() + gap;
            for (button, glyph) in buttons {
                let area = Area::new(x, field.y, button_w, field_h);
                let enabled = glyph != Glyph::Open || card.open_target(button).is_ok();
                widgets::icon_button(
                    c,
                    area,
                    glyph,
                    Look {
                        focused: app.ring(button),
                        ..Look::new(app.hover_amount(button), enabled)
                    },
                );
                app.regions.overlay.push((area, button));
                x += button_w + gap;
            }
            field
        };
        let mut fault_under: Option<(Area, String)> = None;
        if card.section == Section::GameFolders {
            for (game, edit) in &card.paths {
                let control = Control::PathField(*game);
                let field = field_row(
                    self,
                    c,
                    y,
                    row_h,
                    game.label(),
                    Some(*game),
                    control,
                    edit,
                    [
                        (Control::Browse(*game), Glyph::Folder),
                        (Control::OpenPath(*game), Glyph::Open),
                    ],
                );
                if let Some((_, message)) = invalid.as_ref().filter(|(c, _)| *c == control) {
                    fault_under = Some((field, message.clone()));
                    y += c.px(FAULT);
                }
                y += row_h;
            }
        } else if card.section == Section::About {
            self.draw_about(c, content, y, &card, &titled);
        } else if card.section == Section::Appearance {
            let appearance = card.draft.appearance();
            titled(c, y, "Scheme", true, true);
            self.choice(
                c,
                content,
                y,
                &Mode::ALL.map(|mode| (mode, mode.label())),
                appearance.mode,
                Control::Scheme,
            );
            y += setting_h;
            titled(c, y, "Accent", true, false);
            let side = c.px(widgets::SWATCH);
            let step = side + c.px(theme::SPACING);
            let left = content.right() - step * Accent::ALL.len() as f32 + c.px(theme::SPACING);
            for (i, accent) in Accent::ALL.into_iter().enumerate() {
                let control = Control::Accent(accent);
                let swatch = Area::new(
                    left + step * i as f32,
                    y + ((setting_h - side) / 2.0).round(),
                    side,
                    side,
                );
                let selected = self.eased(
                    control,
                    if accent == appearance.accent {
                        1.0
                    } else {
                        0.0
                    },
                );
                widgets::swatch(
                    c,
                    swatch,
                    accent.color(),
                    selected,
                    Look {
                        focused: self.ring(control),
                        ..Look::new(self.hover_amount(control), true)
                    },
                );
                self.regions.overlay.push((swatch, control));
            }
            y += setting_h;
            titled(c, y, "Text size", true, false);
            self.choice(
                c,
                content,
                y,
                &TextSize::ALL.map(|size| (size, size.label())),
                card.draft.text_size(),
                Control::TextSize,
            );
            y += setting_h;
            titled(c, y, "", true, false);
            let animations = Control::Switch(Switch::Animations);
            let moving = card.draft.animations;
            let row = Area::new(content.x, y, content.w, setting_h);
            let on = self.toggle_amount(animations, moving);
            widgets::switch(
                c,
                row,
                "Animations",
                on,
                Look {
                    focused: self.ring(animations),
                    ..Look::new(self.hover_amount(animations), true)
                },
            );
            self.regions.overlay.push((row, animations));
            y += setting_h;
            titled(c, y, "Animation speed", moving, false);
            self.slider_row(c, content, y, &card.draft, Slider::Animation, moving);
            y += setting_h;
            titled(c, y, "", true, false);
            let folder_games = Control::Switch(Switch::FolderGamesOnly);
            let row = Area::new(content.x, y, content.w, setting_h);
            widgets::switch(
                c,
                row,
                "Only show games with a folder",
                self.toggle_amount(folder_games, card.draft.folder_games_only),
                Look {
                    focused: self.ring(folder_games),
                    ..Look::new(self.hover_amount(folder_games), true)
                },
            );
            self.regions.overlay.push((row, folder_games));
            y += setting_h;
            canvas::fill_rect(
                &mut c.pixmap,
                content.x,
                y.round(),
                content.w,
                widgets::px(c.scale, 1.0).max(1.0),
                theme::ink(0.08),
            );
            y = self.draw_backdrop_tiles(c, content, y + c.px(TILE_GAP), &card.draft);
            let shown = appearance.backdrop != Style::None;
            if shown {
                titled(c, y, "Colors", true, false);
                self.choice(
                    c,
                    content,
                    y,
                    &Colors::ALL.map(|colors| (colors, colors.label())),
                    appearance.backdrop_colors,
                    Control::BackdropColors,
                );
                y += setting_h;
                titled(c, y, "Speed", shown && card.draft.animations, false);
                self.slider_row(
                    c,
                    content,
                    y,
                    &card.draft,
                    Slider::BackdropSpeed,
                    shown && card.draft.animations,
                );
                y += setting_h;
                titled(c, y, "Brightness", shown, false);
                self.slider_row(
                    c,
                    content,
                    y,
                    &card.draft,
                    Slider::BackdropBrightness,
                    shown,
                );
            }
        } else {
            let field = field_row(
                self,
                c,
                y,
                setting_h,
                "zonetool",
                None,
                Control::ZonetoolField,
                &card.zonetool,
                [
                    (Control::ZonetoolBrowse, Glyph::Folder),
                    (Control::ZonetoolOpen, Glyph::Open),
                ],
            );
            if let Some((_, message)) = invalid
                .as_ref()
                .filter(|(c, _)| *c == Control::ZonetoolField)
            {
                fault_under = Some((field, message.clone()));
                y += c.px(FAULT);
            }
            y += setting_h;
            let (status, fault) = self.zonetool_status();
            let color = if fault {
                theme::error()
            } else {
                theme::ink_secondary()
            };
            titled(c, y, "", true, false);
            let button =
                self.about_button(c, content, y, "Check for updates", Control::ZonetoolUpdate);
            let status_w = button.x - c.px(theme::SPACING) * 2.0 - content.x;
            let fitted = c
                .text
                .fit(
                    &status,
                    c.text_size(theme::TEXT_SIZE),
                    Weight::Regular,
                    status_w,
                )
                .into_owned();
            c.label(
                &fitted,
                Area::new(content.x, y, status_w, setting_h),
                theme::TEXT_SIZE,
                Weight::Regular,
                color,
                Align::Left,
            );
            self.draw_progress(c, content.x, y + setting_h - c.px(1.0), content.w);
            y += setting_h;
            titled(c, y, "Threads", true, false);
            self.choice(
                c,
                content,
                y,
                &THREADS,
                card.draft.threads,
                Control::Threads,
            );
            y += setting_h;
            titled(c, y, "Max image size", true, false);
            self.choice(
                c,
                content,
                y,
                &IMAGE_SIZES,
                card.draft.max_image_size,
                Control::ImageSize,
            );
            y += setting_h;
            for (switch, label) in SWITCHES {
                let control = Control::Switch(switch);
                titled(c, y, "", true, false);
                let row = Area::new(content.x, y, content.w, setting_h);
                let on = self.toggle_amount(control, card.switch_on(switch));
                widgets::switch(
                    c,
                    row,
                    label,
                    on,
                    Look {
                        focused: self.ring(control),
                        ..Look::new(self.hover_amount(control), true)
                    },
                );
                self.regions.overlay.push((row, control));
                y += setting_h;
            }
        }
        if let Some((field, message)) = fault_under {
            let line = Area::new(
                field.x + c.px(2.0),
                field.bottom(),
                field.w,
                c.px(FAULT_LINE),
            );
            c.label(
                &message,
                line,
                theme::SMALL_TEXT_SIZE,
                Weight::Regular,
                theme::error(),
                Align::Left,
            );
        }

        let button_h = c.px(theme::BUTTON_HEIGHT);
        let bottom = area.bottom() - c.px(theme::CARD_PADDING) - button_h;
        let cancel_w = widgets::button_width(c, "Cancel").max(c.px(theme::CARD_BUTTON_WIDTH));
        let ok_w = widgets::button_width(c, "OK").max(c.px(theme::CARD_BUTTON_WIDTH));
        let cancel = Area::new(content.right() - cancel_w, bottom, cancel_w, button_h);
        let ok = Area::new(
            cancel.x - c.px(theme::SPACING) - ok_w,
            bottom,
            ok_w,
            button_h,
        );
        widgets::button(
            c,
            ok,
            "OK",
            Look {
                focused: self.ring(Control::CardButton(CardButton::Confirm)),
                ..Look::new(
                    self.hover_amount(Control::CardButton(CardButton::Confirm)),
                    true,
                )
            },
        );
        widgets::button(
            c,
            cancel,
            "Cancel",
            Look {
                focused: self.ring(Control::CardButton(CardButton::Cancel)),
                ..Look::new(
                    self.hover_amount(Control::CardButton(CardButton::Cancel)),
                    true,
                )
            },
        );
        self.regions
            .overlay
            .push((ok, Control::CardButton(CardButton::Confirm)));
        self.regions
            .overlay
            .push((cancel, Control::CardButton(CardButton::Cancel)));
        self.overlay.card = Some(super::Card::Settings(Box::new(card)));
    }

    fn draw_about(
        &mut self,
        c: &mut Canvas,
        content: Area,
        mut y: f32,
        card: &SettingsCard,
        titled: &dyn Fn(&mut Canvas, f32, &str, bool, bool),
    ) {
        let setting_h = c.px(SETTING);
        let height = c.px(theme::FIELD_HEIGHT);
        let gap = c.px(theme::SPACING);
        for (i, (label, links)) in LINK_ROWS.into_iter().enumerate() {
            if i == 0 {
                c.label(
                    label,
                    Area::new(content.x, y, content.w, setting_h),
                    theme::TITLE_TEXT_SIZE,
                    Weight::Bold,
                    theme::ink(1.0),
                    Align::Left,
                );
            } else {
                titled(c, y, label, true, false);
            }
            let mut x = content.right();
            for index in links.rev() {
                let control = Control::Link(index as u8);
                let w = widgets::button_width(c, LINKS[index].0).max(c.px(LINK_BUTTON_WIDTH));
                x -= w;
                let button = Area::new(x, y + ((setting_h - height) / 2.0).round(), w, height);
                widgets::button(
                    c,
                    button,
                    LINKS[index].0,
                    Look {
                        focused: self.ring(control),
                        ..Look::new(self.hover_amount(control), true)
                    },
                );
                self.regions.overlay.push((button, control));
                x -= gap;
            }
            y += setting_h;
        }
        titled(c, y, "Tutorial", true, false);
        self.about_button(c, content, y, "Start", Control::StartTour);
        y += setting_h;
        if offers_install() {
            titled(c, y, "Install as app", true, false);
            self.about_button(c, content, y, "Install", Control::InstallApp);
            y += setting_h;
        }
        titled(c, y, "Logs", true, false);
        self.about_button(c, content, y, "Open", Control::OpenLogs);
        y += setting_h;
        if crate::shortcut::IS_SUPPORTED {
            let control = Control::Switch(Switch::StartMenu);
            titled(c, y, "", true, false);
            let row = Area::new(content.x, y, content.w, setting_h);
            let on = self.toggle_amount(control, card.switch_on(Switch::StartMenu));
            widgets::switch(
                c,
                row,
                "Show in Start menu",
                on,
                Look {
                    focused: self.ring(control),
                    ..Look::new(self.hover_amount(control), true)
                },
            );
            self.regions.overlay.push((row, control));
        }
    }

    fn about_button(
        &mut self,
        c: &mut Canvas,
        content: Area,
        y: f32,
        label: &str,
        control: Control,
    ) -> Area {
        let height = c.px(theme::FIELD_HEIGHT);
        let w = widgets::button_width(c, label).max(c.px(LINK_BUTTON_WIDTH));
        let button = Area::new(
            content.right() - w,
            y + ((c.px(SETTING) - height) / 2.0).round(),
            w,
            height,
        );
        let look = Look {
            focused: self.ring(control),
            ..Look::new(self.hover_amount(control), self.enabled(control))
        };
        widgets::button(c, button, label, look);
        self.regions.overlay.push((button, control));
        button
    }

    fn slider_row(
        &mut self,
        c: &mut Canvas,
        content: Area,
        y: f32,
        draft: &crate::settings::Settings,
        slider: Slider,
        enabled: bool,
    ) {
        let control = Control::Slider(slider);
        let setting_h = c.px(SETTING);
        let value = slider.value(draft);
        let (low, high, _) = slider.range();
        let slider_w = c.px(SLIDER).min(content.w * 0.4);
        let area = Area::new(content.right() - slider_w, y, slider_w, setting_h);
        let fraction = self.eased(control, (value - low) / (high - low));
        widgets::slider(
            c,
            area,
            fraction,
            Look {
                focused: self.ring(control),
                ..Look::new(self.hover_amount(control), enabled)
            },
        );
        self.regions.overlay.push((area, control));
        let label = Area::new(area.x - c.px(60.0), y, c.px(48.0), setting_h);
        let color = if enabled {
            theme::ink_secondary()
        } else {
            theme::ink_disabled()
        };
        c.label(
            &slider.label(value),
            label,
            theme::TEXT_SIZE,
            Weight::Regular,
            color,
            Align::Right,
        );
    }

    fn draw_backdrop_tiles(
        &mut self,
        c: &mut Canvas,
        content: Area,
        y: f32,
        draft: &crate::settings::Settings,
    ) -> f32 {
        let gap = c.px(TILE_GAP);
        let columns = TILE_COLUMNS as f32;
        let tile_w = ((content.w - gap * (columns - 1.0)) / columns).floor();
        let tile_h = c.px(TILE_HEIGHT);
        let label_h = c.px(TILE_LABEL);
        let radius = c.px(theme::RADIUS);
        let selected = draft.appearance().backdrop;
        let previews = self.backdrop_previews(draft, tile_w, tile_h);
        for (index, style) in Style::ALL.into_iter().enumerate() {
            let column = (index % TILE_COLUMNS) as f32;
            let row = (index / TILE_COLUMNS) as f32;
            let x = content.x + column * (tile_w + gap);
            let top = y + row * (tile_h + label_h + gap);
            let control = Control::Backdrop(style);
            let picture = Area::new(x, top, tile_w, tile_h);
            match previews.get(index).and_then(Option::as_ref) {
                Some(image) => canvas::fill_rounded_image(
                    &mut c.pixmap,
                    image,
                    picture.x,
                    picture.y,
                    picture.w,
                    picture.h,
                    radius,
                ),
                None => canvas::fill_rounded_rect(
                    &mut c.pixmap,
                    picture.x,
                    picture.y,
                    picture.w,
                    picture.h,
                    radius,
                    theme::surface(Level::Field),
                ),
            }
            let hover = self.hover_amount(control);
            if hover > 0.0 {
                canvas::fill_rounded_rect(
                    &mut c.pixmap,
                    picture.x,
                    picture.y,
                    picture.w,
                    picture.h,
                    radius,
                    theme::ink(0.08 * hover),
                );
            }
            let lit = self.eased(control, if style == selected { 1.0 } else { 0.0 });
            let ring = if self.ring(control) {
                theme::accent()
            } else {
                theme::mix(theme::ink(0.12), theme::accent(), lit)
            };
            let stroke = c.px(1.0 + lit);
            canvas::stroke_rounded_rect(
                &mut c.pixmap,
                picture.x,
                picture.y,
                picture.w,
                picture.h,
                radius,
                stroke,
                ring,
            );
            let name = Area::new(x, picture.bottom(), tile_w, label_h);
            c.label(
                style.label(),
                name,
                theme::SMALL_TEXT_SIZE,
                if style == selected {
                    Weight::Bold
                } else {
                    Weight::Regular
                },
                if style == selected {
                    theme::ink(1.0)
                } else {
                    theme::ink_secondary()
                },
                Align::Center,
            );
            self.regions
                .overlay
                .push((Area::new(x, top, tile_w, tile_h + label_h), control));
        }
        y + backdrop_tiles_height(c) - c.px(TILE_GAP)
    }

    fn backdrop_previews(
        &mut self,
        draft: &crate::settings::Settings,
        tile_w: f32,
        tile_h: f32,
    ) -> std::rc::Rc<Vec<Option<tiny_skia::Pixmap>>> {
        let appearance = draft.appearance();
        let accent = appearance.accent.color();
        let scheme = appearance.mode.scheme(self.window.system_light);
        let tone = match scheme {
            theme::Scheme::Aurora => crate::ui::backdrop::Tone::Dark,
            theme::Scheme::Black => crate::ui::backdrop::Tone::Black,
            theme::Scheme::Plain => crate::ui::backdrop::Tone::Light,
        };
        let width = ((tile_w / PREVIEW_SHRINK).ceil() as usize).max(4);
        let height = ((tile_h / PREVIEW_SHRINK).ceil() as usize).max(4);
        let base = crate::ui::backdrop::Theme {
            style: Style::None,
            colors: appearance.backdrop_colors,
            speed: 1.0,
            brightness: appearance.backdrop_brightness,
            tone,
            accent: [accent.red(), accent.green(), accent.blue()].map(|c| c * 255.0),
        };
        let key = (base, width, height);
        if let Some((cached, previews)) = &self.backdrop_previews {
            if *cached == key {
                return previews.clone();
            }
        }
        let previews: Vec<Option<tiny_skia::Pixmap>> = Style::ALL
            .into_iter()
            .map(|style| {
                if style == Style::None {
                    return None;
                }
                let pixels = Backdrop::preview(base, style, width, height);
                tiny_skia::Pixmap::from_vec(
                    pixels,
                    tiny_skia::IntSize::from_wh(width as u32, height as u32)?,
                )
            })
            .collect();
        let previews = std::rc::Rc::new(previews);
        self.backdrop_previews = Some((key, previews.clone()));
        previews
    }

    fn choice<T: Copy + PartialEq>(
        &mut self,
        c: &mut Canvas,
        content: Area,
        y: f32,
        options: &[(T, &str)],
        selected: T,
        control: fn(T) -> Control,
    ) {
        let width = c.px(CHOICE).min(content.w * 0.6);
        let height = c.px(theme::FIELD_HEIGHT);
        let area = Area::new(
            content.right() - width,
            y + ((c.px(SETTING) - height) / 2.0).round(),
            width,
            height,
        );
        let labels: Vec<&str> = options.iter().map(|(_, label)| *label).collect();
        let controls: Vec<Control> = options.iter().map(|(option, _)| control(*option)).collect();
        let hovers: Vec<f32> = controls
            .iter()
            .map(|control| self.hover_amount(*control))
            .collect();
        let focused = controls.iter().any(|control| self.ring(*control));
        let selected = options
            .iter()
            .position(|(option, _)| *option == selected)
            .unwrap_or(0);
        let position = self.eased(controls[0], selected as f32);
        let parts = widgets::segmented(c, area, &labels, selected, position, &hovers, focused);
        self.regions.overlay.extend(parts.into_iter().zip(controls));
    }
}
