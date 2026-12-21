use crate::disk;
use crate::game::Game;
use crate::platform;
use crate::zone;
use std::path::{Path, PathBuf};

const STEAM_APPS: &str = "steamapps";
const LIBRARY_INDEX: &str = "libraryfolders.vdf";
const LIBRARY_PATH_KEY: &str = "path";
const WINDOWS_PROGRAM_FOLDERS: [&str; 2] = ["ProgramFiles(x86)", "ProgramFiles"];
const WINDOWS_DRIVE_FOLDERS: [&str; 4] = [
    "Program Files (x86)\\Steam",
    "Program Files\\Steam",
    "SteamLibrary",
    "Steam",
];
const WORKSHOP_FOLDERS: [&str; 2] = ["workshop", "content"];
const WORKSHOP_INFO: &str = "workshop.json";
const WORKSHOP_TITLE_KEYS: [&str; 2] = ["Title", "FolderName"];
const LANGUAGE_PREFIXES: [&str; 15] = [
    "bp", "ea", "en", "es", "fj", "fr", "ge", "it", "ja", "ko", "pl", "po", "ru", "sc", "tc",
];
const HOME_FOLDERS: [&str; 3] = [
    ".steam/steam",
    ".local/share/Steam",
    "Library/Application Support/Steam",
];

pub fn installed_games() -> Vec<(Game, PathBuf)> {
    let libraries = libraries();
    Game::ALL
        .into_iter()
        .filter_map(|game| {
            let folder = game.info().steam_folder?;
            libraries
                .iter()
                .map(|library| library.join(STEAM_APPS).join("common").join(folder))
                .find(|install| install.is_dir())
                .map(|install| (game, install))
        })
        .collect()
}

fn libraries() -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for root in install_roots().into_iter().filter(|root| root.is_dir()) {
        if let Ok(index) = std::fs::read_to_string(root.join(STEAM_APPS).join(LIBRARY_INDEX)) {
            libraries.extend(indexed_libraries(&index));
        }
        libraries.push(root);
    }
    libraries.retain(|library| library.is_dir());
    libraries.sort();
    libraries.dedup();
    libraries
}

fn install_roots() -> Vec<PathBuf> {
    if !cfg!(windows) {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        return home
            .iter()
            .flat_map(|home| HOME_FOLDERS.iter().map(|folder| home.join(folder)))
            .collect();
    }
    let program_folders = WINDOWS_PROGRAM_FOLDERS
        .iter()
        .filter_map(std::env::var_os)
        .map(|folder| Path::new(&folder).join("Steam"));
    let drive_folders = ('C'..='Z')
        .map(|letter| PathBuf::from(format!("{letter}:\\")))
        .filter(|drive| drive.exists())
        .flat_map(|drive| {
            WINDOWS_DRIVE_FOLDERS
                .iter()
                .map(move |folder| drive.join(folder))
        });
    program_folders.chain(drive_folders).collect()
}

fn indexed_libraries(index: &str) -> impl Iterator<Item = PathBuf> + '_ {
    index.lines().filter_map(|line| {
        let mut quoted = line.split('"').skip(1).step_by(2);
        let (key, value) = (quoted.next()?, quoted.next()?);
        (key == LIBRARY_PATH_KEY).then(|| PathBuf::from(value.replace("\\\\", "\\")))
    })
}

pub struct WorkshopItem {
    pub title: String,
    pub folder: PathBuf,
}

pub fn workshop_folder(game: Game, install: &Path) -> Option<PathBuf> {
    let app = game.workshop_app()?;
    let steam_apps = install.parent()?.parent()?;
    let folder = WORKSHOP_FOLDERS
        .iter()
        .fold(steam_apps.to_path_buf(), |folder, part| folder.join(part))
        .join(app);
    folder.is_dir().then_some(folder)
}

pub fn workshop_items(folder: &Path) -> Vec<WorkshopItem> {
    let mut items: Vec<WorkshopItem> = disk::sorted_entries(folder)
        .into_iter()
        .filter(|path| path.is_dir())
        .map(|folder| WorkshopItem {
            title: workshop_title(&folder),
            folder,
        })
        .collect();
    items.sort_by_key(|item| item.title.to_lowercase());
    items
}

fn workshop_title(folder: &Path) -> String {
    let id = platform::file_name(folder);
    let info = std::fs::read(folder.join(WORKSHOP_INFO))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let titled = info.as_ref().and_then(|info| {
        WORKSHOP_TITLE_KEYS.iter().find_map(|key| {
            info.get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|title| !title.is_empty())
        })
    });
    let name = titled
        .map(str::to_string)
        .or_else(|| main_zone(folder))
        .unwrap_or_else(|| id.clone());
    if name == id {
        name
    } else {
        format!("{name} ({id})")
    }
}

fn main_zone(folder: &Path) -> Option<String> {
    disk::sorted_entries(folder)
        .into_iter()
        .filter(|path| path.is_file() && platform::has_extension(path, zone::FASTFILE_EXTENSION))
        .map(|path| zone::name_of(&path))
        .find(|name| !is_language_zone(name))
}

fn is_language_zone(name: &str) -> bool {
    name.split_once('_')
        .is_some_and(|(prefix, _)| LANGUAGE_PREFIXES.contains(&prefix))
}
