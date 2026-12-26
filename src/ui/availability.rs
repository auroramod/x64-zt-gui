use super::backdrop::Style;
use super::{Application, Card, CardButton, Control, Slider};
use crate::actions;
use crate::game::Game;
use crate::log::Filter;
use crate::tree::NodeKind;

impl Application {
    pub(super) fn folder_set(&self, game: Game) -> Result<(), String> {
        if self.settings.game_folder(game).is_some() {
            Ok(())
        } else {
            Err(format!("Set the {} folder in Settings", game.label()))
        }
    }

    pub fn allowed(&self, control: Control) -> Result<(), String> {
        let game = self.tab;
        let info = game.info();
        let idle = || {
            if self.run.is_some() {
                Err("A run is active".to_string())
            } else {
                Ok(())
            }
        };
        let zonetool = || {
            if self.exe.is_some() {
                Ok(())
            } else {
                Err(self.zonetool_missing().to_string())
            }
        };
        let kind = self.tree.info.kind;
        if matches!(self.overlay.card, Some(Card::Assets(_)))
            && matches!(
                control,
                Control::CardButton(CardButton::Confirm)
                    | Control::AssetDownload
                    | Control::AssetOpen
            )
        {
            return self.listing_allowed(control);
        }
        match control {
            Control::Export => {
                idle()?;
                self.folder_set(game)?;
                zonetool()?;
                if kind == Some(NodeKind::Source) {
                    return Err("Select a zone, not a CSV".into());
                }
                if self.target != game {
                    self.folder_set(self.target)?;
                }
                if let Some(relay) = game
                    .relay(self.target)
                    .filter(|_| self.settings.auto_convert || game.requires_relay(self.target))
                {
                    self.folder_set(relay)?;
                }
                Ok(())
            }
            Control::SetupDownload if self.downloads.zonetool.is_some() => {
                Err("Downloading".into())
            }
            Control::ZonetoolUpdate => match &self.overlay.card {
                _ if self.downloads.zonetool.is_some() => Err("Downloading".into()),
                Some(Card::Settings(card)) if !card.zonetool.text.trim().is_empty() => {
                    Err("Clear the zonetool path first".into())
                }
                _ => Ok(()),
            },
            Control::CardButton(_) | Control::NeverInstall
                if self.downloads.installing
                    && matches!(self.overlay.card, Some(Card::Install)) =>
            {
                Err("Installing".into())
            }
            Control::Slider(slider) => match &self.overlay.card {
                Some(Card::Settings(card))
                    if !card.draft.animations
                        && matches!(slider, Slider::Animation | Slider::BackdropSpeed) =>
                {
                    Err("Animations are off".into())
                }
                Some(Card::Settings(card))
                    if slider != Slider::Animation
                        && card.draft.appearance().backdrop == Style::None =>
                {
                    Err("No backdrop".into())
                }
                _ => Ok(()),
            },
            Control::Target | Control::GenerateCsv | Control::AutoConvert => {
                idle()?;
                self.folder_set(game)?;
                if kind == Some(NodeKind::Source) {
                    return Err("Select a zone, not a CSV".into());
                }
                if control == Control::AutoConvert && self.target == game {
                    return Err("Pick a game to convert to".into());
                }
                Ok(())
            }
            Control::BuildZone => {
                idle()?;
                if !info.builds_zones {
                    return Err(format!("{} zones cannot be built", info.label));
                }
                self.folder_set(game)?;
                zonetool()?;
                if kind != Some(NodeKind::Source) {
                    return Err("Select a zone_source CSV".into());
                }
                Ok(())
            }
            Control::UsermapPreview => {
                idle()?;
                if !self.settings.move_to_usermaps {
                    return Err("Move to Usermaps is off".into());
                }
                if !self.tree.info.is_map {
                    return Err("Select a map CSV".into());
                }
                Ok(())
            }
            Control::MoveToUsermaps => {
                idle()?;
                if !(self.tree.info.is_map || self.tree.info.is_map_load) {
                    return Err("Select a map CSV".into());
                }
                Ok(())
            }
            Control::Reflections | Control::RunMap => {
                idle()?;
                self.folder_set(game)?;
                if !self.tree.info.is_map {
                    return Err("Select a map".into());
                }
                if !self.tree.info.built {
                    return Err("Build the zone first".into());
                }
                if !self.tree.info.client {
                    let executable = actions::client::for_game(game)
                        .map_or("Mod client", |client| client.executable);
                    return Err(format!("{executable} not found"));
                }
                Ok(())
            }
            Control::OpenPath(_) | Control::ZonetoolOpen => match &self.overlay.card {
                Some(Card::Settings(card)) => card.open_target(control).map(|_| ()),
                _ => Ok(()),
            },
            Control::RunArguments | Control::Cheats | Control::Developer => {
                idle()?;
                if !self.tree.info.is_map {
                    return Err("Select a map".into());
                }
                Ok(())
            }
            Control::Tools => Ok(()),
            Control::Infos | Control::Warnings | Control::Errors => {
                let (filter, plural) = match control {
                    Control::Infos => (Filter::Info, "info lines"),
                    Control::Warnings => (Filter::Warning, "warnings"),
                    _ => (Filter::Error, "errors"),
                };
                if self.log.count(filter) == 0 {
                    return Err(format!("No {plural}"));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    pub(super) fn zonetool_missing(&self) -> &'static str {
        if self.downloads.zonetool.is_some() {
            "Downloading x64-zt"
        } else {
            crate::zonetool::NOT_FOUND
        }
    }

    pub fn enabled(&self, control: Control) -> bool {
        self.allowed(control).is_ok()
    }

    pub(super) fn field_enabled(&self, control: Control) -> bool {
        control != Control::RunArguments || self.enabled(control)
    }
}
