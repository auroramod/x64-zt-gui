use crate::game::Game;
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
