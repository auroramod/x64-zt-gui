use super::settings_card::{self, Section};
use super::theme::{Accent, Mode, TextSize};
use crate::game::Game;
use crate::settings::Threads;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Switch {
    BuildCache,
    Dds,
    StreamedImages,
    CastFiles,
    MoreMemory,
    StartMenu,
    Animations,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CardButton {
    Confirm,
    Cancel,
}

impl CardButton {
    pub const ALL: [CardButton; 2] = [CardButton::Confirm, CardButton::Cancel];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Control {
    Preferences,
    Tools,
    Tab(Game),
    TreeRow(usize),
    TreeToggle(usize),
    TreeArea,
    TreeScroll,
    SetFolder,
    Locate,
    Export,
    Target,
    GenerateCsv,
    BuildZone,
    MoveToUsermaps,
    RebuildAfterReflections,
    Reflections,
    RunMap,
    RunArguments,
    Cheats,
    Developer,
    Splitter,
    Stop,
    ClearLog,
    Infos,
    Warnings,
    Errors,
    FindField,
    FindClose,
    LogArea,
    LogScroll,
    LogHorizontal,
    NewLines,
    MenuItem(usize),
    MenuArea,
    CardButton(CardButton),
    CardArea,
    Scrim,
    Section(Section),
    Link(u8),
    OpenLogs,
    PathField(Game),
    Browse(Game),
    OpenPath(Game),
    ZonetoolField,
    ZonetoolBrowse,
    ZonetoolOpen,
    Threads(Threads),
    Scheme(Mode),
    Accent(Accent),
    TextSize(TextSize),
    Switch(Switch),
    Speed,
    SetupDownload,
    SetupZonetool,
    SetupFolder(Game),
    PromptField,
    AssetField,
    References,
    AssetHit(usize),
    AllKinds,
    AssetKind(usize),
    MoreKinds,
    AssetScroll,
    AssetDownload,
    AssetPick,
    AssetOpen,
}

impl Control {
    pub fn is_field(self) -> bool {
        matches!(
            self,
            Control::RunArguments
                | Control::FindField
                | Control::PathField(_)
                | Control::ZonetoolField
                | Control::PromptField
                | Control::AssetField
        )
    }

    pub fn hint(self) -> Option<&'static str> {
        match self {
            Control::Browse(_) => Some("Select folder"),
            Control::OpenPath(_) => Some("Open folder"),
            Control::ZonetoolBrowse | Control::SetupZonetool => Some("Select zonetool.exe"),
            Control::SetupFolder(_) => Some("Select folder"),
            Control::ZonetoolOpen => Some("Show in folder"),
            Control::AssetPick => Some("Select asset listing folder"),
            Control::AssetOpen => Some("Open folder"),
            Control::Link(index) => settings_card::LINKS
                .get(index as usize)
                .map(|(_, url)| *url),
            Control::OpenLogs => Some("Open log folder"),
            _ => None,
        }
    }

    pub fn focusable(self) -> bool {
        !matches!(
            self,
            Control::TreeRow(_)
                | Control::TreeToggle(_)
                | Control::TreeScroll
                | Control::Splitter
                | Control::LogScroll
                | Control::LogHorizontal
                | Control::MenuItem(_)
                | Control::MenuArea
                | Control::CardArea
                | Control::Scrim
                | Control::NewLines
                | Control::AssetHit(_)
                | Control::AssetScroll
        )
    }
}
