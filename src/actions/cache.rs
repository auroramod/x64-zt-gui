use super::Environment;
use crate::disk;
use crate::game::Game;
use crate::job::{Job, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use std::path::PathBuf;

const TITLE: &str = "Clear build cache";
const SHARED_CACHE_FOLDER: &str = "zonetool";
const CACHED_FOLDERS: [&str; 2] = [zone::DUMP_FOLDER, zone::EXPORT_FOLDER];

pub struct CacheItem {
    pub path: PathBuf,
    pub bytes: u64,
}

impl CacheItem {
    fn measure(path: PathBuf) -> CacheItem {
        CacheItem {
            bytes: disk::size_of(&path),
            path,
        }
    }
}

pub fn cache_items(settings: &Settings, game: Game) -> Vec<CacheItem> {
    let shared = shared_cache_folder()
        .map(|folder| folder.join(game.name()))
        .filter(|folder| folder.is_dir());
    let markers = settings.game_folder(game).into_iter().flat_map(|root| {
        CACHED_FOLDERS
            .iter()
            .flat_map(move |folder| disk::find_named(&root.join(folder), zone::BUILD_CACHE_MARKER))
    });
    shared
        .into_iter()
        .chain(markers)
        .map(CacheItem::measure)
        .collect()
}

fn shared_cache_folder() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join(SHARED_CACHE_FOLDER))
}

pub fn clear_cache(settings: &Settings, environment: &Environment, paths: Vec<PathBuf>) -> Job {
    let clear = Step::native(TITLE, move |context| {
        let mut freed = 0;
        for path in paths {
            freed += disk::size_of(&path);
            if let Err(error) = disk::remove(&path) {
                context.log(
                    Kind::Warning,
                    format!("Could not delete {}: {error}", platform::path_text(&path)),
                );
            }
        }
        context.log(Kind::Plain, format!("Freed {}", disk::size_text(freed)));
        Ok(())
    });
    environment.job(settings, TITLE, vec![clear])
}
