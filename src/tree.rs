use crate::disk;
use crate::game::Game;
use crate::platform;
use crate::steam;
use crate::zone;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const RETRY_LISTING_LABEL: &str = "Try again";
pub const LISTING_LABEL: &str = "Listing zones";
const CASC_DATA_FOLDER: &str = "Data";
const DEEPEST_ZONE_FOLDER: u8 = 4;
const ITEM_ZONE_ROOTS: [&str; 2] = [zone::USERMAP_FOLDER, "mods"];
const WORKSHOP_LABEL: &str = "workshop";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeKind {
    Root,
    Folder,
    Source,
    Zone,
    Usermap,
    File,
    Note,
    ListZones,
}

impl NodeKind {
    pub fn names_zone(self) -> bool {
        matches!(self, NodeKind::Source | NodeKind::Zone | NodeKind::Usermap)
    }
}

#[derive(Clone, Debug)]
pub enum CascListing {
    Pending,
    Listed(Vec<String>),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub depth: u8,
    pub label: String,
    pub kind: NodeKind,
    pub path: PathBuf,
    pub loose: bool,
}

impl Row {
    fn new(depth: u8, kind: NodeKind, path: PathBuf) -> Row {
        Row {
            depth,
            label: platform::file_name(&path),
            kind,
            path,
            loose: false,
        }
    }

    fn labeled(depth: u8, kind: NodeKind, label: impl Into<String>, path: &Path) -> Row {
        Row {
            depth,
            label: label.into(),
            kind,
            path: path.to_path_buf(),
            loose: false,
        }
    }

    pub fn zone(&self) -> String {
        match self.kind {
            NodeKind::Usermap => self.label.clone(),
            _ => zone::name_of(&self.path),
        }
    }

    pub fn argument(&self) -> String {
        match self.kind {
            NodeKind::Usermap if self.loose => {
                platform::path_text(&self.path.join(zone::fastfile(&self.label)))
            }
            _ if self.loose => platform::path_text(&self.path),
            _ => self.zone(),
        }
    }
}

pub fn uses_casc(game: Game, root: &Path) -> bool {
    match game {
        Game::Iw8 | Game::Iw9 | Game::S4 | Game::T9 => {
            root.join(CASC_DATA_FOLDER).is_dir() || !root.join(zone::ZONE_FOLDER).is_dir()
        }
        _ => game.info().stores_zones_in_casc,
    }
}

pub fn list(game: Game, root: &Path, casc: CascListing, hide_transient: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    push_sources(root, &mut rows);
    push_zones(game, root, casc, &mut rows);
    if hide_transient {
        rows.retain(|row| row.kind != NodeKind::Zone || !zone::is_transient(&row.zone()));
        prune_empty_folders(&mut rows);
    }
    if game.uses_usermaps() {
        push_usermaps(game, root, &mut rows);
    }
    if game == Game::Iw8 {
        push_mod_maps(root, &mut rows);
    }
    if game.has_item_zone_folders() {
        for folder in ITEM_ZONE_ROOTS {
            let items = disk::sorted_entries(&root.join(folder))
                .into_iter()
                .filter(|path| path.is_dir())
                .map(|path| (platform::file_name(&path), path.join(zone::ZONE_FOLDER)))
                .collect();
            push_item_zones(folder, &root.join(folder), items, &mut rows);
        }
    }
    if let Some(workshop) = steam::workshop_folder(game, root) {
        let items = steam::workshop_items(&workshop)
            .into_iter()
            .map(|item| (item.title, item.folder))
            .collect();
        push_item_zones(WORKSHOP_LABEL, &workshop, items, &mut rows);
    }
    rows
}

fn push_item_zones(label: &str, top: &Path, items: Vec<(String, PathBuf)>, rows: &mut Vec<Row>) {
    let listed: Vec<(String, PathBuf, Vec<PathBuf>)> = items
        .into_iter()
        .map(|(title, folder)| {
            let zones: Vec<PathBuf> = disk::sorted_entries(&folder)
                .into_iter()
                .filter(|path| {
                    path.is_file() && platform::has_extension(path, zone::FASTFILE_EXTENSION)
                })
                .collect();
            (title, folder, zones)
        })
        .filter(|(_, _, zones)| !zones.is_empty())
        .collect();
    if listed.is_empty() {
        return;
    }
    rows.push(Row::labeled(0, NodeKind::Root, label, top));
    for (title, folder, zones) in listed {
        rows.push(Row::labeled(1, NodeKind::Folder, title, &folder));
        rows.extend(zones.into_iter().map(|path| Row {
            loose: true,
            ..Row::new(2, NodeKind::Zone, path)
        }));
    }
}

fn prune_empty_folders(rows: &mut Vec<Row>) {
    let mut kept: Vec<Row> = Vec::with_capacity(rows.len());
    for row in rows.drain(..).rev() {
        let has_children = kept.last().is_some_and(|next| next.depth > row.depth);
        if row.kind != NodeKind::Folder || has_children {
            kept.push(row);
        }
    }
    kept.reverse();
    *rows = kept;
}

fn push_sources(root: &Path, rows: &mut Vec<Row>) {
    let sources = root.join(zone::SOURCE_FOLDER);
    let files: Vec<PathBuf> = disk::sorted_entries(&sources)
        .into_iter()
        .filter(|path| path.is_file() && platform::has_extension(path, zone::CSV_EXTENSION))
        .collect();
    if files.is_empty() {
        return;
    }
    rows.push(Row::new(0, NodeKind::Root, sources));
    rows.extend(
        files
            .into_iter()
            .map(|path| Row::new(1, NodeKind::Source, path)),
    );
}

fn push_zones(game: Game, root: &Path, casc: CascListing, rows: &mut Vec<Row>) {
    let zones = root.join(zone::ZONE_FOLDER);
    rows.push(Row::new(0, NodeKind::Root, zones.clone()));
    if !uses_casc(game, root) {
        return push_zone_folder(&zones, 1, rows);
    }
    match casc {
        CascListing::Listed(names) => push_casc_zones(&zones, &names, rows),
        CascListing::Failed(reason) => {
            rows.push(Row::labeled(1, NodeKind::Note, reason, &zones));
            rows.push(Row::labeled(
                1,
                NodeKind::ListZones,
                RETRY_LISTING_LABEL,
                &zones,
            ));
        }
        CascListing::Pending => {
            rows.push(Row::labeled(1, NodeKind::ListZones, LISTING_LABEL, &zones));
        }
    }
}

fn push_zone_folder(folder: &Path, depth: u8, rows: &mut Vec<Row>) {
    let entries = disk::sorted_entries(folder);
    for path in entries.iter().filter(|path| path.is_dir()) {
        rows.push(Row::new(depth, NodeKind::Folder, path.clone()));
        if depth < DEEPEST_ZONE_FOLDER {
            push_zone_folder(path, depth + 1, rows);
        }
    }
    rows.extend(
        entries
            .into_iter()
            .filter(|path| {
                path.is_file() && platform::has_extension(path, zone::FASTFILE_EXTENSION)
            })
            .map(|path| Row::new(depth, NodeKind::Zone, path)),
    );
}

fn push_usermaps(game: Game, root: &Path, rows: &mut Vec<Row>) {
    let usermaps = root.join(zone::USERMAP_FOLDER);
    rows.push(Row::new(0, NodeKind::Root, usermaps.clone()));
    for map in disk::sorted_entries(&usermaps) {
        if !map.is_dir() {
            continue;
        }
        let files = disk::sorted_entries(&map);
        rows.push(Row {
            loose: game == Game::Iw7,
            ..Row::new(1, NodeKind::Usermap, map)
        });
        rows.extend(
            files
                .into_iter()
                .filter(|file| file.is_file())
                .map(|file| Row::new(2, NodeKind::File, file)),
        );
    }
}

fn push_mod_maps(root: &Path, rows: &mut Vec<Row>) {
    let maps = zone::mod_maps_of(root);
    let folders: Vec<PathBuf> = disk::sorted_entries(&maps)
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();
    if folders.is_empty() {
        return;
    }
    rows.push(Row::labeled(
        0,
        NodeKind::Root,
        zone::MOD_MAPS_FOLDER.join("/"),
        &maps,
    ));
    for folder in folders {
        rows.push(Row::new(1, NodeKind::Folder, folder.clone()));
        rows.extend(
            disk::sorted_entries(&folder)
                .into_iter()
                .filter(|path| {
                    path.is_file() && platform::has_extension(path, zone::FASTFILE_EXTENSION)
                })
                .map(|path| Row {
                    loose: true,
                    ..Row::new(2, NodeKind::Zone, path)
                }),
        );
    }
}

#[derive(Default)]
struct CascFolder {
    label: String,
    folders: BTreeMap<String, CascFolder>,
    files: Vec<String>,
}

pub fn push_casc_zones(zones: &Path, names: &[String], rows: &mut Vec<Row>) {
    let mut top = CascFolder::default();
    for name in names {
        let mut parts: Vec<&str> = name
            .split(['/', '\\'])
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() > 1 && parts[0].eq_ignore_ascii_case(zone::ZONE_FOLDER) {
            parts.remove(0);
        }
        let Some((file, folders)) = parts.split_last() else {
            continue;
        };
        let mut folder = &mut top;
        for label in folders {
            folder = folder
                .folders
                .entry(label.to_lowercase())
                .or_insert_with(|| CascFolder {
                    label: label.to_string(),
                    ..CascFolder::default()
                });
        }
        folder.files.push(file.to_string());
    }
    push_casc_folder(top, zones, 1, rows);
}

fn push_casc_folder(folder: CascFolder, path: &Path, depth: u8, rows: &mut Vec<Row>) {
    for child in folder.folders.into_values() {
        let child_path = path.join(&child.label);
        rows.push(Row::new(depth, NodeKind::Folder, child_path.clone()));
        push_casc_folder(child, &child_path, depth.saturating_add(1), rows);
    }
    let mut files = folder.files;
    files.sort_by_key(|file| file.to_lowercase());
    files.dedup();
    rows.extend(
        files
            .into_iter()
            .map(|file| Row::new(depth, NodeKind::Zone, path.join(file))),
    );
}
