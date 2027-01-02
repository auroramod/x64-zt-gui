use super::Environment;
use super::build::create_empty_sources;
use super::load_zone::usermap_steps;
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use std::path::Path;

const INFIL_PREFIX: &str = "mp_infil_";
const LISTED_PREFIXES: [&str; 2] = ["techsets_", "srv_"];
const EMPTY_PREFIXES: [&str; 3] = ["eng_", "ens_", "ww_"];
const KEPT_ROWS: [&str; 2] = ["addpath,", "gscobj,"];

fn zones_of(root: &Path, map: &str) -> Vec<String> {
    disk::sorted_entries(&zone::export_of(root, map))
        .iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == zone::CSV_EXTENSION)
        })
        .map(|path| zone::name_of(path))
        .filter(|name| {
            name.starts_with(INFIL_PREFIX) && zone::is_transient(name)
                || LISTED_PREFIXES
                    .iter()
                    .any(|prefix| name.strip_prefix(prefix) == Some(map))
        })
        .collect()
}

pub(super) fn collect(context: &mut Context, root: &Path, map: &str) -> Result<(), String> {
    for name in zones_of(root, map) {
        let source = write_source(root, map, &name)?;
        context.log(Kind::Plain, format!("Wrote {source}"));
    }
    Ok(())
}

fn write_source(root: &Path, map: &str, name: &str) -> Result<String, String> {
    let failed = |error: std::io::Error| format!("Could not prepare {name}: {error}");
    let listed = zone::export_of(root, map).join(zone::csv(name));
    let source = zone::source_csv(root, name);
    let rows = std::fs::read_to_string(listed).map_err(failed)?;
    if let Some(folder) = source.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let text = format!("addpath,{}\\{map}\n{rows}", zone::EXPORT_FOLDER);
    let previous = std::fs::read_to_string(&source).unwrap_or_default();
    let kept: String = previous
        .lines()
        .filter(|row| KEPT_ROWS.iter().any(|prefix| row.starts_with(prefix)))
        .filter(|row| !text.lines().any(|line| line == *row))
        .map(|row| format!("{row}\n"))
        .collect();
    std::fs::write(&source, kept + &text).map_err(failed)?;
    Ok(platform::path_text(&source))
}

pub(super) fn after_map(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    root: &Path,
    map: &str,
) -> Step {
    let (settings, environment) = (settings.clone(), environment.clone());
    let (root, map) = (root.to_path_buf(), map.to_string());
    Step::planning("Prepare map zones", move |context| {
        let mut zones = zones_of(&root, &map);
        for name in &zones {
            if !zone::source_csv(&root, name).is_file() {
                let source = write_source(&root, &map, name)?;
                context.log(Kind::Plain, format!("Wrote {source}"));
            }
        }
        if zones.is_empty() {
            return Ok(Vec::new());
        }
        let empty = EMPTY_PREFIXES.map(|prefix| format!("{prefix}{map}"));
        create_empty_sources(context, &root, &empty)?;
        zones.extend(empty);
        Ok(usermap_steps(
            &settings,
            &environment,
            game,
            &root,
            &map,
            zones,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_come_from_the_map_export() {
        let root =
            std::env::temp_dir().join(format!("x64-zt-gui-map-zones-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let export = zone::export_of(&root, "mp_island");
        std::fs::create_dir_all(&export).unwrap();
        for file in [
            "mp_island.csv",
            "srv_mp_island.csv",
            "srv_mp_other.csv",
            "techsets_mp_island.csv",
            "techsets_load_mp_island.csv",
            "eng_mp_island.csv",
            "mp_infil_island_intro_tr.csv",
            "mp_infil_island_intro_tr.txt",
            "mp_infil_island_ending_tr.csv",
        ] {
            std::fs::write(export.join(file), "xanim,a\n").unwrap();
        }
        let zones = zones_of(&root, "mp_island");
        assert_eq!(
            zones,
            [
                "mp_infil_island_ending_tr",
                "mp_infil_island_intro_tr",
                "srv_mp_island",
                "techsets_mp_island"
            ]
        );
        write_source(&root, "mp_island", &zones[0]).unwrap();
        assert_eq!(
            std::fs::read_to_string(zone::source_csv(&root, &zones[0])).unwrap(),
            "addpath,zonetool\\mp_island\nxanim,a\n"
        );
        assert!(zones_of(&root, "mp_other").is_empty());
        let server = zone::source_csv(&root, "srv_mp_island");
        std::fs::write(&server, "addpath,extra\ngscobj,hash_1\nxanim,old\n").unwrap();
        for _ in 0..2 {
            write_source(&root, "mp_island", "srv_mp_island").unwrap();
            assert_eq!(
                std::fs::read_to_string(&server).unwrap(),
                "addpath,extra\ngscobj,hash_1\naddpath,zonetool\\mp_island\nxanim,a\n"
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
