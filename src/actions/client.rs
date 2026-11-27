use super::{Environment, build_zone, game_folder};
use crate::disk;
use crate::game::Game;
use crate::job::{self, Job, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use std::path::{Path, PathBuf};

const MULTIPLAYER: &str = "-multiplayer";
const SINGLEPLAYER: &str = "-singleplayer";
const GENERATE_PROBES: [&str; 6] = [
    "+set",
    "r_reflectionProbeGenerate",
    "1",
    "+set",
    "r_reflectionProbeGenerateExit",
    "1",
];
const ENABLE_CHEATS: [&str; 3] = ["+set", "sv_cheats", "1"];
const ENABLE_DEVELOPER: [&str; 6] = ["+set", "developer", "1", "+set", "developer_script", "1"];
const IMAGE_FOLDER: &str = "images";
const PROBE_PREFIX: &str = "_reflection_probe";
const PROBE_EXTENSION: &str = "dds";

pub struct ModClient {
    game: Game,
    pub executable: &'static str,
    compiled_image_extension: &'static str,
    chooses_mode: bool,
}

const H1: ModClient = ModClient {
    game: Game::H1,
    executable: "h1-mod.exe",
    compiled_image_extension: "h1Image",
    chooses_mode: true,
};

const IW7: ModClient = ModClient {
    game: Game::Iw7,
    executable: "iw7-mod.exe",
    compiled_image_extension: "iw7Image",
    chooses_mode: false,
};

pub fn for_game(game: Game) -> Option<&'static ModClient> {
    match game {
        Game::H1 => Some(&H1),
        Game::Iw7 => Some(&IW7),
        _ => None,
    }
}

struct Launch {
    root: PathBuf,
    exe: PathBuf,
}

impl ModClient {
    pub fn is_installed(&self, root: &Path) -> bool {
        root.join(self.executable).is_file()
    }

    fn launch(&self, settings: &Settings, zone: &str, action: &str) -> Result<Launch, String> {
        let root = game_folder(settings, self.game)?;
        let exe = root.join(self.executable);
        if !exe.is_file() {
            return Err(format!(
                "{} not found at {}",
                self.executable,
                platform::path_text(&exe)
            ));
        }
        if !zone::is_built(&root, zone) {
            return Err(format!(
                "You must build the zone before you can use {action} for {zone}"
            ));
        }
        Ok(Launch { root, exe })
    }

    fn mode(&self, zone: &str) -> Option<&'static str> {
        match (self.chooses_mode, zone::is_multiplayer(zone)) {
            (false, _) => None,
            (true, true) => Some(MULTIPLAYER),
            (true, false) => Some(SINGLEPLAYER),
        }
    }

    pub fn compile_reflections(
        &self,
        settings: &Settings,
        environment: &Environment,
        zone: &str,
    ) -> Result<Job, String> {
        let launch = self.launch(settings, zone, "Compile Reflections")?;
        let rebuild = settings.rebuild_after_reflections;
        let title = if rebuild {
            format!("Compile Reflections & Build {zone}")
        } else {
            format!("Compile Reflections {zone}")
        };
        let arguments = self
            .mode(zone)
            .into_iter()
            .chain(GENERATE_PROBES)
            .map(String::from)
            .chain(extra_arguments(settings))
            .chain(["+map".into(), zone.into()])
            .collect();
        let build_steps = if rebuild {
            build_zone(settings, environment, self.game, zone)?.steps
        } else {
            Vec::new()
        };
        let (root, zone) = (launch.root.clone(), zone.to_string());
        let compiled = self.compiled_image_extension;
        let mut steps = vec![
            Step::Run {
                title: title.clone(),
                exe: launch.exe,
                arguments,
                working_directory: launch.root,
            },
            Step::native("Move reflection probes", move |context| {
                move_reflection_probes(&root, &zone, compiled)?;
                if !rebuild {
                    context.log(
                        Kind::Plain,
                        "Build your zone again to see the generated reflection probes",
                    );
                }
                Ok(())
            }),
        ];
        steps.extend(build_steps);
        Ok(environment.job(settings, title, steps))
    }

    pub fn run_map(&self, settings: &Settings, zone: &str) -> Result<String, String> {
        let launch = self.launch(settings, zone, "Run Map")?;
        let arguments = self.run_map_arguments(settings, zone);
        job::start_detached(&launch.exe, &arguments, &launch.root, &settings.runner)?;
        Ok(format!("Launching map {zone}"))
    }

    fn run_map_arguments(&self, settings: &Settings, zone: &str) -> Vec<String> {
        let map_command = if settings.cheats { "+devmap" } else { "+map" };
        let cheats = ENABLE_CHEATS.into_iter().filter(|_| settings.cheats);
        let developer = ENABLE_DEVELOPER.into_iter().filter(|_| settings.developer);
        self.mode(zone)
            .into_iter()
            .chain(cheats)
            .chain(developer)
            .map(String::from)
            .chain(extra_arguments(settings))
            .chain([map_command.into(), zone.into()])
            .collect()
    }
}

fn extra_arguments(settings: &Settings) -> impl Iterator<Item = String> + '_ {
    settings.run_arguments.split_whitespace().map(String::from)
}

fn is_probe(path: &Path, compiled_extension: &str) -> bool {
    platform::file_name(path).starts_with(PROBE_PREFIX)
        && (platform::has_extension(path, PROBE_EXTENSION)
            || platform::has_extension(path, compiled_extension))
}

fn move_reflection_probes(root: &Path, zone: &str, compiled_extension: &str) -> Result<(), String> {
    let dumped = zone::dump_of(root, zone).join(IMAGE_FOLDER);
    let images = zone::export_of(root, zone).join(IMAGE_FOLDER);
    if let Some(missing) = [&dumped, &images]
        .into_iter()
        .find(|folder| !folder.is_dir())
    {
        return Err(format!(
            "Required folder does not exist: {}",
            platform::path_text(missing)
        ));
    }
    let probes: Vec<PathBuf> = disk::sorted_entries(&dumped)
        .into_iter()
        .filter(|path| is_probe(path, compiled_extension))
        .collect();
    if !probes
        .iter()
        .any(|path| platform::has_extension(path, PROBE_EXTENSION))
    {
        return Err(format!(
            "No {PROBE_PREFIX}*.{PROBE_EXTENSION} files found in {}",
            platform::path_text(&dumped)
        ));
    }
    for probe in &probes {
        let name = platform::file_name(probe);
        disk::move_path(probe, &images.join(&name))
            .map_err(|error| format!("Failed to move file: {name}: {error}"))?;
    }
    for probe in probes
        .iter()
        .filter(|path| platform::has_extension(path, PROBE_EXTENSION))
    {
        let compiled_source = probe.with_extension(compiled_extension);
        if probes.contains(&compiled_source) {
            continue;
        }
        let stale = images
            .join(platform::file_name(probe))
            .with_extension(compiled_extension);
        if stale.exists() {
            std::fs::remove_file(&stale).map_err(|error| {
                format!(
                    "Failed to delete file: {}: {error}",
                    platform::path_text(&stale)
                )
            })?;
        }
    }
    Ok(())
}
