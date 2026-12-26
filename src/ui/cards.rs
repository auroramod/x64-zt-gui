use super::settings_card::SettingsCard;
use super::widgets::Tween;
use super::{AppEvent, Application, Card, CardButton, Control, Pick, SelectionInfo, theme};
use crate::actions;
use crate::actions::Environment;
use crate::game::Game;
use std::path::PathBuf;
use std::time::Instant;

impl Application {
    pub fn open_card(&mut self, card: Card) {
        self.close_menu();
        self.overlay.card = Some(card);
        self.overlay.card_closing = false;
        self.overlay.card_fade = Tween::settled(0.0);
        self.overlay.card_fade.toward(1.0, theme::CARD_IN);
        self.input.focus = None;
        self.input.focus_visible = false;
        self.request_redraw();
    }

    pub(super) fn close_card(&mut self) {
        if self.overlay.card.is_none() || self.overlay.card_closing {
            return;
        }
        if self.asks_before_closing() {
            return;
        }
        if matches!(self.overlay.card, Some(Card::Settings(_))) {
            self.apply_appearance(self.settings.appearance());
        }
        let install = matches!(self.overlay.card, Some(Card::Install));
        let tour_from = match self.overlay.card {
            Some(Card::Tour { from, .. }) => Some(from),
            _ => None,
        };
        if tour_from.is_some() || matches!(self.overlay.card, Some(Card::Setup)) {
            self.finish_welcome();
        }
        if let Some(from) = tour_from {
            self.switch_tab(from);
        }
        if install && !self.begun {
            return self.leave_install_card();
        }
        self.start_closing();
    }

    fn leave_install_card(&mut self) {
        self.begin();
        if matches!(self.overlay.card, Some(Card::Install)) {
            self.start_closing();
        }
    }

    fn start_closing(&mut self) {
        self.overlay.card_closing = true;
        self.overlay.card_fade.toward(0.0, theme::CARD_OUT);
        self.input.focus = None;
        self.request_redraw();
    }

    pub(super) fn card_button(&mut self, button: CardButton) {
        let Some(card) = self.overlay.card.as_mut() else {
            return;
        };
        if button == CardButton::Cancel {
            if matches!(card, Card::Setup) {
                self.leave_empty_tab();
            }
            return self.close_card();
        }
        match card {
            Card::Settings(_) => self.apply_settings(),
            Card::Message { .. } | Card::Editor(_) => self.close_card(),
            Card::Setup => self.finish_setup(),
            Card::Install => self.install_app(),
            Card::Tour { .. } => self.step_tour(false),
            Card::Assets(_) => self.show_asset_zone(),
            Card::Prompt { edit, purpose, .. } => {
                let zone = edit.text.trim().to_string();
                let purpose = *purpose;
                if zone.is_empty() {
                    return;
                }
                self.close_card();
                self.run_tool(purpose, zone);
            }
            Card::Delete { path, .. } => {
                let path = path.clone();
                self.close_card();
                if std::fs::remove_file(&path).is_err() {
                    return self.open_card(Card::Message {
                        title: "Delete Failed".into(),
                        text: "Failed to delete the file.".into(),
                    });
                }
                self.tree.selected = None;
                self.tree.info = SelectionInfo::default();
                self.refresh_tree(self.tab);
            }
            Card::Transient(plan) => {
                if !plan.is_ready() {
                    return;
                }
                let plan = plan.clone();
                self.close_card();
                self.build_transient(plan);
            }
            Card::Cache { items, .. } => {
                let items: Vec<PathBuf> = items.iter().map(|item| item.path.clone()).collect();
                self.close_card();
                let environment = self.environment().unwrap_or_else(|| Environment {
                    exe: PathBuf::new(),
                    log_folder: Some(self.folder.clone()),
                });
                let job = actions::clear_cache(&self.settings, &environment, items);
                self.start_job(Ok(job));
            }
        }
    }

    pub(super) fn pick(&mut self, pick: Pick) {
        if self.picking {
            return;
        }
        self.picking = true;
        let start = match pick {
            Pick::GameFolder(game) | Pick::SettingsFolder(game) => self.settings.game_folder(game),
            _ => None,
        };
        self.worker(move || {
            let path = match pick {
                Pick::GameFolder(game) | Pick::SettingsFolder(game) => {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title(format!("Select {} Directory", game.info().title));
                    if let Some(start) = start {
                        dialog = dialog.set_directory(start);
                    }
                    dialog.pick_folder()
                }
                Pick::AssetListing(game) => rfd::FileDialog::new()
                    .set_title(format!("Select {} Asset Listing", game.info().title))
                    .pick_folder(),
                Pick::Zonetool | Pick::SettingsZonetool => rfd::FileDialog::new()
                    .set_title("Select zonetool.exe")
                    .add_filter("zonetool", &["exe"])
                    .pick_file(),
            };
            AppEvent::Picked(pick, path)
        });
    }

    pub(super) fn picked(&mut self, pick: Pick, path: Option<PathBuf>) {
        self.picking = false;
        self.picked_at = Some(Instant::now());
        let Some(path) = path else { return };
        let text = crate::platform::path_text(&path);
        match pick {
            Pick::GameFolder(game) => {
                self.settings.set_path(game, text);
                self.save();
                self.tree.loaded.retain(|(g, _)| *g != game);
                self.reshow();
                self.refresh_tree(game);
                self.locate_zonetool();
            }
            Pick::Zonetool => {
                self.cancel_update();
                self.downloads.zonetool_fault = None;
                self.settings.zonetool_path = text;
                self.save();
                self.locate_zonetool();
            }
            Pick::SettingsFolder(game) => {
                if let Some(Card::Settings(card)) = self.overlay.card.as_mut() {
                    card.set_path(game, text);
                }
            }
            Pick::SettingsZonetool => {
                if let Some(Card::Settings(card)) = self.overlay.card.as_mut() {
                    card.zonetool.set(text);
                    card.invalid = None;
                }
            }
            Pick::AssetListing(game) => self.listing_picked(game, path),
        }
        self.request_redraw();
    }

    pub(super) fn open_settings(&mut self) {
        self.motion
            .eases
            .retain(|(control, _)| matches!(control, Control::Tab(_)));
        let card = SettingsCard::new(&self.settings);
        self.open_card(Card::Settings(Box::new(card)));
    }

    pub(super) fn apply_settings(&mut self) {
        let Some(Card::Settings(card)) = self.overlay.card.as_mut() else {
            return;
        };
        if let Err(invalid) = card.validate() {
            card.invalid = Some(invalid);
            return self.request_redraw();
        }
        let draft = card.finish();
        let shortcut = (card.start_menu != card.original_start_menu).then_some(card.start_menu);
        let old = std::mem::replace(&mut self.settings, draft);
        self.close_card();
        self.save();
        self.locate_zonetool();
        let refilter = old.hide_transient_zones != self.settings.hide_transient_zones;
        for game in Game::available() {
            if refilter || old.path(game) != self.settings.path(game) {
                self.tree.loaded.retain(|(g, _)| *g != game);
                self.reshow();
                self.refresh_tree(game);
            }
        }
        self.tree.info = self.compute_info();
        if let Some(on) = shortcut {
            if let Err(message) = crate::shortcut::set_present(on) {
                self.open_card(Card::Message {
                    title: "Start Menu".into(),
                    text: message,
                });
            }
        }
    }
}
