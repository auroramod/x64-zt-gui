use super::{Environment, game_folder, load_zone, map_zones};
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Job, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use crate::zonetool::{Command, Invocation, ZoneTool};
use std::path::{Path, PathBuf};

const MOST_LISTED_NAMES: usize = 3;

pub fn export(
    settings: &Settings,
    environment: &Environment,
    source: Game,
    target: Game,
    zones: &[String],
) -> Result<Job, String> {
    let steps = export_steps(settings, environment, source, target, zones, false)?;
    Ok(environment.job(settings, title(source, zones), steps))
}

pub(super) fn title(source: Game, zones: &[String]) -> String {
    format!("Export {} {}", source.label(), listed(zones))
}

pub(super) fn listed(zones: &[String]) -> String {
    if zones.len() > MOST_LISTED_NAMES {
        format!("{} zones", zones.len())
    } else {
        zones
            .iter()
            .map(|zone| zone::name_of(Path::new(zone)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub(super) fn export_steps(
    settings: &Settings,
    environment: &Environment,
    source: Game,
    target: Game,
    zones: &[String],
    as_map: bool,
) -> Result<Vec<Step>, String> {
    let source_root = game_folder(settings, source)?;
    let target_root = game_folder(settings, target)?;
    let invocation =
        Invocation::new(settings, source, &source_root).converting_to(target, &target_root);
    let generates_csv = settings.generate_csv;
    let bulk = zones.len() > 1;
    let names: Vec<String> = zones
        .iter()
        .map(|zone| zone::name_of(Path::new(zone)))
        .collect();
    let listed = listed(zones);
    let destination = if source == target {
        "(dump only)".to_string()
    } else {
        format!("to {}", target.label())
    };

    let mut steps = vec![announce(
        "Export",
        format!("Exporting {} {listed} {destination}", source.label()),
    )];
    for (zone, name) in zones.iter().zip(names) {
        if settings.build_cache && zone::dump_folder_name(&name) == name {
            let (root, name) = (target_root.clone(), name.clone());
            steps.push(Step::native("Reuse cache", move |context| {
                reuse_last_dump(context, &root, &name);
                Ok(())
            }));
        }
        let as_map = as_map && source != target && source.info().dumps_maps;
        let command = if as_map || dumps_map(source, target, &source_root, zone) {
            Command::DumpMap { map: &name }
        } else {
            Command::DumpZone { zone }
        };
        steps.push(environment.run(
            format!("Export {name}"),
            invocation.arguments(command),
            &target_root,
        ));
        let load_source = load_zone::source_of(source, target, &source_root, zone);
        if let Some(load) = &load_source {
            steps.push(environment.run(
                format!("Export {name} load zone"),
                invocation.arguments(Command::DumpZone { zone: load }),
                &target_root,
            ));
        }
        let root = target_root.clone();
        let generates_map_csv = generates_csv && writes_no_build_csv(source, target);
        let generate = Invocation::new(settings, target, &target_root).arguments(Command::Tool {
            tool: ZoneTool::GenerateCsv,
            zone: &name,
        });
        let exe = environment.exe.clone();
        steps.push(Step::planning("Move dump", move |context| {
            move_dump(&root, &name)?;
            context.after.refresh.push(target);
            if !generates_csv {
                return Ok(Vec::new());
            }
            if source != target && !zone::is_load_zone(&name) {
                load_zone::collect(context, &root, target, &name)?;
                if target == Game::T10 {
                    map_zones::collect(context, &root, &name)?;
                }
            }
            if !generates_map_csv || !zone::has_map_entities(&root, &name) {
                if let Some(csv) = copy_csv(context, &root, &name)?
                    && !bulk
                {
                    context.after.select = Some((target, csv));
                }
                return Ok(Vec::new());
            }
            context.log(
                Kind::Plain,
                format!(
                    "The {} to {} converter writes no build CSV, generating {} from the export",
                    source.label(),
                    target.label(),
                    zone::csv(&name)
                ),
            );
            let selected = zone::source_csv(&root, &name);
            Ok(vec![
                Step::Run {
                    title: format!("Generate CSV {name}"),
                    exe,
                    arguments: generate,
                    working_directory: root.clone(),
                },
                Step::native("Select CSV", move |context| {
                    if selected.is_file() && !bulk {
                        context.after.select = Some((target, selected));
                    }
                    context.after.refresh.push(target);
                    Ok(())
                }),
            ])
        }));
    }
    let export_folder = target_root.join(zone::EXPORT_FOLDER);
    let exports = platform::path_text(&export_folder);
    let message = format!("Exported {listed} to {exports}");
    steps.push(Step::native("Exported", move |context| {
        context.log(Kind::Plain, message);
        if bulk {
            context.after.reveal = Some(export_folder);
        }
        Ok(())
    }));
    Ok(steps)
}

pub fn dump_map(
    settings: &Settings,
    environment: &Environment,
    source: Game,
    target: Game,
    map: &str,
) -> Result<Job, String> {
    let source_root = game_folder(settings, source)?;
    let target_root = game_folder(settings, target)?;
    let title = format!("Dump map {map}");
    let arguments = Invocation::new(settings, source, &source_root)
        .converting_to(target, &target_root)
        .arguments(Command::DumpMap { map });
    let steps = vec![environment.run(title.clone(), arguments, &target_root)];
    Ok(environment.job(settings, title, steps))
}

fn announce(title: &str, message: String) -> Step {
    Step::native(title, move |context| {
        context.log(Kind::Plain, message);
        Ok(())
    })
}

fn reuse_last_dump(context: &mut Context, root: &Path, zone: &str) {
    let dump = zone::dump_of(root, zone);
    let export = zone::export_of(root, zone);
    let is_cached = export.join(zone::BUILD_CACHE_MARKER).is_file();
    if !dump.exists() && is_cached && disk::move_path(&export, &dump).is_ok() {
        context.log(Kind::Plain, format!("Reusing the last dump of {zone}"));
    }
}

pub(super) fn dumps_map(source: Game, target: Game, root: &Path, zone: &str) -> bool {
    source != target && source.info().dumps_maps && zone::has_load_zone(root, zone)
}

fn writes_no_build_csv(source: Game, target: Game) -> bool {
    target == Game::Iw7 && matches!(source, Game::Iw3 | Game::Iw4 | Game::Iw5)
}

fn move_dump(root: &Path, zone: &str) -> Result<(), String> {
    let dump = zone::dump_of(root, zone);
    if !dump.is_dir() {
        return Err(format!("zonetool wrote no {}", platform::path_text(&dump)));
    }
    disk::move_path(&dump, &zone::export_of(root, zone))
        .map_err(|error| format!("Failed to move the dump of {zone}: {error}"))
}

fn copy_csv(context: &mut Context, root: &Path, zone: &str) -> Result<Option<PathBuf>, String> {
    let export = zone::export_of(root, zone);
    let Some(dumped_csv) = [
        export.join(zone::csv(zone)),
        export.join(zone::SOURCE_FOLDER).join(zone::csv(zone)),
    ]
    .into_iter()
    .find(|csv| csv.is_file()) else {
        return Ok(None);
    };
    let source_csv = zone::source_csv(root, zone);
    disk::copy_path(&dumped_csv, &source_csv)
        .map_err(|error| format!("Failed to copy {}: {error}", zone::csv(zone)))?;
    context.log(
        Kind::Plain,
        format!("Wrote {}", platform::path_text(&source_csv)),
    );
    Ok(Some(source_csv))
}
