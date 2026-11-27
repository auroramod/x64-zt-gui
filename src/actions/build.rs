use super::{Environment, game_folder};
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Job, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use crate::zonetool::{Command, Invocation};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const IGNORE_ROW: &str = "ignore";
const ASSET_LIST_SOURCES: [&str; 3] = ["zonetool_paths", zone::DUMP_FOLDER, zone::EXPORT_FOLDER];
const OUTPUT_FOLDERS: [&str; 2] = [zone::ZONE_FOLDER, "output"];
const MODIFIED_TIME_SLACK: Duration = Duration::from_secs(2);

pub fn build_zone(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    zone: &str,
) -> Result<Job, String> {
    let root = game_folder(settings, game)?;
    let title = format!("Build Zone {zone}");
    let is_map =
        game == Game::H1 && (zone::has_map_entities(&root, zone) || zone::is_load_zone(zone));
    let output = Output {
        root: root.clone(),
        zone: zone.to_string(),
        built_after: SystemTime::now() - MODIFIED_TIME_SLACK,
        moves_to_usermaps: is_map && settings.move_to_usermaps,
    };
    let lists = IgnoreLists {
        settings: settings.clone(),
        exe: environment.exe.clone(),
        game,
        root: root.clone(),
        zone: zone.to_string(),
    };
    let build = Invocation::new(settings, game, &root).arguments(Command::BuildZone {
        zone,
        uncompressed: false,
    });
    let steps = vec![
        Step::planning("Prepare ignore lists", move |context| {
            Ok(lists.prepare(context))
        }),
        environment.run(title.clone(), build, &root),
        Step::native("Place output", move |context| {
            output.place(context)?;
            context.after.refresh.push(game);
            Ok(())
        }),
    ];
    Ok(environment.job(settings, title, steps))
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

struct Output {
    root: PathBuf,
    zone: String,
    built_after: SystemTime,
    moves_to_usermaps: bool,
}

impl Output {
    fn place(&self, context: &mut Context) -> Result<(), String> {
        let zone = &self.zone;
        let fastfile = zone::fastfile(zone);
        let built_in = OUTPUT_FOLDERS
            .iter()
            .map(|folder| self.root.join(folder))
            .find(|folder| self.is_fresh(&folder.join(&fastfile)))
            .ok_or_else(|| format!("No {fastfile} was written"))?;
        if self.moves_to_usermaps {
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
        if self.is_fresh(&built_in.join(&pak)) {
            disk::move_path(&built_in.join(&pak), &usermap.join(&pak)).map_err(failed)?;
        } else if !zone::is_load_zone(zone) {
            let _ = std::fs::remove_file(usermap.join(&pak));
        }
        disk::move_path(&built_in.join(&fastfile), &usermap.join(&fastfile)).map_err(failed)
    }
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
