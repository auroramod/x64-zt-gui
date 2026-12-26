use super::widgets::Tween;
use super::{AppEvent, Application, Card, Control, theme};
use crate::actions;
use crate::game::Game;
use crate::log::{Kind, Line};
use crate::release::{self, Progress, Update};
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::widgets::{self, Area, Canvas, Look, Tone};
use crate::{install, zonetool};
use std::path::PathBuf;
use std::sync::Arc;

const INSTALL_WIDTH: f32 = 400.0;
const TOUR_WIDTH: f32 = 340.0;
const LINE: f32 = 20.0;
const TEXT_RISE: f32 = 8.0;
const TEXT_GAP: f32 = 16.0;
const TOUR_GAP: f32 = 12.0;
const TOUR_PAD: f32 = 4.0;
const TOUR_COUNT_WIDTH: f32 = 60.0;

struct Stop {
    title: &'static str,
    text: &'static str,
}

const STOPS: [Stop; 7] = [
    Stop {
        title: "Select a game",
        text: "Use the scrollbar or mouse wheel to see every game tab you can select.",
    },
    Stop {
        title: "Select a zone",
        text: "A zone (\"Fast File\") is what the game's assets are stored in. You can also see usermaps you have installed.",
    },
    Stop {
        title: "Dump or convert",
        text: "Export dumps a zone to files, or converts it to the game you pick. Auto Convert also moves it there and builds it.",
    },
    Stop {
        title: "Build a zone",
        text: "Select a .csv in zone_source to use these options. Build Zone turns it back into a Fast File zone.",
    },
    Stop {
        title: "Compile reflections",
        text: "Makes shiny things in your map mirror what is around them. The game opens, takes the pictures, then closes.",
    },
    Stop {
        title: "Follow the run",
        text: "Steps, warnings and errors show here.",
    },
    Stop {
        title: "Find the rest",
        text: "Tools finds assets and dumps maps. Right-click a file to edit, copy or delete it.",
    },
];

pub const TOUR_STOPS: usize = STOPS.len();

impl Application {
    pub(super) fn start_up(&mut self) {
        if install::should_offer(&self.settings) {
            self.open_card(Card::Install);
        } else {
            self.begin();
        }
    }

    pub(super) fn begin(&mut self) {
        if std::mem::replace(&mut self.begun, true) {
            return;
        }
        let welcomed = self.welcomed();
        let missing_steam_game = Game::available()
            .any(|game| game.info().steam_folder.is_some() && self.settings.path(game).is_empty());
        if !welcomed || missing_steam_game {
            self.discover();
        }
        let base = self.folder.clone();
        std::thread::spawn(move || release::remove_old_builds(&base));
        if self.updates_itself() && release::is_due(&self.folder) {
            self.start_update();
        }
        if !welcomed || self.exe.is_none() {
            self.show_card(Card::Setup);
        }
    }

    pub(super) fn welcomed(&self) -> bool {
        self.settings.welcomed != Some(false)
    }

    pub(super) fn finish_welcome(&mut self) {
        if self.welcomed() {
            return;
        }
        self.settings.welcomed = Some(true);
        self.save();
    }

    pub(super) fn show_card(&mut self, card: Card) {
        if self.overlay.card.is_none() {
            return self.open_card(card);
        }
        self.cross_fade(self.whole_window());
        self.open_card(card);
        self.overlay.card_fade = Tween::settled(1.0);
    }

    fn whole_window(&self) -> Area {
        Area::new(
            0.0,
            0.0,
            self.window.width as f32,
            self.window.height as f32,
        )
    }

    pub(super) fn shows_download(&self) -> bool {
        self.downloads.zonetool.is_some()
            && matches!(self.overlay.card, Some(Card::Setup | Card::Settings(_)))
    }

    fn has_own_zonetool(&self) -> bool {
        let configured = self.settings.zonetool_path.trim();
        !configured.is_empty() && !release::is_legacy_download(&self.folder, configured)
    }

    fn updates_itself(&self) -> bool {
        if self.has_own_zonetool() {
            return false;
        }
        let managed = release::installed(&self.folder).is_some();
        let legacy = !self.settings.zonetool_path.trim().is_empty();
        if managed || legacy {
            self.settings.update_zonetool
        } else {
            !self.welcomed() || self.exe.is_none()
        }
    }

    pub(super) fn start_update(&mut self) {
        if self.downloads.zonetool.is_some() {
            return;
        }
        let progress = Arc::new(Progress::default());
        self.downloads.zonetool = Some(progress.clone());
        self.downloads.zonetool_fault = None;
        self.downloads.up_to_date = false;
        let base = self.folder.clone();
        self.worker(move || AppEvent::Zonetool(release::update(&base, &progress)));
        self.request_redraw();
    }

    pub(super) fn choose_download(&mut self) {
        self.settings.zonetool_path.clear();
        self.save();
        self.locate_zonetool();
        self.start_update();
    }

    pub(super) fn cancel_update(&mut self) {
        if let Some(progress) = &self.downloads.zonetool {
            progress.cancel();
        }
    }

    pub(super) fn locate_zonetool(&mut self) {
        self.exe = zonetool::locate(&self.settings, &self.folder);
        self.build = release::installed(&self.folder);
    }

    pub(super) fn updated(&mut self, result: Result<Update, String>) {
        let cancelled = self
            .downloads
            .zonetool
            .take()
            .is_some_and(|progress| progress.is_cancelled());
        let had_zonetool = self.exe.is_some();
        match result {
            Err(_) if cancelled => {}
            Err(reason) => self.downloads.zonetool_fault = Some(reason),
            Ok(update) => {
                let configured = self.settings.zonetool_path.trim().to_string();
                let fresh = matches!(update, Update::Installed(_));
                if fresh && release::is_legacy_path(&self.folder, &configured) {
                    self.settings.zonetool_path.clear();
                    self.save();
                    if let Some(Card::Settings(card)) = self.overlay.card.as_mut() {
                        card.zonetool.set(String::new());
                    }
                }
                self.locate_zonetool();
                match update {
                    Update::Current => self.downloads.up_to_date = true,
                    Update::Installed(build) if had_zonetool && !self.has_own_zonetool() => {
                        let text = format!("x64-zt updated, built {}", build.label());
                        self.log.push(Line::new(Kind::Plain, text));
                    }
                    Update::Installed(_) => {}
                }
            }
        }
        if !had_zonetool && self.exe.is_some() {
            self.tree.info = self.compute_info();
            self.tree.casc.clear();
            self.refresh_tree(self.tab);
        }
        self.request_redraw();
    }

    pub(super) fn install_app(&mut self) {
        if self.downloads.installing {
            return;
        }
        self.downloads.installing = true;
        self.downloads.install_fault = None;
        let mut settings = self.settings.clone();
        settings.run_arguments = self.run_arguments.text.clone();
        let folder = self.folder.clone();
        self.worker(move || AppEvent::Installed(install::install(&settings, &folder)));
        self.request_redraw();
    }

    pub(super) fn app_installed(&mut self, result: Result<PathBuf, String>) -> bool {
        self.downloads.installing = false;
        self.request_redraw();
        match result.and_then(|executable| install::launch(&executable)) {
            Ok(()) => true,
            Err(reason) => {
                self.downloads.install_fault = Some(reason);
                false
            }
        }
    }

    pub(super) fn never_install(&mut self) {
        self.settings.offer_install = false;
        self.save();
        self.close_card();
    }

    pub(super) fn install_card_area(&self, c: &Canvas) -> Area {
        let w = c
            .px(INSTALL_WIDTH)
            .min(self.window.width as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        let h = c.px(theme::CARD_HEADER) - c.px(TEXT_RISE)
            + c.px(LINE) * 2.0
            + c.px(TEXT_GAP)
            + c.px(theme::BUTTON_HEIGHT)
            + c.px(theme::CARD_PADDING);
        Area::new(
            ((self.window.width as f32 - w) / 2.0).round(),
            ((self.window.height as f32 - h) / 2.0 - c.px(20.0)).round(),
            w,
            h,
        )
    }

    pub(super) fn draw_install_card(&mut self, c: &mut Canvas, area: Area) {
        let replaces = install::exists();
        let title = if replaces {
            "Replace installed app?"
        } else {
            "Install as app?"
        };
        let content = widgets::card(c, area, title);
        let lines: [&str; 2] = match &self.downloads.install_fault {
            Some(fault) => [fault, ""],
            None if replaces => ["This copy takes its place.", "Settings stay as they are."],
            None => install::BENEFIT,
        };
        let color = if self.downloads.install_fault.is_some() {
            theme::error()
        } else {
            theme::ink(1.0)
        };
        self.text_lines(c, content, &lines, color);
        let confirm = match (self.downloads.installing, replaces) {
            (true, _) => "Installing",
            (false, true) => "Replace",
            (false, false) => "Install",
        };
        self.card_buttons(
            c,
            area,
            content,
            &[
                (confirm, Control::CardButton(super::CardButton::Confirm)),
                ("Not now", Control::CardButton(super::CardButton::Cancel)),
            ],
            Some(("Never ask again", Control::NeverInstall)),
        );
    }

    fn text_lines(&self, c: &mut Canvas, content: Area, lines: &[&str], color: tiny_skia::Color) {
        let line_h = c.px(LINE);
        let size = c.text_size(theme::TEXT_SIZE);
        for (index, line) in lines.iter().enumerate() {
            let fitted = c
                .text
                .fit(line, size, Weight::Regular, content.w)
                .into_owned();
            c.label(
                &fitted,
                Area::new(
                    content.x,
                    content.y - c.px(TEXT_RISE) + line_h * index as f32,
                    content.w,
                    line_h,
                ),
                theme::TEXT_SIZE,
                Weight::Regular,
                color,
                Align::Left,
            );
        }
    }

    pub(super) fn card_buttons(
        &mut self,
        c: &mut Canvas,
        area: Area,
        content: Area,
        choices: &[(&str, Control)],
        refusal: Option<(&str, Control)>,
    ) {
        let button_h = c.px(theme::BUTTON_HEIGHT);
        let top = area.bottom() - c.px(theme::CARD_PADDING) - button_h;
        let width_of =
            |c: &Canvas, label| widgets::button_width(c, label).max(c.px(theme::CARD_BUTTON_WIDTH));
        let mut x = content.x;
        for (index, (label, control)) in choices.iter().enumerate() {
            let tone = if index == 0 {
                Tone::Primary
            } else {
                Tone::Plain
            };
            let width = width_of(c, label);
            let place = Area::new(x, top, width, button_h);
            self.card_action(c, place, label, *control, tone);
            x += width + c.px(theme::SPACING);
        }
        if let Some((label, control)) = refusal {
            let width = width_of(c, label);
            let place = Area::new(content.right() - width, top, width, button_h);
            self.card_action(c, place, label, control, Tone::Danger);
        }
    }

    fn card_action(
        &mut self,
        c: &mut Canvas,
        area: Area,
        label: &str,
        control: Control,
        tone: Tone,
    ) {
        let look = Look {
            tone,
            focused: self.ring(control),
            ..Look::new(self.hover_amount(control), self.enabled(control))
        };
        widgets::button(c, area, label, look);
        self.regions.overlay.push((area, control));
    }

    fn shows_every_step(game: Game) -> bool {
        game.info().builds_zones && actions::client::for_game(game).is_some()
    }

    pub(super) fn start_tour(&mut self) {
        if matches!(self.overlay.card, Some(Card::Settings(_))) {
            self.apply_appearance(self.settings.appearance());
        }
        self.close_menu();
        let from = self.tab;
        if !Self::shows_every_step(from) {
            let game = Game::available()
                .filter(|game| Self::shows_every_step(*game))
                .find(|game| self.folder_set(*game).is_ok())
                .unwrap_or(Game::H1);
            self.switch_tab(game);
        }
        self.motion
            .eases
            .retain(|(control, _)| !matches!(control, Control::TourSpot(_)));
        self.show_card(Card::Tour { stop: 0, from });
    }

    pub(super) fn finish_setup(&mut self) {
        if self.welcomed() {
            return self.close_card();
        }
        self.leave_empty_tab();
        self.start_tour();
    }

    pub(super) fn leave_empty_tab(&mut self) {
        if self.folder_set(self.tab).is_ok() {
            return;
        }
        let ready = Game::available().find(|game| self.folder_set(*game).is_ok());
        if let Some(game) = ready {
            self.switch_tab(game);
        }
    }

    pub(super) fn step_tour(&mut self, back: bool) {
        let Some(Card::Tour { stop, .. }) = self.overlay.card.as_mut() else {
            return;
        };
        match (back, *stop) {
            (true, at) => *stop = at.saturating_sub(1),
            (false, at) if at + 1 < TOUR_STOPS => *stop = at + 1,
            _ => return self.close_card(),
        }
        self.request_redraw();
    }

    fn tour_target(&self, stop: usize) -> Area {
        let around = |controls: &[Control]| {
            controls
                .iter()
                .filter_map(|control| self.area_of(*control))
                .reduce(|a, b| {
                    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                    Area::new(
                        x,
                        y,
                        a.right().max(b.right()) - x,
                        a.bottom().max(b.bottom()) - y,
                    )
                })
                .unwrap_or_default()
        };
        match stop {
            0 => {
                let tabs = self.layout.tabs;
                Area::new(tabs.x, tabs.y, tabs.w, tabs.h - self.px(TOUR_PAD))
            }
            1 => {
                let tree = self.layout.tree;
                let pad = self.px(TOUR_PAD);
                Area::new(tree.x, tree.y + pad, tree.w, tree.h - pad)
            }
            2 => around(&[Control::Export, Control::Target, Control::AutoConvert]),
            3 => around(&[Control::BuildZone, Control::MoveToUsermaps]),
            4 => around(&[Control::RebuildAfterReflections, Control::Reflections]).intersect(
                &Area::new(
                    0.0,
                    0.0,
                    self.window.width as f32,
                    self.layout.status.y - self.px(TOUR_PAD),
                ),
            ),
            5 => {
                let (status, log) = (self.layout.status, self.layout.log);
                Area::new(log.x, status.y, log.w, log.bottom() - status.y)
            }
            _ => around(&[Control::Tools]),
        }
    }

    pub(super) fn draw_tour(&mut self, c: &mut Canvas) {
        let Some(Card::Tour { stop, .. }) = self.overlay.card else {
            return;
        };
        let bounds = self.whole_window();
        let Stop { title, text } = &STOPS[stop];
        let pad = c.px(TOUR_PAD);
        let target = self.tour_target(stop);
        let goal = Area::new(
            target.x - pad,
            target.y - pad,
            target.w + pad * 2.0,
            target.h + pad * 2.0,
        )
        .intersect(&bounds.inset(c.px(2.0)));
        let spot = self.glide(0, goal);

        let hole = c.snapshot(spot);
        canvas::darken(&mut c.pixmap, theme::scrim());
        let radius = c.px(theme::RADIUS + TOUR_PAD);
        if let Some(hole) = &hole {
            c.restore_rounded(hole, radius);
        }
        let line = c.px(1.0).round().max(1.0);
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            spot.x,
            spot.y,
            spot.w,
            spot.h,
            radius,
            line,
            theme::pure_white(),
        );
        self.regions.overlay.push((bounds, Control::Scrim));

        let margin = c.px(theme::MARGIN);
        let gap = c.px(TOUR_GAP);
        let inset = c.px(theme::CARD_PADDING) * 2.0;
        let text_w = c.measure(text, theme::TEXT_SIZE, Weight::Regular).ceil();
        let w = (text_w + inset)
            .max(c.px(TOUR_WIDTH))
            .min(bounds.w - margin * 2.0);
        let lines = widgets::wrapped(c, text, theme::TEXT_SIZE, w - inset);
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let h = c.px(theme::CARD_HEADER) - c.px(TEXT_RISE)
            + c.px(LINE) * lines.len() as f32
            + c.px(TEXT_GAP)
            + c.px(theme::BUTTON_HEIGHT)
            + c.px(theme::CARD_PADDING);
        let x = (goal.x + goal.w / 2.0 - w / 2.0)
            .min(bounds.w - margin - w)
            .max(margin);
        let y = if goal.bottom() + gap + h <= bounds.h - margin {
            goal.bottom() + gap
        } else {
            (goal.y - gap - h).max(margin)
        };
        let place = self.glide(1, Area::new(x, y, w, h));
        let area = Area::new(place.x, place.y, w, h);
        self.regions.overlay.push((area, Control::CardArea));
        let content = widgets::card(c, area, title);
        c.label(
            &format!("{} of {TOUR_STOPS}", stop + 1),
            Area::new(
                content.right() - c.px(TOUR_COUNT_WIDTH),
                area.y + c.px(10.0),
                c.px(TOUR_COUNT_WIDTH),
                c.px(30.0),
            ),
            theme::SMALL_TEXT_SIZE,
            Weight::Regular,
            theme::ink_secondary(),
            Align::Right,
        );
        self.text_lines(c, content, &lines, theme::ink(1.0));
        let next = Control::CardButton(super::CardButton::Confirm);
        let skip = ("Skip", Control::CardButton(super::CardButton::Cancel));
        let back = ("Back", Control::TourBack);
        if stop + 1 == TOUR_STOPS {
            self.card_buttons(c, area, content, &[("Done", next), back], None);
        } else if stop == 0 {
            self.card_buttons(c, area, content, &[("Next", next)], Some(skip));
        } else {
            self.card_buttons(c, area, content, &[("Next", next), back], Some(skip));
        }
    }

    fn glide(&mut self, group: u8, goal: Area) -> Area {
        let mut at = |part: u8, value: f32| {
            self.eased(Control::TourSpot(group * 4 + part), value)
                .round()
        };
        let (x, y) = (at(0, goal.x), at(1, goal.y));
        let (right, bottom) = (at(2, goal.right()), at(3, goal.bottom()));
        Area::new(x, y, right - x, bottom - y)
    }
}
