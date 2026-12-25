use super::editor_view::editable;
use super::widgets::{Area, MenuItem, Tween};
use super::{AppEvent, Application, Card, Control, Purpose, set_clipboard, theme};
use crate::actions;
use crate::editors;
use crate::game::Game;
use crate::platform;
use crate::tree::{NodeKind, Row};
use crate::zonetool::ZoneTool;

const MENU_WIDTH: f32 = 160.0;
const MENU_GAP: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuKind {
    Tools,
    Target,
    Tree(usize),
    Log,
    Kinds,
    Editor,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuAction {
    Tool(ToolAction),
    Target(Game),
    Tree(TreeAction),
    Log(LogAction),
    AssetKind(usize),
    Editor(EditorAction),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolAction {
    FindAsset,
    DumpMap,
    PortWeapon,
    Transient,
    Run(ZoneTool),
    ClearBuildCache,
    OpenGameFolder,
    OpenLogFolder,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TreeAction {
    Build,
    Transient,
    Export,
    RunMap,
    Reflections,
    Tool(ZoneTool),
    CopyName,
    Reveal,
    EditFile,
    OpenIn(usize),
    OpenDefault,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogAction {
    Copy,
    CopyAll,
    ToggleWrap,
    OpenFile,
    OpenFolder,
    Clear,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditorAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

pub type MenuEntry = (MenuAction, MenuItem);

pub struct Menu {
    pub kind: MenuKind,
    pub items: Vec<MenuItem>,
    pub actions: Vec<MenuAction>,
    pub area: Area,
    pub highlight: Option<usize>,
}

pub(super) fn target_label(source: Game, target: Game, auto_convert: bool) -> String {
    if source == target {
        format!("Dump only ({})", source.label())
    } else if let Some(relay) = source
        .relay(target)
        .filter(|_| auto_convert || source.requires_relay(target))
    {
        format!("Convert to {} (via {})", target.label(), relay.label())
    } else {
        let chain = source.chain(target);
        if chain.is_empty() {
            format!("Convert to {}", target.label())
        } else {
            let via: Vec<&str> = chain.iter().map(|game| game.label()).collect();
            format!("Convert to {} (via {})", target.label(), via.join(", "))
        }
    }
}

fn tool_entry(action: ToolAction, item: MenuItem) -> MenuEntry {
    (MenuAction::Tool(action), item)
}

fn tree_entry(action: TreeAction, item: MenuItem) -> MenuEntry {
    (MenuAction::Tree(action), item)
}

fn file_entries(separated: bool) -> Vec<MenuEntry> {
    let edit = MenuItem::new("Edit file");
    let mut entries = vec![tree_entry(
        TreeAction::EditFile,
        if separated { edit.separated() } else { edit },
    )];
    entries.extend(
        editors::installed()
            .iter()
            .enumerate()
            .map(|(index, external)| {
                tree_entry(
                    TreeAction::OpenIn(index),
                    MenuItem::new(format!("Open in {}", external.name)),
                )
            }),
    );
    entries.push(tree_entry(
        TreeAction::OpenDefault,
        MenuItem::new("Open in default app"),
    ));
    entries
}

fn log_entry(action: LogAction, item: MenuItem) -> MenuEntry {
    (MenuAction::Log(action), item)
}

impl Application {
    fn can_run_zonetool(&self) -> bool {
        self.run.is_none() && self.exe.is_some() && self.folder_set(self.tab).is_ok()
    }

    pub(super) fn tool_entries(&self) -> Vec<MenuEntry> {
        let ready = self.can_run_zonetool();
        let has_folder = self.folder_set(self.tab).is_ok();
        let ports_weapons = self.tab == Game::Iw7 && self.folder_set(Game::Iw8).is_ok();
        let mut entries = vec![
            tool_entry(ToolAction::FindAsset, MenuItem::new("Find asset")),
            tool_entry(
                ToolAction::DumpMap,
                MenuItem::new("Dump map")
                    .enabled(ready && self.tab.info().dumps_maps)
                    .separated(),
            ),
            tool_entry(
                ToolAction::PortWeapon,
                MenuItem::new("Quick port weapon").enabled(ready && ports_weapons),
            ),
            tool_entry(
                ToolAction::Transient,
                MenuItem::new("Build transient zones")
                    .enabled(ready && self.tab.builds_transient_zones()),
            ),
        ];
        entries.extend(ZoneTool::ALL.map(|tool| {
            tool_entry(
                ToolAction::Run(tool),
                MenuItem::new(tool.label()).enabled(ready),
            )
        }));
        entries.extend([
            tool_entry(
                ToolAction::ClearBuildCache,
                MenuItem::new("Clear build cache")
                    .enabled(self.run.is_none() && has_folder)
                    .separated(),
            ),
            tool_entry(
                ToolAction::OpenGameFolder,
                MenuItem::new("Open game folder")
                    .enabled(has_folder)
                    .separated(),
            ),
            tool_entry(ToolAction::OpenLogFolder, MenuItem::new("Open log folder")),
        ]);
        entries
    }

    pub(super) fn target_entries(&self) -> Vec<MenuEntry> {
        self.tab
            .export_targets()
            .map(|target| {
                (
                    MenuAction::Target(target),
                    MenuItem::new(target_label(self.tab, target, self.settings.auto_convert)),
                )
            })
            .collect()
    }

    fn choose_tool(&mut self, action: ToolAction) {
        let purpose = match action {
            ToolAction::FindAsset => return self.open_assets(),
            ToolAction::PortWeapon => return self.prompt(Purpose::PortWeapon),
            ToolAction::ClearBuildCache => return self.find_build_cache(),
            ToolAction::OpenGameFolder => return self.open_game_folder(),
            ToolAction::OpenLogFolder => return self.open_logs(),
            ToolAction::DumpMap => Purpose::DumpMap,
            ToolAction::Transient => Purpose::Transient,
            ToolAction::Run(tool) => Purpose::Tool(tool),
        };
        match self.selected_zone() {
            Some(zone) => self.run_tool(purpose, zone),
            None => self.prompt(purpose),
        }
    }

    fn find_build_cache(&self) {
        let settings = self.settings.clone();
        let game = self.tab;
        self.worker(move || AppEvent::Cache(game, actions::cache_items(&settings, game)));
    }

    fn open_game_folder(&self) {
        if let Some(folder) = self.settings.game_folder(self.tab) {
            platform::reveal(&folder);
        }
    }

    pub fn open_menu(
        &mut self,
        kind: MenuKind,
        entries: Vec<MenuEntry>,
        anchor: Area,
        below: bool,
    ) {
        let (actions, items): (Vec<MenuAction>, Vec<MenuItem>) = entries.into_iter().unzip();
        let Some(c) = self.window.canvas.as_ref() else {
            return;
        };
        let (w, h) = super::widgets::menu_size(
            c,
            &items,
            if kind == MenuKind::Target {
                anchor.w
            } else {
                self.px(MENU_WIDTH)
            },
        );
        let bounds = (self.window.width as f32, self.window.height as f32);
        let mut x = anchor
            .x
            .min(bounds.0 - w - self.px(MENU_GAP))
            .max(self.px(MENU_GAP));
        let mut y = if below {
            anchor.bottom() + self.px(MENU_GAP)
        } else {
            anchor.y
        };
        if y + h > bounds.1 - self.px(MENU_GAP) {
            y = if below {
                anchor.y - h - self.px(MENU_GAP)
            } else {
                bounds.1 - h - self.px(MENU_GAP)
            };
        }
        if !below && x + w > bounds.0 {
            x = bounds.0 - w - self.px(MENU_GAP);
        }
        self.overlay.menu = Some(Menu {
            kind,
            items,
            actions,
            area: Area::new(x, y.max(self.px(MENU_GAP)), w, h),
            highlight: None,
        });
        self.overlay.menu_closing = false;
        self.overlay.menu_fade = Tween::settled(0.0);
        self.overlay.menu_fade.toward(1.0, theme::MENU_IN);
        self.request_redraw();
    }

    pub(super) fn close_menu(&mut self) {
        if self.overlay.menu.is_none() || self.overlay.menu_closing {
            return;
        }
        self.overlay.menu_closing = true;
        self.overlay.menu_fade.toward(0.0, theme::MENU_OUT);
        self.request_redraw();
    }

    pub(super) fn choose_menu(&mut self, index: usize) {
        let Some(menu) = self.overlay.menu.as_ref() else {
            return;
        };
        if !menu.items.get(index).is_some_and(|item| item.enabled) {
            return;
        }
        let (kind, action) = (menu.kind, menu.actions[index]);
        self.close_menu();
        match (action, kind) {
            (MenuAction::Tool(action), _) => self.choose_tool(action),
            (MenuAction::Target(target), _) => self.target = target,
            (MenuAction::Tree(action), MenuKind::Tree(row)) => self.choose_tree_action(row, action),
            (MenuAction::Tree(_), _) => {}
            (MenuAction::Log(action), _) => self.choose_log_action(action),
            (MenuAction::AssetKind(kind), _) => self.pick_kind(Some(kind)),
            (MenuAction::Editor(action), _) => self.editor_action(action),
        }
        self.request_redraw();
    }

    pub(super) fn tree_entries(&self, row: &Row) -> Vec<MenuEntry> {
        let ready = self.can_run_zonetool();
        let allowed = |control| self.allowed(control).is_ok();
        let run_map = || {
            tree_entry(
                TreeAction::RunMap,
                MenuItem::new("Run map").enabled(allowed(Control::RunMap)),
            )
        };
        let mut entries = Vec::new();
        match row.kind {
            NodeKind::Source => {
                entries.push(tree_entry(
                    TreeAction::Build,
                    MenuItem::new("Build zone").enabled(allowed(Control::BuildZone)),
                ));
                if self.tab.builds_transient_zones() && !self.tree.info.is_map {
                    entries.push(tree_entry(
                        TreeAction::Transient,
                        MenuItem::new("Build transient zones").enabled(ready),
                    ));
                }
                if self.tree.info.is_map {
                    entries.push(run_map());
                    entries.push(tree_entry(
                        TreeAction::Reflections,
                        MenuItem::new("Compile reflections").enabled(allowed(Control::Reflections)),
                    ));
                }
            }
            NodeKind::Zone | NodeKind::Usermap => {
                let export = if self.target == self.tab {
                    "Dump zone".to_string()
                } else {
                    format!("Convert to {}", self.target.label())
                };
                entries.push(tree_entry(
                    TreeAction::Export,
                    MenuItem::new(export).enabled(allowed(Control::Export)),
                ));
                if self.tree.info.is_map {
                    entries.push(run_map());
                }
                entries.extend(ZoneTool::ALL.map(|tool| {
                    let item = MenuItem::new(tool.label()).enabled(ready);
                    let first = tool == ZoneTool::ALL[0];
                    tree_entry(
                        TreeAction::Tool(tool),
                        if first { item.separated() } else { item },
                    )
                }));
            }
            _ => {}
        }
        if editable(row) {
            let first = !entries.is_empty();
            entries.extend(file_entries(first));
        }
        if row.kind.names_zone() {
            entries.push(tree_entry(
                TreeAction::CopyName,
                MenuItem::new("Copy name").separated(),
            ));
        }
        let reveal = MenuItem::new("Open in File Explorer");
        let apart = !entries.is_empty() && !row.kind.names_zone();
        entries.push(tree_entry(
            TreeAction::Reveal,
            if apart { reveal.separated() } else { reveal },
        ));
        if row.kind == NodeKind::Source {
            entries.push(tree_entry(
                TreeAction::Delete,
                MenuItem::new("Delete")
                    .enabled(self.run.is_none())
                    .separated(),
            ));
        }
        entries
    }

    fn choose_tree_action(&mut self, row: usize, action: TreeAction) {
        let Some(row) = self.rows().get(row).cloned() else {
            return;
        };
        match action {
            TreeAction::Build => self.activate(Control::BuildZone),
            TreeAction::Transient => self.plan_transient(row.zone()),
            TreeAction::Export => self.activate(Control::Export),
            TreeAction::RunMap => self.activate(Control::RunMap),
            TreeAction::Reflections => self.activate(Control::Reflections),
            TreeAction::Tool(tool) => {
                if let Some(zone) = self.selected_zone() {
                    self.run_tool(Purpose::Tool(tool), zone);
                }
            }
            TreeAction::CopyName => set_clipboard(&self.tree.info.zone),
            TreeAction::Reveal => platform::reveal(&row.path),
            TreeAction::EditFile => self.edit_file(row.path),
            TreeAction::OpenIn(index) => {
                if let Some(external) = editors::installed().get(index) {
                    platform::open_with(&external.program, &row.path);
                }
            }
            TreeAction::OpenDefault => platform::open(&row.path),
            TreeAction::Delete => self.open_card(Card::Delete {
                name: row.label,
                path: row.path,
            }),
        }
    }

    pub(super) fn log_entries(&self) -> Vec<MenuEntry> {
        let has_selection = self
            .log_pane
            .selection
            .is_some_and(|(start, end)| start != end);
        vec![
            log_entry(
                LogAction::Copy,
                MenuItem::new("Copy").enabled(has_selection),
            ),
            log_entry(
                LogAction::CopyAll,
                MenuItem::new("Copy all").enabled(!self.log.is_empty()),
            ),
            log_entry(
                LogAction::ToggleWrap,
                MenuItem::new("Wrap")
                    .checked(self.settings.log_wrap)
                    .separated(),
            ),
            log_entry(
                LogAction::OpenFile,
                MenuItem::new("Open log file").enabled(self.log_pane.file.is_some()),
            ),
            log_entry(LogAction::OpenFolder, MenuItem::new("Open log folder")),
            log_entry(
                LogAction::Clear,
                MenuItem::new("Clear")
                    .enabled(!self.log.is_empty() && self.run.is_none())
                    .separated(),
            ),
        ]
    }

    fn choose_log_action(&mut self, action: LogAction) {
        match action {
            LogAction::Copy => self.copy_log_selection(),
            LogAction::CopyAll => set_clipboard(&self.log.all_text()),
            LogAction::ToggleWrap => {
                self.settings.log_wrap = !self.settings.log_wrap;
                self.log_pane.horizontal_scroll = 0.0;
                self.save();
            }
            LogAction::OpenFile => {
                if let Some(file) = self.log_pane.file.as_ref() {
                    platform::open(file);
                }
            }
            LogAction::OpenFolder => self.open_logs(),
            LogAction::Clear => self.clear_log(),
        }
    }
}
