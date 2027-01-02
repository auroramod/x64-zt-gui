use super::Environment;
use super::build::{build_steps, ignore_lists};
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use crate::zonetool::{Command, Invocation};
use std::path::{Path, PathBuf};

const PREVIEW: &str = "preview.rgba";

pub(super) fn source_of(source: Game, target: Game, root: &Path, map: &str) -> Option<String> {
    if source == target || zone::is_load_zone(&zone::name_of(Path::new(map))) {
        return None;
    }
    match (source, target) {
        (_, Game::S2 | Game::Iw8) | (Game::Iw7 | Game::T7, _) => None,
        (Game::T10, _) => {
            let name = zone::name_of(Path::new(map));
            let load = zone::fastfile(&zone::load_zone_of(source, &name));
            let built = zone::usermap_of(root, &name).join(load);
            built.is_file().then(|| platform::path_text(&built))
        }
        _ => zone::find_load_zone(root, map).map(|path| platform::path_text(&path)),
    }
}

pub(super) fn collect(
    context: &mut Context,
    root: &Path,
    game: Game,
    map: &str,
) -> Result<(), String> {
    let load = zone::load_zone_of(game, map);
    let failed = |error: std::io::Error| format!("Could not prepare {load}: {error}");
    let csv = zone::csv(&load);
    let source = zone::source_csv(root, &load);
    let dump = zone::dump_of(root, &load);
    let listed = zone::export_of(root, map).join(&csv);
    let dumped = [dump.join(&csv), dump.join(zone::SOURCE_FOLDER).join(&csv)]
        .into_iter()
        .find(|path| path.is_file());
    if let Some(dumped) = dumped {
        disk::copy_path(&dumped, &source).map_err(failed)?;
        disk::move_path(&dump, &zone::export_of(root, &load)).map_err(failed)?;
    } else if listed.is_file() {
        let rows = std::fs::read_to_string(&listed).map_err(failed)?;
        let text = format!("addpath,{}\\{map}\n{rows}", zone::EXPORT_FOLDER);
        std::fs::write(&source, text).map_err(failed)?;
    } else {
        return Ok(());
    }
    context.log(
        Kind::Plain,
        format!("Wrote {}", platform::path_text(&source)),
    );
    Ok(())
}

pub(super) fn after_map(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    root: &Path,
    map: &str,
    keep_in_zone: bool,
) -> Step {
    let (settings, environment) = (settings.clone(), environment.clone());
    let (root, map) = (root.to_path_buf(), map.to_string());
    Step::planning("Prepare load zone", move |context| {
        let load = zone::load_zone_of(game, &map);
        if !zone::source_csv(&root, &load).is_file() {
            context.log(
                Kind::Plain,
                format!("No {} to build, skipping the load zone", zone::csv(&load)),
            );
            return Ok(Vec::new());
        }
        build_steps(&settings, &environment, game, &load, keep_in_zone)
    })
}

pub(super) fn map_info_steps(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    root: &Path,
    load: &str,
) -> Vec<Step> {
    let mut zones: Vec<String> = game
        .load_zone_companions()
        .iter()
        .map(|prefix| format!("{prefix}{load}"))
        .collect();
    let mut steps = vec![ignore_lists(settings, environment, game, root, load)];
    let (sources, companions) = (root.to_path_buf(), zones.clone());
    steps.push(Step::native("Prepare companion zones", move |context| {
        super::build::create_empty_sources(context, &sources, &companions)
    }));
    zones.push(load.to_string());
    steps.extend(usermap_steps(
        settings,
        environment,
        game,
        root,
        zone::usermap_name(load),
        zones,
    ));
    steps
}

pub(super) fn usermap_steps(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    root: &Path,
    map: &str,
    zones: Vec<String>,
) -> Vec<Step> {
    let mut steps = Vec::new();
    let invocation = Invocation::new(settings, game, root);
    for name in &zones {
        let built = zone::usermap_folder(root, name).join(zone::fastfile(name));
        steps.push(Step::native("Prepare output", move |_| {
            if built.is_file() {
                disk::remove(&built).map_err(|error| {
                    format!("Could not replace {}: {error}", platform::path_text(&built))
                })?;
            }
            Ok(())
        }));
        let arguments = invocation.arguments(Command::BuildZone {
            zone: name,
            uncompressed: false,
            in_usermaps: true,
        });
        steps.push(environment.run(format!("Build {name}"), arguments, root));
    }
    let (root, map) = (root.to_path_buf(), map.to_string());
    steps.push(Step::native("Place zones", move |context| {
        let target = zone::usermap_folder(&root, &map);
        for name in &zones {
            place(&zone::usermap_folder(&root, name), &target, name)?;
            context.log(
                Kind::Plain,
                format!("Moved {name} to {}", platform::path_text(&target)),
            );
        }
        context.after.refresh.push(game);
        Ok(())
    }));
    steps
}

fn place(built: &Path, target: &Path, name: &str) -> Result<(), String> {
    if !built.join(zone::fastfile(name)).is_file() {
        return Err(format!("No {} was written", zone::fastfile(name)));
    }
    let files: Vec<PathBuf> = disk::sorted_entries(built)
        .into_iter()
        .filter(|path| path.is_file())
        .collect();
    for file in files {
        disk::move_path(&file, &target.join(platform::file_name(&file)))
            .map_err(|error| format!("Failed to move {}: {error}", platform::path_text(&file)))?;
    }
    let _ = std::fs::remove_dir(built);
    Ok(())
}

pub(super) fn copy_preview(root: &Path, map: &str, package: &Path) -> Result<bool, String> {
    let preview = zone::export_of(root, map).join(PREVIEW);
    if !preview.is_file() {
        return Ok(false);
    }
    disk::copy_path(&preview, &package.join(PREVIEW))
        .map_err(|error| format!("Failed to copy {PREVIEW}: {error}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("x64-zt-gui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn write(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }

    #[test]
    fn load_zone_names_follow_the_engine() {
        for game in [Game::Iw9, Game::Jup, Game::T10, Game::Sat] {
            assert_eq!(zone::load_zone_of(game, "mp_rust"), "load_mp_rust");
        }
        for game in [Game::H1, Game::S2, Game::Iw7] {
            assert_eq!(zone::load_zone_of(game, "mp_rust"), "mp_rust_load");
        }
        assert_eq!(zone::usermap_name("load_mp_rust"), "mp_rust");
        assert_eq!(zone::usermap_name("mp_rust_load"), "mp_rust");
        assert!(!zone::is_load_zone("mp_rust"));
    }

    #[test]
    fn load_zone_joins_the_map_folder() {
        let root = folder("place");
        let built = root.join("usermaps/load_mp_rust");
        let map = root.join("usermaps/mp_rust");
        for file in [
            "load_mp_rust.ff",
            "load_mp_rust.xpak",
            "load_mp_rust-00000.xsub",
        ] {
            write(&built.join(file));
        }
        write(&map.join("mp_rust.ff"));
        write(&map.join("load_mp_rust.ff"));
        place(&built, &map, "load_mp_rust").unwrap();
        assert!(!built.exists());
        assert_eq!(disk::sorted_entries(&map).len(), 4);
        assert!(place(&built, &map, "load_mp_rust").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preview_joins_the_package() {
        let root = folder("preview");
        let package = root.join("package");
        assert_eq!(copy_preview(&root, "mp_dome", &package), Ok(false));
        write(&root.join("zonetool/mp_dome/preview.rgba"));
        assert_eq!(copy_preview(&root, "mp_dome", &package), Ok(true));
        assert!(package.join(PREVIEW).is_file());
        std::fs::remove_dir_all(root).unwrap();
    }
}
