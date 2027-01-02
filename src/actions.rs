mod build;
mod cache;
pub mod client;
mod convert;
mod export;
mod load_zone;
mod map_zones;
mod preview;
mod tools;
mod transient;
mod usermap;
mod weapon_port;

pub use build::build_zone;
pub use cache::{CacheItem, cache_items, clear_cache};
pub use convert::auto_convert;
pub use export::{dump_map, export};
pub use tools::run_tool;
pub use transient::{TransientPlan, build_transient, plan_transient};
pub use weapon_port::port_weapon;

use crate::game::Game;
use crate::job::{Job, Step};
use crate::settings::Settings;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Environment {
    pub exe: PathBuf,
    pub log_folder: Option<PathBuf>,
}

impl Environment {
    fn job(&self, settings: &Settings, title: impl Into<String>, steps: Vec<Step>) -> Job {
        Job {
            title: title.into(),
            steps,
            log_folder: self.log_folder.clone(),
            runner: settings.runner.clone(),
        }
    }

    fn run(
        &self,
        title: impl Into<String>,
        arguments: Vec<String>,
        working_directory: &Path,
    ) -> Step {
        Step::Run {
            title: title.into(),
            exe: self.exe.clone(),
            arguments,
            working_directory: working_directory.to_path_buf(),
        }
    }
}

fn game_folder(settings: &Settings, game: Game) -> Result<PathBuf, String> {
    settings
        .game_folder(game)
        .ok_or_else(|| format!("{} game path is not set or does not exist.", game.label()))
}
