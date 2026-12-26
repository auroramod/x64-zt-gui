mod appearance;
mod asset_card;
mod availability;
pub mod backdrop;
pub mod canvas;
mod cards;
mod control;
mod drawing;
mod editor;
mod editor_view;
mod game_icon;
mod jobs;
mod keyboard;
mod log_view;
mod menus;
mod motion;
mod numbers;
mod pointer;
mod rainbow;
mod settings_card;
mod setup_card;
pub mod text_edit;
pub mod theme;
mod tree_view;
mod welcome;
pub mod widgets;
mod window;

use crate::actions::{CacheItem, Environment, TransientPlan};
use crate::game::Game;
use crate::job::{Outcome, Running};
use crate::log::LogStore;
use crate::settings::Settings;
use crate::storage::Writer;
use crate::tree::{CascListing, NodeKind, Row};
use crate::zonetool::ZoneTool;
use asset_card::AssetCard;
pub use control::{CardButton, Control, EditorButton, Slider, Switch};
use keyboard::set_clipboard;
use menus::target_label;
pub use menus::{Menu, MenuKind};
use settings_card::SettingsCard;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use text_edit::TextEdit;
use theme::{Accent, Scheme};
use tiny_skia::Pixmap;
use widgets::{Area, Canvas, Snapshot, Tween};
pub use window::run;
use winit::event_loop::EventLoopProxy;
use winit::keyboard::ModifiersState;
use winit::window::{CursorIcon, Window};

pub const MIN_WIDTH: f32 = 560.0;
pub const MIN_HEIGHT: f32 = 600.0;
const CARET_BLINK: Duration = Duration::from_millis(530);
const TOOLTIP_DELAY: Duration = Duration::from_millis(450);
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const PARTIAL_AFTER: Duration = Duration::from_millis(150);
const STRIP_PERIOD: f32 = 1.8;
const STRIP_FRAME: Duration = Duration::from_millis(33);
const PICK_ECHO: Duration = Duration::from_millis(400);
const BACKDROP_FRAME: Duration = Duration::from_millis(33);
const RAINBOW_FRAME: Duration = Duration::from_millis(66);
const DEFAULT_FRAME: Duration = Duration::from_millis(8);
const OFFSCREEN: (f32, f32) = (-1.0, -1.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    Export,
    Tool(ZoneTool),
    DumpMap,
    PortWeapon,
    Transient,
}

pub enum Card {
    Settings(Box<SettingsCard>),
    Message {
        title: String,
        text: String,
    },
    Prompt {
        title: String,
        label: String,
        edit: TextEdit,
        purpose: Purpose,
    },
    Delete {
        path: PathBuf,
        name: String,
    },
    Cache {
        items: Vec<CacheItem>,
    },
    Transient(Arc<TransientPlan>),
    Setup,
    Install,
    Tour {
        stop: usize,
        from: Game,
    },
    Assets(Box<AssetCard>),
    Editor(Box<editor::FileEditor>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    GameFolder(Game),
    SettingsFolder(Game),
    Zonetool,
    SettingsZonetool,
    AssetListing(Game),
}

pub enum AppEvent {
    Wake,
    Tree {
        game: Game,
        rows: Vec<Row>,
    },
    Casc(Game, Result<Vec<String>, String>),
    Discovered(Vec<(Game, PathBuf)>),
    Picked(Pick, Option<PathBuf>),
    Cache(Game, Vec<CacheItem>),
    Transient(Game, Result<Arc<TransientPlan>, String>),
    Zonetool(Result<crate::release::Update, String>),
    Installed(Result<PathBuf, String>),
    Assets {
        generation: u64,
        found: crate::assets::Found,
    },
    Indexed(PathBuf, Result<Arc<crate::assets::Index>, String>),
    Listing(Game, Result<PathBuf, String>),
    Opened(PathBuf, Result<crate::text_file::TextFile, String>),
    Saved {
        path: PathBuf,
        revision: u64,
        result: Result<(), String>,
    },
}

#[derive(Clone, Default, Debug)]
pub struct SelectionInfo {
    pub zone: String,
    pub argument: String,
    pub kind: Option<NodeKind>,
    pub is_map: bool,
    pub is_map_load: bool,
    pub built: bool,
    pub client: bool,
}

pub struct Run {
    pub running: Option<Running>,
    pub step: String,
    pub started: Instant,
    pub heard: Instant,
    pub partial: Option<(String, Instant)>,
}

pub type Spot = (usize, usize);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drag {
    Splitter { start_y: f32, start_split: f32 },
    TreeScroll { grab: f32 },
    TabScroll { grab: f32 },
    LogScroll { grab: f32 },
    LogHorizontal { grab: f32 },
    LogSelect,
    AssetScroll { grab: f32 },
    EditorSelect,
    EditorScroll { grab: f32 },
    EditorSideways { grab: f32 },
    Field(Control),
    Slider(Slider),
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Layout {
    pub tabs: Area,
    pub tabs_content: f32,
    pub tree: Area,
    pub tree_content: f32,
    pub log: Area,
    pub log_text: Area,
    pub status: Area,
    pub strip: Area,
    pub log_region: Area,
    pub upper_min: f32,
    pub content_top: f32,
    pub content_bottom: f32,
    pub columns: usize,
    pub row_height: f32,
    pub advance: f32,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Dirty {
    full: bool,
    log: bool,
    strip: bool,
}

impl Dirty {
    fn clean(&self) -> bool {
        !self.full && !self.log && !self.strip
    }
}

struct WindowState {
    handle: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    canvas: Option<Canvas>,
    width: u32,
    height: u32,
    scale: f32,
    system_scale: f32,
    system_light: bool,
    monitor: Option<winit::monitor::MonitorHandle>,
    surface_size: (u32, u32),
    frame: Duration,
    cursor_icon: CursorIcon,
    moving: bool,
    backdrop: backdrop::Backdrop,
    backdrop_at: Instant,
}

struct TreeState {
    loaded: Vec<(Game, Vec<Row>)>,
    rows: Vec<Row>,
    is_parent: Vec<bool>,
    collapsed: Vec<PathBuf>,
    expanded: Vec<PathBuf>,
    loading: Vec<Game>,
    casc: Vec<(Game, CascListing)>,
    selected: Option<usize>,
    marked: Vec<PathBuf>,
    info: SelectionInfo,
    pending_select: Option<(Game, PathBuf)>,
    scroll: Tween,
}

struct LogPane {
    scroll: Tween,
    follow: bool,
    unseen: usize,
    horizontal_scroll: f32,
    selection: Option<(Spot, Spot)>,
    find: Option<TextEdit>,
    find_hit: Option<usize>,
    file: Option<PathBuf>,
}

struct Overlay {
    card: Option<Card>,
    card_fade: Tween,
    card_closing: bool,
    menu: Option<Menu>,
    menu_fade: Tween,
    menu_closing: bool,
}

struct Input {
    focus: Option<Control>,
    focus_visible: bool,
    caret_since: Instant,
    pointer: (f32, f32),
    hover: Option<Control>,
    hover_since: Instant,
    pressed: Option<Control>,
    drag: Option<Drag>,
    last_click: Option<(Instant, Control)>,
    modifiers: ModifiersState,
    rehover: bool,
}

struct Motion {
    fades: Vec<(Control, Tween)>,
    toggles: Vec<(Control, Tween)>,
    eases: Vec<(Control, Tween)>,
    transition: Option<(Snapshot, Tween)>,
    applied: Option<(Scheme, Accent, f32)>,
    tab_fade: Tween,
    tab_scroll: Tween,
    reveal_tab: Option<Game>,
    strip_at: Instant,
}

#[derive(Default)]
struct Downloads {
    zonetool: Option<Arc<crate::release::Progress>>,
    zonetool_fault: Option<String>,
    up_to_date: bool,
    installing: bool,
    install_fault: Option<String>,
    listing: Option<Game>,
}

#[derive(Default)]
struct AssetSearch {
    generation: Arc<AtomicU64>,
    index: Option<(PathBuf, Arc<crate::assets::Index>)>,
    indexing: Option<PathBuf>,
    reading_since: Option<Instant>,
    progress: Arc<crate::assets::Progress>,
}

#[derive(Default)]
struct Regions {
    main: Vec<(Area, Control)>,
    log: Vec<(Area, Control)>,
    overlay: Vec<(Area, Control)>,
}

type BackdropPreviews = ((backdrop::Theme, usize, usize), Rc<Vec<Option<Pixmap>>>);

pub struct Application {
    proxy: Mutex<EventLoopProxy<AppEvent>>,
    settings: Settings,
    writer: Option<Writer>,
    folder: PathBuf,
    begun: bool,
    exe: Option<PathBuf>,
    build: Option<crate::release::Build>,
    tab: Game,
    target: Game,
    log: LogStore,
    run: Option<Run>,
    result: Option<(Outcome, String)>,
    run_arguments: TextEdit,
    window: WindowState,
    tree: TreeState,
    log_pane: LogPane,
    overlay: Overlay,
    input: Input,
    motion: Motion,
    downloads: Downloads,
    asset_search: AssetSearch,
    regions: Regions,
    section_area: Area,
    backdrop_previews: Option<BackdropPreviews>,
    picking: bool,
    picked_at: Option<Instant>,
    layout: Layout,
    dirty: Dirty,
    shown_second: u64,
    tab_icons: Vec<(Game, u32, bool, Rc<Pixmap>)>,
    tab_glows: Vec<(Game, u32, bool, Rc<Pixmap>)>,
}

impl Application {
    pub fn new(proxy: EventLoopProxy<AppEvent>) -> Application {
        let folder = crate::storage::folder();
        let loaded = crate::storage::load_settings(&folder);
        let first_run = loaded.is_none();
        let mut settings = loaded.unwrap_or_default();
        settings.welcomed.get_or_insert(!first_run);
        let writer = Some(Writer::start(folder.clone()));
        let log = load_history(&folder);
        let tab = Game::from_name(&settings.last_tab)
            .filter(|game| game.info().available)
            .unwrap_or(Game::H1);
        let run_arguments = TextEdit::new(settings.run_arguments.clone());
        let now = Instant::now();
        let mut application = Application {
            proxy: Mutex::new(proxy),
            settings,
            writer,
            folder,
            begun: false,
            exe: None,
            build: None,
            tab,
            target: tab,
            log,
            run: None,
            result: None,
            run_arguments,
            window: WindowState {
                handle: None,
                surface: None,
                canvas: None,
                width: 1,
                height: 1,
                scale: 1.0,
                system_scale: 1.0,
                system_light: false,
                monitor: None,
                surface_size: (0, 0),
                frame: DEFAULT_FRAME,
                cursor_icon: CursorIcon::Default,
                moving: false,
                backdrop: backdrop::Backdrop::new(),
                backdrop_at: now,
            },
            tree: TreeState {
                loaded: Vec::new(),
                rows: Vec::new(),
                is_parent: Vec::new(),
                collapsed: Vec::new(),
                expanded: Vec::new(),
                loading: Vec::new(),
                casc: Vec::new(),
                selected: None,
                marked: Vec::new(),
                info: SelectionInfo::default(),
                pending_select: None,
                scroll: Tween::settled(0.0),
            },
            log_pane: LogPane {
                scroll: Tween::settled(0.0),
                follow: true,
                unseen: 0,
                horizontal_scroll: 0.0,
                selection: None,
                find: None,
                find_hit: None,
                file: None,
            },
            overlay: Overlay {
                card: None,
                card_fade: Tween::settled(0.0),
                card_closing: false,
                menu: None,
                menu_fade: Tween::settled(0.0),
                menu_closing: false,
            },
            input: Input {
                focus: None,
                focus_visible: false,
                caret_since: now,
                pointer: OFFSCREEN,
                hover: None,
                hover_since: now,
                pressed: None,
                drag: None,
                last_click: None,
                modifiers: ModifiersState::empty(),
                rehover: false,
            },
            motion: Motion {
                fades: Vec::new(),
                toggles: Vec::new(),
                eases: Vec::new(),
                transition: None,
                applied: None,
                tab_fade: Tween::settled(1.0),
                tab_scroll: Tween::settled(0.0),
                reveal_tab: None,
                strip_at: now,
            },
            downloads: Downloads::default(),
            asset_search: AssetSearch::default(),
            regions: Regions::default(),
            section_area: Area::default(),
            backdrop_previews: None,
            picking: false,
            picked_at: None,
            layout: Layout::default(),
            dirty: Dirty {
                full: true,
                ..Dirty::default()
            },
            shown_second: 0,
            tab_icons: Vec::new(),
            tab_glows: Vec::new(),
        };
        application.motion.reveal_tab = Some(application.tab);
        application.apply_appearance(application.settings.appearance());
        application.locate_zonetool();
        application.refresh_tree(application.tab);
        application.start_up();
        application
    }

    fn worker(&self, work: impl FnOnce() -> AppEvent + Send + 'static) {
        let proxy = self.proxy.lock().unwrap().clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(work());
        });
    }

    fn save(&mut self) {
        self.settings.run_arguments = self.run_arguments.text.clone();
        if let Some(writer) = &self.writer {
            writer.save_settings(&self.settings);
        }
    }

    pub fn request_redraw(&mut self) {
        self.dirty.full = true;
        if let Some(window) = &self.window.handle {
            window.request_redraw();
        }
    }

    fn request_log_redraw(&mut self) {
        self.dirty.log = true;
        if let Some(window) = &self.window.handle {
            window.request_redraw();
        }
    }

    pub fn px(&self, logical: f32) -> f32 {
        (logical * self.window.scale).round()
    }

    pub fn environment(&self) -> Option<Environment> {
        Some(Environment {
            exe: self.exe.clone()?,
            log_folder: Some(self.folder.clone()),
        })
    }
}

const HISTORY_LINES: usize = 10_000;

fn load_history(folder: &std::path::Path) -> LogStore {
    let mut log = LogStore::default();
    if let Some(text) = crate::storage::load_history(folder) {
        log.load_history(&text);
    }
    log
}
