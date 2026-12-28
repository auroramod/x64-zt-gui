use crate::game::Game;
use std::path::{Path, PathBuf};

pub const SOURCE_FOLDER: &str = "zone_source";
pub const ZONE_FOLDER: &str = "zone";
pub const DUMP_FOLDER: &str = "dump";
pub const EXPORT_FOLDER: &str = "zonetool";
pub const USERMAP_FOLDER: &str = "usermaps";
pub const ASSET_LIST_FOLDER: &str = "assetlist";
pub const BUILD_CACHE_MARKER: &str = ".zonetool_cache";
pub const MOD_MAPS_FOLDER: [&str; 3] = ["mods", "mw120r", "maps"];

pub const FASTFILE_EXTENSION: &str = "ff";
pub const PAK_EXTENSION: &str = "pak";
pub const CSV_EXTENSION: &str = "csv";
pub const DDS_EXTENSION: &str = "dds";
pub const ARENA_EXTENSION: &str = "arena";

pub const LANGUAGE_FOLDERS: [&str; 8] = [
    "english", "french", "german", "spanish", "japanese", "russian", "italian", "dlc",
];

const LOAD_SUFFIX: &str = "_load";
const LOAD_PREFIX: &str = "load_";
const MULTIPLAYER_PREFIX: &str = "mp_";
const COOPERATIVE_PREFIX: &str = "cp_";
const TRANSIENT_SUFFIX: &str = "_tr";
const PREVIEW_SUFFIX: &str = "_preview";
const WEAPON_MODEL_PREFIXES: [&str; 2] = ["mp_wm_", "mp_vm_"];
const WEAPON_MODEL_DUMP: &str = "weapon_models";
const TRANSIENT_DUMP: &str = "transient_assets";

pub fn fastfile(zone: &str) -> String {
    format!("{zone}.{FASTFILE_EXTENSION}")
}

pub fn pak(zone: &str) -> String {
    format!("{zone}.{PAK_EXTENSION}")
}

pub fn csv(zone: &str) -> String {
    format!("{zone}.{CSV_EXTENSION}")
}

pub fn load_zone(map: &str) -> String {
    format!("{map}{LOAD_SUFFIX}")
}

pub fn is_load_zone(zone: &str) -> bool {
    zone.ends_with(LOAD_SUFFIX) || zone.starts_with(LOAD_PREFIX)
}

pub fn load_zone_of(game: Game, map: &str) -> String {
    if game.keeps_map_info_in_load_zone() {
        format!("{LOAD_PREFIX}{map}")
    } else {
        load_zone(map)
    }
}

pub fn has_load_zone(root: &Path, zone: &str) -> bool {
    find_load_zone(root, zone).is_some()
}

pub fn find_load_zone(root: &Path, zone: &str) -> Option<PathBuf> {
    let load = fastfile(&load_zone(&name_of(Path::new(zone))));
    let zones = root.join(ZONE_FOLDER);
    std::iter::once(Path::new(zone).with_file_name(&load))
        .filter(|path| path.is_absolute())
        .chain(std::iter::once(zones.join(&load)))
        .chain(
            LANGUAGE_FOLDERS
                .iter()
                .map(|language| zones.join(language).join(&load)),
        )
        .find(|path| path.is_file())
}

pub fn is_transient(zone: &str) -> bool {
    zone.ends_with(TRANSIENT_SUFFIX)
}

pub fn preview(map: &str) -> String {
    format!("{map}{PREVIEW_SUFFIX}.{DDS_EXTENSION}")
}

pub fn arena(map: &str) -> String {
    format!("{map}.{ARENA_EXTENSION}")
}

pub fn usermap_of(root: &Path, zone: &str) -> PathBuf {
    usermap_folder(root, usermap_name(zone))
}

pub fn usermap_folder(root: &Path, name: &str) -> PathBuf {
    root.join(USERMAP_FOLDER).join(name)
}

pub fn is_multiplayer(zone: &str) -> bool {
    zone.starts_with(MULTIPLAYER_PREFIX)
}

pub fn is_cooperative(zone: &str) -> bool {
    zone.starts_with(COOPERATIVE_PREFIX)
}

pub fn usermap_name(zone: &str) -> &str {
    zone.strip_suffix(LOAD_SUFFIX)
        .or_else(|| zone.strip_prefix(LOAD_PREFIX))
        .unwrap_or(zone)
}

pub fn dump_folder_name(zone: &str) -> &str {
    if WEAPON_MODEL_PREFIXES
        .iter()
        .any(|prefix| zone.starts_with(prefix))
    {
        WEAPON_MODEL_DUMP
    } else if is_transient(zone) {
        TRANSIENT_DUMP
    } else {
        zone
    }
}

pub fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn mod_maps_of(root: &Path) -> PathBuf {
    MOD_MAPS_FOLDER
        .iter()
        .fold(root.to_path_buf(), |folder, part| folder.join(part))
}

pub fn source_csv(root: &Path, zone: &str) -> PathBuf {
    root.join(SOURCE_FOLDER).join(csv(zone))
}

pub fn dump_of(root: &Path, zone: &str) -> PathBuf {
    root.join(DUMP_FOLDER).join(dump_folder_name(zone))
}

pub fn export_of(root: &Path, zone: &str) -> PathBuf {
    root.join(EXPORT_FOLDER).join(zone)
}

pub fn has_map_entities(root: &Path, zone: &str) -> bool {
    let export = export_of(root, zone);
    has_hashed_map_entities(&export)
        || [
            "maps",
            "maps/mp",
            "maps/cp",
            "map_ents/maps",
            "map_ents/maps/mp",
        ]
        .iter()
        .any(|folder| {
            ["ents", "mapents"].iter().any(|extension| {
                export
                    .join(folder)
                    .join(format!("{zone}.d3dbsp.{extension}"))
                    .exists()
            })
        })
}

fn has_hashed_map_entities(export: &Path) -> bool {
    std::fs::read_dir(export.join("mapents")).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "mapentsb")
        })
    })
}

pub fn is_built(root: &Path, zone: &str) -> bool {
    let file = fastfile(zone);
    let zones = root.join(ZONE_FOLDER);
    zones.join(&file).exists()
        || LANGUAGE_FOLDERS
            .iter()
            .any(|language| zones.join(language).join(&file).exists())
        || usermap_of(root, zone).join(&file).exists()
}
