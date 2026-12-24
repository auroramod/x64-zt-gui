use super::Environment;
use super::build::{build_steps, map_title};
use super::preview;
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use crate::zonetool::{Command, Invocation};
use std::path::{Path, PathBuf};

const LOADSCREEN_MATERIAL: &str = include_str!("../../assets/s2_loadscreen_material.json");
const LOADSCREEN: &str = "loadscreen";
const LEVEL_BRIEFING: &str = "$levelbriefing";
const IMAGE_FOLDER: &str = "images";
const MATERIAL_FOLDER: &str = "material";
const S2_IMAGE_EXTENSION: &str = "s2Image";
const JSON_EXTENSION: &str = "json";
const S2_GAMETYPES: &str = "dm war conf gun dom hp ctf sd demo ball prop";
const IW7_GAMETYPES: &str =
    "ball conf ctf dd dm dom front grind grnd gun infect koth sd siege sr tdef war";
const IW7_ZOMBIES_GAMETYPE: &str = "zombie";

pub(super) fn s2_extras(
    settings: &Settings,
    environment: &Environment,
    root: &Path,
    map: &str,
) -> Vec<Step> {
    let (settings, environment) = (settings.clone(), environment.clone());
    let (root, map) = (root.to_path_buf(), map.to_string());
    let arena = (root.clone(), map.clone());
    vec![
        Step::planning("Prepare load zone", move |context| {
            let Some(image) = prepare_load_zone(context, &root, &map)? else {
                return Ok(Vec::new());
            };
            let load = zone::load_zone(&map);
            let mut steps = build_steps(&settings, &environment, Game::S2, &load, false)?;
            let built = zone::usermap_of(&root, &map).join(zone::fastfile(&load));
            let arguments =
                Invocation::new(&settings, Game::S2, &root).arguments(Command::DumpImages {
                    zone: &platform::path_text(&built),
                });
            steps.push(Step::Run {
                title: format!("Read {load} images"),
                exe: environment.exe.clone(),
                arguments,
                working_directory: root.clone(),
            });
            steps.push(Step::native("Write preview", move |context| {
                write_preview(context, &root, &map, &image)
            }));
            Ok(steps)
        }),
        Step::native("Write arena", move |context| {
            let text = s2_arena(&arena.1);
            write_arena(context, &arena.0, &arena.1, &text)
        }),
    ]
}

pub(super) fn iw7_extras(root: &Path, map: &str) -> Step {
    let (root, map) = (root.to_path_buf(), map.to_string());
    Step::native("Write arena", move |context| {
        let shadow = root.join(zone::ZONE_FOLDER).join(zone::fastfile(&map));
        if shadow.is_file() {
            context.log(
                Kind::Warning,
                format!(
                    "iw7-mod loads {} before the usermap, move it away to play this build",
                    platform::path_text(&shadow)
                ),
            );
        }
        write_arena(context, &root, &map, &iw7_arena(&map))
    })
}

fn find_loadscreen(root: &Path, map: &str) -> Option<PathBuf> {
    let images = disk::sorted_entries(&zone::export_of(root, map).join(IMAGE_FOLDER));
    let loadscreens: Vec<PathBuf> = images
        .into_iter()
        .filter(|path| {
            platform::has_extension(path, S2_IMAGE_EXTENSION)
                && zone::name_of(path).contains(LOADSCREEN)
        })
        .collect();
    loadscreens
        .iter()
        .find(|path| zone::name_of(path).contains(map))
        .or(loadscreens.first())
        .cloned()
}

fn prepare_load_zone(
    context: &mut Context,
    root: &Path,
    map: &str,
) -> Result<Option<String>, String> {
    let Some(source) = find_loadscreen(root, map) else {
        context.log(
            Kind::Plain,
            format!("No loadscreen image in the {map} export, skipping the load zone and preview"),
        );
        return Ok(None);
    };
    let image = zone::name_of(&source);
    let load = zone::load_zone(map);
    let folder = zone::export_of(root, &load);
    let failed = |error: std::io::Error| format!("Could not prepare {load}: {error}");
    if folder.exists() {
        disk::remove(&folder).map_err(failed)?;
    }
    disk::copy_path(
        &source,
        &folder.join(IMAGE_FOLDER).join(platform::file_name(&source)),
    )
    .map_err(failed)?;
    let loadscreen = format!("{LOADSCREEN}_{map}");
    let materials = [LEVEL_BRIEFING, loadscreen.as_str()];
    for material in materials {
        let file = folder
            .join(MATERIAL_FOLDER)
            .join(format!("{material}.{JSON_EXTENSION}"));
        write_file(&file, loadscreen_material(material, &image)?.as_bytes())?;
    }
    let rows: String = materials
        .iter()
        .map(|material| format!("material,{material}\n"))
        .collect();
    write_file(&zone::source_csv(root, &load), rows.as_bytes())?;
    context.log(
        Kind::Plain,
        format!("Prepared {load} from {}", platform::file_name(&source)),
    );
    Ok(Some(image))
}

fn loadscreen_material(name: &str, image: &str) -> Result<String, String> {
    let mut material: serde_json::Value =
        serde_json::from_str(LOADSCREEN_MATERIAL).map_err(|error| error.to_string())?;
    material["name"] = name.into();
    material["textureTable"][0]["image"] = image.into();
    serde_json::to_string_pretty(&material).map_err(|error| error.to_string())
}

fn write_preview(context: &mut Context, root: &Path, map: &str, image: &str) -> Result<(), String> {
    let load = zone::load_zone(map);
    let dump = zone::dump_of(root, &load);
    let dds = dump
        .join(IMAGE_FOLDER)
        .join(format!("{image}.{}", zone::DDS_EXTENSION));
    let source = std::fs::read(&dds)
        .map_err(|error| format!("Could not read {}: {error}", platform::path_text(&dds)))?;
    let bytes = preview::from_dds(&source)
        .map_err(|error| format!("Could not convert {}: {error}", platform::path_text(&dds)))?;
    let preview = zone::usermap_of(root, map).join(zone::preview(map));
    write_file(&preview, &bytes)?;
    let _ = disk::remove(&dump);
    context.log(
        Kind::Plain,
        format!("Wrote {}", platform::path_text(&preview)),
    );
    Ok(())
}

fn s2_arena(map: &str) -> String {
    let title = map_title(map);
    format!(
        "{{\n\tmap\t\"{map}\"\n\tlongname\t\"{title}\"\n\tgametype\t\"{S2_GAMETYPES}\"\n\tdescription\t\"{title}\"\n\tmapimage\t\"{LOADSCREEN}_{map}\"\n\tmapoverlay\t\"compass_overlay_map_blank\"\n\tallieschar\t\"allies\"\n\taxischar\t\"axis\"\n\tenvironment\t\"urban\"\n\tmappack\t\"0\"\n}}\n"
    )
}

fn iw7_arena(map: &str) -> String {
    let title = map_title(map);
    let gametypes = if zone::is_cooperative(map) {
        IW7_ZOMBIES_GAMETYPE
    } else {
        IW7_GAMETYPES
    };
    format!(
        "{{\n\tmap\t\t\t\"{map}\"\n\tlongname\t\"{title}\"\n\tgametype\t\"{gametypes}\"\n\tdescription\t\"{title}\"\n}}\n"
    )
}

fn write_arena(context: &mut Context, root: &Path, map: &str, text: &str) -> Result<(), String> {
    let arena = zone::usermap_of(root, map).join(zone::arena(map));
    if arena.exists() {
        return Ok(());
    }
    write_file(&arena, text.as_bytes())?;
    context.log(
        Kind::Plain,
        format!("Wrote {}", platform::path_text(&arena)),
    );
    Ok(())
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed =
        |error: std::io::Error| format!("Could not write {}: {error}", platform::path_text(path));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(path, bytes).map_err(failed)
}
