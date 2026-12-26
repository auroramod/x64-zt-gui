use super::backdrop::{Colors, Style};
use super::settings_card::{self, Section};
use super::theme::{self, Accent, Mode, TextSize};
use crate::game::Game;
use crate::settings::{self, Settings};
use crate::settings::{ImageSize, Threads};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Switch {
    BuildCache,
    Dds,
    StreamedImages,
    CastFiles,
    MoreMemory,
    StartMenu,
    Animations,
    FolderGamesOnly,
    HideTransient,
    UpdateZonetool,
}

impl Switch {
    fn hint(self) -> Option<&'static str> {
        match self {
            Switch::BuildCache => Some("Makes repeat builds faster"),
            Switch::Dds => Some("Also dumps images as .dds"),
            Switch::StreamedImages => Some("Also dumps full size images"),
            Switch::CastFiles => Some("Models for Blender and Maya"),
            Switch::MoreMemory => Some("For builds that run out of memory"),
            Switch::HideTransient => Some("Hides small map part zones"),
            Switch::UpdateZonetool => Some("Checks when the app opens"),
            Switch::StartMenu | Switch::Animations | Switch::FolderGamesOnly => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Slider {
    Animation,
    BackdropSpeed,
    BackdropBrightness,
}

impl Slider {
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Slider::Animation => (theme::SPEED_MIN, theme::SPEED_MAX, theme::SPEED_STEP),
            Slider::BackdropSpeed => settings::BACKDROP_SPEED,
            Slider::BackdropBrightness => settings::BACKDROP_BRIGHTNESS,
        }
    }

    pub fn value(self, settings: &Settings) -> f32 {
        let appearance = settings.appearance();
        match self {
            Slider::Animation => settings.animation_speed(),
            Slider::BackdropSpeed => appearance.backdrop_speed,
            Slider::BackdropBrightness => appearance.backdrop_brightness,
        }
    }

    pub fn set(self, settings: &mut Settings, value: f32) {
        let (low, high, step) = self.range();
        let value = ((value / step).round() * step).clamp(low, high);
        match self {
            Slider::Animation => settings.animation_speed = value,
            Slider::BackdropSpeed => settings.backdrop_speed = value,
            Slider::BackdropBrightness => settings.backdrop_brightness = value,
        }
    }

    pub fn label(self, value: f32) -> String {
        match self {
            Slider::BackdropBrightness => format!("{}%", (value * 100.0).round()),
            _ => theme::speed_label(value),
        }
    }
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
pub enum EditorButton {
    Save,
    Close,
    Discard,
    SaveAndClose,
    Keep,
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
    TabScroll,
    SetFolder,
    Locate,
    Export,
    Target,
    GenerateCsv,
    AutoConvert,
    BuildZone,
    MoveToUsermaps,
    UsermapPreview,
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
    ImageSize(ImageSize),
    Scheme(Mode),
    Accent(Accent),
    TextSize(TextSize),
    Switch(Switch),
    Slider(Slider),
    Backdrop(Style),
    BackdropColors(Colors),
    SetupDownload,
    SetupZonetool,
    SetupFolder(Game),
    NeverInstall,
    TourBack,
    TourSpot(u8),
    StartTour,
    InstallApp,
    ZonetoolUpdate,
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
    EditorText,
    EditorScroll,
    EditorSideways,
    EditorButton(EditorButton),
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

    pub fn takes_text(self) -> bool {
        self.is_field() || self == Control::EditorText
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
            Control::Export => Some("Dumps or converts the zone"),
            Control::GenerateCsv => Some("Needed to build maps"),
            Control::AutoConvert => Some("Converts and builds in one go"),
            Control::BuildZone => Some("Makes a zone from the .csv"),
            Control::MoveToUsermaps => Some("Puts the map in usermaps"),
            Control::UsermapPreview => Some("Adds loading screen and preview"),
            Control::RebuildAfterReflections => Some("Builds again so reflections show"),
            Control::Reflections => Some("Makes shiny surfaces reflect"),
            Control::RunMap => Some("Starts the map in game"),
            Control::RunArguments => Some("Extra launch options"),
            Control::Cheats => Some("Allows cheat commands"),
            Control::Developer => Some("Shows script errors"),
            Control::Threads(_) => Some("Fewer is slower"),
            Control::ImageSize(_) => Some("Shrinks images when converting"),
            Control::Switch(switch) => switch.hint(),
            _ => None,
        }
    }

    pub fn explains(self) -> bool {
        matches!(
            self,
            Control::Export
                | Control::GenerateCsv
                | Control::AutoConvert
                | Control::BuildZone
                | Control::MoveToUsermaps
                | Control::UsermapPreview
                | Control::Reflections
                | Control::RunMap
                | Control::RunArguments
                | Control::Cheats
                | Control::Developer
        )
    }

    pub fn focusable(self) -> bool {
        !matches!(
            self,
            Control::TreeRow(_)
                | Control::TreeToggle(_)
                | Control::TreeScroll
                | Control::TabScroll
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
                | Control::EditorText
                | Control::EditorScroll
                | Control::EditorSideways
                | Control::EditorButton(_)
        )
    }
}
