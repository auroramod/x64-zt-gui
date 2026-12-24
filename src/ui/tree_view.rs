use super::widgets::Tween;
use super::{AppEvent, Application, SelectionInfo, theme};
use crate::actions;
use crate::game::Game;
use crate::tree::{NodeKind, Row};
use crate::zonetool::{Command, Invocation};
use std::path::PathBuf;

impl Application {
    pub fn rows(&self) -> &[Row] {
        &self.tree.rows
    }

    pub fn reshow(&mut self) {
        let keep = self
            .tree
            .selected
            .and_then(|index| self.tree.rows.get(index))
            .map(|row| row.path.clone());
        let full = self
            .tree
            .loaded
            .iter()
            .find(|(g, _)| *g == self.tab)
            .map(|(_, rows)| rows.as_slice())
            .unwrap_or(&[]);
        let mut shown = Vec::new();
        let mut parent = Vec::new();
        let mut hide_below: Option<u8> = None;
        for (i, row) in full.iter().enumerate() {
            if let Some(depth) = hide_below {
                if row.depth > depth {
                    continue;
                }
                hide_below = None;
            }
            let children = full.get(i + 1).is_some_and(|next| next.depth > row.depth);
            if children && self.row_collapsed(row) {
                hide_below = Some(row.depth);
            }
            shown.push(row.clone());
            parent.push(children);
        }
        self.tree.rows = shown;
        self.tree.is_parent = parent;
        if let Some(path) = keep {
            self.tree.selected = self.tree.rows.iter().position(|row| row.path == path);
            self.tree.info = self.compute_info();
        }
        let content = self.tree.rows.len() as f32 * self.px(theme::ROW_HEIGHT);
        let view = (self.layout.tree.h - self.px(8.0)).max(0.0);
        if self.tree.scroll.target() > (content - view).max(0.0) {
            self.set_tree_scroll(content, true);
        }
        self.request_redraw();
    }

    pub fn is_collapsed(&self, index: usize) -> bool {
        self.tree
            .rows
            .get(index)
            .is_some_and(|row| self.row_collapsed(row))
    }

    pub(super) fn row_collapsed(&self, row: &Row) -> bool {
        if row.kind == NodeKind::Folder {
            !self.tree.expanded.contains(&row.path)
        } else {
            self.tree.collapsed.contains(&row.path)
        }
    }

    pub(super) fn toggle_row(&mut self, index: usize, open: Option<bool>) {
        if !self.tree.is_parent.get(index).copied().unwrap_or(false) {
            return;
        }
        let path = self.tree.rows[index].path.clone();
        let folder = self.tree.rows[index].kind == NodeKind::Folder;
        let collapsed = self.is_collapsed(index);
        let open = open.unwrap_or(collapsed);
        if open == !collapsed {
            return;
        }
        let list = if folder {
            &mut self.tree.expanded
        } else {
            &mut self.tree.collapsed
        };
        if open == folder {
            list.push(path);
        } else {
            list.retain(|kept| *kept != path);
        }
        self.reshow();
    }

    pub fn tree_loaded(&self, game: Game) -> bool {
        self.tree.loaded.iter().any(|(g, _)| *g == game)
    }

    pub(super) fn refresh_tree(&mut self, game: Game) {
        let Some(root) = self.settings.game_folder(game) else {
            self.tree.loaded.retain(|(g, _)| *g != game);
            self.reshow();
            return;
        };
        if self.tree.loading.contains(&game) {
            return;
        }
        self.tree.loading.push(game);
        let casc = self
            .tree
            .casc
            .iter()
            .find(|(g, _)| *g == game)
            .map_or(crate::tree::CascListing::Pending, |(_, view)| view.clone());
        let base = self.folder.clone();
        let hide_transient = self.settings.hide_transient_zones;
        self.worker(move || {
            let casc = match casc {
                crate::tree::CascListing::Pending => crate::casc::cached(&base, game.name(), &root)
                    .map_or(
                        crate::tree::CascListing::Pending,
                        crate::tree::CascListing::Listed,
                    ),
                listing => listing,
            };
            AppEvent::Tree {
                game,
                rows: crate::tree::list(game, &root, casc, hide_transient),
            }
        });
    }

    pub(super) fn list_casc(&mut self, game: Game) {
        let (Some(root), Some(exe)) = (self.settings.game_folder(game), self.exe.clone()) else {
            self.tree.casc.retain(|(g, _)| *g != game);
            self.tree.casc.push((
                game,
                crate::tree::CascListing::Failed(crate::zonetool::NOT_FOUND.into()),
            ));
            self.refresh_tree(game);
            return;
        };
        if let Some((_, rows)) = self.tree.loaded.iter_mut().find(|(g, _)| *g == game) {
            for row in rows
                .iter_mut()
                .filter(|row| row.kind == NodeKind::ListZones)
            {
                row.kind = NodeKind::Note;
                row.label = crate::tree::LISTING_LABEL.into();
            }
        }
        self.reshow();
        let arguments = Invocation::new(&self.settings, game, &root).arguments(Command::ListZones);
        let runner = self.settings.runner.clone();
        let base = self.folder.clone();
        self.worker(move || {
            let listed = crate::casc::list_zones(&exe, &arguments, &runner, &root);
            if let Ok(names) = &listed {
                crate::casc::store(&base, game.name(), &root, names);
            }
            AppEvent::Casc(game, listed)
        });
    }

    pub fn select_row(&mut self, index: Option<usize>) {
        self.tree.selected = index.filter(|&i| i < self.rows().len());
        self.tree.info = self.compute_info();
        self.request_redraw();
    }

    pub(super) fn compute_info(&self) -> SelectionInfo {
        let Some(row) = self.tree.selected.and_then(|index| self.rows().get(index)) else {
            return SelectionInfo::default();
        };
        let zone = row.zone();
        let selectable = row.kind.names_zone();
        let mut info = SelectionInfo {
            kind: Some(row.kind),
            ..SelectionInfo::default()
        };
        if !selectable {
            return info;
        }
        let client = actions::client::for_game(self.tab);
        if client.is_some() && matches!(row.kind, NodeKind::Source | NodeKind::Usermap) {
            if let (Some(client), Some(root)) = (client, self.settings.game_folder(self.tab)) {
                info.is_map =
                    crate::zone::has_map_entities(&root, &zone) || row.kind == NodeKind::Usermap;
                info.is_map_load = crate::zone::is_load_zone(&zone);
                info.built = crate::zone::is_built(&root, &zone);
                info.client = client.is_installed(&root);
            }
        }
        info.zone = zone;
        info.argument = row.argument();
        info
    }

    pub(super) fn select_path(&mut self, path: &std::path::Path) {
        let index = self.rows().iter().position(|row| row.path == path);
        if let Some(index) = index {
            self.select_row(Some(index));
            self.scroll_tree_to(index);
        }
    }

    pub(super) fn scroll_tree_to(&mut self, index: usize) {
        let row = self.px(theme::ROW_HEIGHT);
        let view = self.layout.tree.h - self.px(8.0);
        let top = index as f32 * row;
        let current = self.tree.scroll.target();
        let goal = if top < current {
            top
        } else if top + row > current + view {
            top + row - view
        } else {
            current
        };
        self.set_tree_scroll(goal, true);
    }

    pub(super) fn set_tree_scroll(&mut self, goal: f32, ease: bool) {
        let content = self.rows().len() as f32 * self.px(theme::ROW_HEIGHT);
        let view = (self.layout.tree.h - self.px(8.0)).max(0.0);
        let goal = goal.clamp(0.0, (content - view).max(0.0)).round();
        if ease {
            self.tree.scroll.toward(goal, theme::SCROLL_EASE);
        } else {
            self.tree.scroll = Tween::settled(goal);
        }
        self.request_redraw();
    }

    pub(super) fn switch_tab(&mut self, game: Game) {
        if game == self.tab {
            return;
        }
        self.tab = game;
        self.motion.reveal_tab = Some(game);
        self.motion.tab_fade = Tween::settled(0.0);
        self.motion.tab_fade.toward(1.0, theme::CARD_IN);
        self.target = game;
        self.tree.selected = None;
        self.tree.marked.clear();
        self.tree.info = SelectionInfo::default();
        self.tree.scroll = Tween::settled(0.0);
        self.reshow();
        self.settings.last_tab = game.name().into();
        self.save();
        self.refresh_tree(game);
        self.request_redraw();
    }

    pub(super) fn set_tab_scroll(&mut self, goal: f32, ease: bool) {
        let most = (self.layout.tabs_content - self.layout.tabs.w).max(0.0);
        let goal = goal.clamp(0.0, most).round();
        if ease {
            self.motion.tab_scroll.toward(goal, theme::SCROLL_EASE);
        } else {
            self.motion.tab_scroll = Tween::settled(goal);
        }
        self.request_redraw();
    }

    pub(super) fn drag_tab_scroll(&mut self, grab: f32) {
        let track = self.layout.tabs;
        let content = self.layout.tabs_content;
        let handle = (track.w * track.w / content.max(1.0))
            .max(self.px(24.0))
            .min(track.w);
        let fraction =
            ((self.input.pointer.0 - grab - track.x) / (track.w - handle).max(1.0)).clamp(0.0, 1.0);
        self.set_tab_scroll(fraction * (content - track.w), false);
    }

    pub(super) fn mark_row(&mut self, index: usize, range: bool) {
        let Some(row) = self.rows().get(index) else {
            return;
        };
        if !row.kind.names_zone() {
            return self.select_row(Some(index));
        }
        let anchor = self
            .tree
            .selected
            .filter(|&at| self.rows().get(at).is_some_and(|row| row.kind.names_zone()));
        if self.tree.marked.is_empty() {
            if let Some(at) = anchor {
                self.tree.marked.push(self.rows()[at].path.clone());
            }
        }
        if range {
            let from = anchor.unwrap_or(index);
            let span = from.min(index)..=from.max(index);
            let paths: Vec<PathBuf> = self.rows()[span]
                .iter()
                .filter(|row| row.kind.names_zone())
                .map(|row| row.path.clone())
                .collect();
            for path in paths {
                if !self.tree.marked.contains(&path) {
                    self.tree.marked.push(path);
                }
            }
            self.tree.info = self.compute_info();
            return self.request_redraw();
        }
        let path = self.rows()[index].path.clone();
        if let Some(at) = self.tree.marked.iter().position(|kept| *kept == path) {
            self.tree.marked.remove(at);
        } else {
            self.tree.marked.push(path);
        }
        self.select_row(Some(index));
    }

    pub fn is_marked(&self, row: &Row) -> bool {
        self.tree.marked.contains(&row.path)
    }

    pub(super) fn bulk_zones(&self) -> Vec<String> {
        let full = self
            .tree
            .loaded
            .iter()
            .find(|(g, _)| *g == self.tab)
            .map_or(&[][..], |(_, rows)| rows.as_slice());
        if !self.tree.marked.is_empty() {
            return full
                .iter()
                .filter(|row| row.kind.names_zone() && self.tree.marked.contains(&row.path))
                .map(Row::argument)
                .collect();
        }
        let Some(row) = self.tree.selected.and_then(|index| self.rows().get(index)) else {
            return Vec::new();
        };
        if !matches!(row.kind, NodeKind::Folder | NodeKind::Root) {
            return Vec::new();
        }
        full.iter()
            .filter(|zone| {
                zone.loose && zone.kind == NodeKind::Zone && zone.path.starts_with(&row.path)
            })
            .map(Row::argument)
            .collect()
    }

    pub(super) fn selected_zone(&self) -> Option<String> {
        self.tree
            .info
            .kind
            .is_some_and(NodeKind::names_zone)
            .then(|| self.tree.info.argument.clone())
    }

    pub fn tree_offset(&self) -> f32 {
        self.tree.scroll.value().round()
    }
}
