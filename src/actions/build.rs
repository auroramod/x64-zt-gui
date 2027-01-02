use super::{Environment, game_folder, load_zone, map_zones, usermap};
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Job, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use crate::zonetool::{Command, Invocation};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const IGNORE_ROW: &str = "ignore";
const ASSET_LIST_SOURCES: [&str; 3] = ["zonetool_paths", zone::DUMP_FOLDER, zone::EXPORT_FOLDER];
const OUTPUT_FOLDERS: [&str; 2] = [zone::ZONE_FOLDER, "output"];
const MODIFIED_TIME_SLACK: Duration = Duration::from_secs(2);
const MOD_MAP_COMPANION_PREFIXES: [&str; 4] = ["eng_", "srv_", "techsets_", "ww_"];
const MOD_MAP_MANIFEST: &str = "map.json";
const MAP_PREFIXES: [&str; 2] = ["mp_", "cp_"];

pub fn build_zone(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    zone: &str,
) -> Result<Job, String> {
    let steps = build_steps(settings, environment, game, zone, false)?;
    Ok(environment.job(settings, format!("Build Zone {zone}"), steps))
}

pub(super) fn build_steps(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    zone: &str,
    keep_in_zone: bool,
) -> Result<Vec<Step>, String> {
    let root = game_folder(settings, game)?;
    if game.keeps_map_info_in_load_zone() && zone::is_load_zone(zone) {
        return Ok(load_zone::map_info_steps(
            settings,
            environment,
            game,
            &root,
            zone,
        ));
    }
    let title = format!("Build Zone {zone}");
    let uncompressed = game == Game::Iw8;
    let is_map = zone::has_map_entities(&root, zone);
    let to_usermaps = game.builds_only_into_usermaps()
        || game.uses_usermaps()
            && settings.move_to_usermaps
            && !keep_in_zone
            && (is_map || zone::is_load_zone(zone));
    let placement = match game {
        _ if to_usermaps => Placement::Usermaps,
        Game::Iw8 if is_map => Placement::ModMaps,
        _ => Placement::Zone,
    };
    let companions: Vec<String> = if placement == Placement::ModMaps {
        MOD_MAP_COMPANION_PREFIXES
            .iter()
            .map(|prefix| format!("{prefix}{zone}"))
            .collect()
    } else {
        Vec::new()
    };
    let output = Output {
        root: root.clone(),
        zone: zone.to_string(),
        companions: companions.clone(),
        built_after: SystemTime::now() - MODIFIED_TIME_SLACK,
        placement,
    };
    let build = Invocation::new(settings, game, &root).arguments(Command::BuildZone {
        zone,
        uncompressed,
        in_usermaps: output.is_built_in_usermaps(),
    });
    let mut steps = vec![
        ignore_lists(settings, environment, game, &root, zone),
        environment.run(title.clone(), build, &root),
    ];
    if !companions.is_empty() {
        let (sources, missing) = (root.clone(), companions.clone());
        steps.push(Step::native("Prepare companion zones", move |context| {
            create_empty_sources(context, &sources, &missing)
        }));
    }
    let invocation = Invocation::new(settings, game, &root);
    steps.extend(companions.iter().map(|companion| {
        let arguments = invocation.arguments(Command::BuildZone {
            zone: companion,
            uncompressed,
            in_usermaps: false,
        });
        environment.run(format!("Build {companion}"), arguments, &root)
    }));
    steps.push(Step::native("Place output", move |context| {
        output.place(context)?;
        context.after.refresh.push(game);
        Ok(())
    }));
    if is_map && !matches!(game, Game::S2 | Game::Iw8) {
        steps.push(load_zone::after_map(
            settings,
            environment,
            game,
            &root,
            zone,
            keep_in_zone,
        ));
    }
    if placement == Placement::Usermaps && is_map {
        match game {
            Game::T10 => steps.push(map_zones::after_map(
                settings,
                environment,
                game,
                &root,
                zone,
            )),
            Game::S2 if settings.usermap_preview => {
                steps.extend(usermap::s2_extras(settings, environment, &root, zone));
            }
            Game::Iw7 => steps.push(usermap::iw7_extras(&root, zone)),
            _ => {}
        }
    }
    Ok(steps)
}

pub(super) fn ignore_lists(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    root: &Path,
    zone: &str,
) -> Step {
    let lists = IgnoreLists {
        settings: settings.clone(),
        exe: environment.exe.clone(),
        game,
        root: root.to_path_buf(),
        zone: zone.to_string(),
    };
    Step::planning("Prepare ignore lists", move |context| {
        Ok(lists.prepare(context))
    })
}

pub(super) fn create_empty_sources(
    context: &mut Context,
    root: &Path,
    zones: &[String],
) -> Result<(), String> {
    for zone in zones {
        let csv = zone::source_csv(root, zone);
        if csv.exists() {
            continue;
        }
        std::fs::write(&csv, "")
            .map_err(|error| format!("Could not write {}: {error}", platform::path_text(&csv)))?;
        context.log(
            Kind::Plain,
            format!("Created empty {}", platform::path_text(&csv)),
        );
    }
    Ok(())
}

struct IgnoreLists {
    settings: Settings,
    exe: PathBuf,
    game: Game,
    root: PathBuf,
    zone: String,
}

impl IgnoreLists {
    fn prepare(self, context: &mut Context) -> Vec<Step> {
        let mut steps = Vec::new();
        for list_zone in self.missing(context) {
            context.log(
                Kind::Plain,
                format!(
                    "Asset list for {list_zone} is missing, dumping {list_zone} once to create it"
                ),
            );
            let dump = Invocation::new(&self.settings, self.game, &self.root)
                .arguments(Command::DumpAssetList { zone: &list_zone });
            steps.push(Step::Run {
                title: format!("Dump {list_zone}"),
                exe: self.exe.clone(),
                arguments: dump,
                working_directory: self.root.clone(),
            });
            let root = self.root.clone();
            steps.push(Step::native("Copy asset list", move |context| {
                if copy_asset_list(context, &root, &list_zone) {
                    Ok(())
                } else {
                    Err(format!("Failed to create asset list for {list_zone}"))
                }
            }));
        }
        steps
    }

    fn missing(&self, context: &mut Context) -> Vec<String> {
        let sources = self.root.join(zone::SOURCE_FOLDER);
        let csv = std::fs::read_to_string(sources.join(zone::csv(&self.zone))).unwrap_or_default();
        let list_prefix = format!("{}/", zone::ASSET_LIST_FOLDER);
        let mut missing: Vec<String> = Vec::new();
        for row in csv.lines() {
            let mut cells = row.split(',').map(str::trim);
            if cells.next() != Some(IGNORE_ROW) {
                continue;
            }
            let Some(list) = cells.next() else {
                continue;
            };
            let Some(list_zone) = list.strip_prefix(&list_prefix) else {
                continue;
            };
            if sources.join(zone::csv(list)).exists() {
                continue;
            }
            let already_missing = missing.iter().any(|zone| zone == list_zone);
            if !already_missing && !copy_asset_list(context, &self.root, list_zone) {
                missing.push(list_zone.to_string());
            }
        }
        missing
    }
}

fn copy_asset_list(context: &mut Context, root: &Path, list_zone: &str) -> bool {
    let file = zone::csv(list_zone);
    let target = root
        .join(zone::SOURCE_FOLDER)
        .join(zone::ASSET_LIST_FOLDER)
        .join(&file);
    let found = ASSET_LIST_SOURCES
        .iter()
        .map(|folder| (folder, root.join(folder).join(list_zone).join(&file)))
        .find(|(_, source)| source.exists());
    let Some((folder, source)) = found else {
        return false;
    };
    if disk::copy_path(&source, &target).is_err() {
        return false;
    }
    context.log(
        Kind::Plain,
        format!(
            "Created asset list {} from {folder}",
            platform::path_text(&target)
        ),
    );
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Placement {
    Zone,
    Usermaps,
    ModMaps,
}

struct Output {
    root: PathBuf,
    zone: String,
    companions: Vec<String>,
    built_after: SystemTime,
    placement: Placement,
}

#[derive(Serialize)]
struct MapManifest<'a> {
    id: &'a str,
    title: String,
}

impl Output {
    fn is_built_in_usermaps(&self) -> bool {
        self.placement == Placement::Usermaps && !zone::is_load_zone(&self.zone)
    }

    fn built_in(&self, fastfile: &str) -> Result<PathBuf, String> {
        OUTPUT_FOLDERS
            .iter()
            .map(|folder| self.root.join(folder))
            .find(|folder| self.is_fresh(&folder.join(fastfile)))
            .ok_or_else(|| format!("No {fastfile} was written"))
    }

    fn place(&self, context: &mut Context) -> Result<(), String> {
        let zone = &self.zone;
        let fastfile = zone::fastfile(zone);
        if self.is_built_in_usermaps() {
            let built = zone::usermap_of(&self.root, zone).join(&fastfile);
            if !self.is_fresh(&built) {
                return Err(format!("No {fastfile} was written"));
            }
            context.log(
                Kind::Plain,
                format!("Wrote {}", platform::path_text(&built)),
            );
            return Ok(());
        }
        let built_in = self.built_in(&fastfile)?;
        if self.placement == Placement::ModMaps {
            self.move_to_mod_maps(context)?;
        } else if self.placement == Placement::Usermaps {
            self.move_to_usermaps(&built_in)?;
            context.log(Kind::Plain, format!("Moved {zone} to usermaps"));
        } else if built_in.ends_with(zone::ZONE_FOLDER) {
            let written = platform::path_text(&built_in.join(&fastfile));
            context.log(Kind::Plain, format!("Wrote {written}"));
        } else {
            let target = zone_folder_of(&self.root, zone);
            for file in [fastfile, zone::pak(zone)] {
                let built = built_in.join(&file);
                if built.is_file() {
                    disk::move_path(&built, &target.join(&file)).map_err(|error| {
                        format!("Failed to move {zone} from output to zone: {error}")
                    })?;
                }
            }
            let moved_to = platform::path_text(&target);
            context.log(Kind::Plain, format!("Moved {zone} to {moved_to}"));
        }
        Ok(())
    }

    fn is_fresh(&self, file: &Path) -> bool {
        file.is_file()
            && file
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|modified| modified >= self.built_after)
    }

    fn move_to_usermaps(&self, built_in: &Path) -> Result<(), String> {
        let zone = &self.zone;
        let failed = |error| format!("Failed to move {zone} to usermaps: {error}");
        let usermap = self
            .root
            .join(zone::USERMAP_FOLDER)
            .join(zone::usermap_name(zone));
        let (fastfile, pak) = (zone::fastfile(zone), zone::pak(zone));
        if built_in.join(&pak).is_file() {
            disk::move_path(&built_in.join(&pak), &usermap.join(&pak)).map_err(failed)?;
        }
        disk::move_path(&built_in.join(&fastfile), &usermap.join(&fastfile)).map_err(failed)
    }

    fn move_to_mod_maps(&self, context: &mut Context) -> Result<(), String> {
        let zone = &self.zone;
        let folder = zone::mod_maps_of(&self.root).join(zone);
        let failed = |error| {
            format!(
                "Failed to move {zone} to {}: {error}",
                platform::path_text(&folder)
            )
        };
        for built in std::iter::once(zone).chain(&self.companions) {
            let fastfile = zone::fastfile(built);
            let source = self.built_in(&fastfile)?.join(&fastfile);
            disk::move_path(&source, &folder.join(&fastfile)).map_err(failed)?;
        }
        if load_zone::copy_preview(&self.root, zone, &folder)? {
            context.log(Kind::Plain, format!("Added the {zone} loading screen"));
        }
        let manifest = folder.join(MOD_MAP_MANIFEST);
        if !manifest.exists() {
            let text = serde_json::to_string_pretty(&MapManifest {
                id: zone,
                title: map_title(zone),
            })
            .map_err(|error| error.to_string())?;
            std::fs::write(&manifest, text).map_err(|error| {
                format!(
                    "Could not write {}: {error}",
                    platform::path_text(&manifest)
                )
            })?;
        }
        let _ = std::fs::remove_dir(self.root.join(zone::ZONE_FOLDER));
        context.log(
            Kind::Plain,
            format!("Installed {zone} to {}", platform::path_text(&folder)),
        );
        context.after.reveal = Some(folder);
        Ok(())
    }
}

pub(super) fn map_title(zone: &str) -> String {
    let name = MAP_PREFIXES
        .iter()
        .find_map(|prefix| zone.strip_prefix(prefix))
        .unwrap_or(zone);
    name.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn zone_folder_of(root: &Path, zone: &str) -> PathBuf {
    let zones = root.join(zone::ZONE_FOLDER);
    let fastfile = zone::fastfile(zone);
    if zones.join(&fastfile).exists() {
        return zones;
    }
    disk::find_named(&zones, &fastfile)
        .first()
        .and_then(|existing| existing.parent())
        .map_or(zones, Path::to_path_buf)
}
