use super::build::build_steps;
use super::export::{dumps_map, export_steps, listed};
use super::{Environment, game_folder};
use crate::game::Game;
use crate::job::{Job, Step};
use crate::log::Kind;
use crate::settings::Settings;
use crate::zone;
use std::path::Path;

pub fn auto_convert(
    settings: &Settings,
    environment: &Environment,
    source: Game,
    target: Game,
    zones: &[String],
) -> Result<Job, String> {
    let settings = Settings {
        generate_csv: true,
        ..settings.clone()
    };
    let source_root = game_folder(&settings, source)?;
    let relay = source.relay(target);
    let hops: Vec<Game> = relay.into_iter().chain([target]).collect();
    for game in &hops {
        game_folder(&settings, *game)?;
    }
    let names: Vec<String> = zones
        .iter()
        .map(|zone| zone::name_of(Path::new(zone)))
        .collect();
    let converted: Vec<(&String, &String)> = zones
        .iter()
        .zip(&names)
        .filter(|(_, name)| {
            !zone::is_load_zone(name) || !names.iter().any(|map| map == zone::usermap_name(name))
        })
        .filter(|(_, name)| source != Game::T7 || !is_language_zone(name, &names))
        .collect();
    let route: Vec<&str> = std::iter::once(source)
        .chain(hops.iter().copied())
        .map(Game::label)
        .collect();
    let listed = listed(zones);
    let mut steps = vec![Step::native("Auto convert", {
        let message = format!("Auto converting {listed}: {}", route.join(" -> "));
        move |context| {
            context.log(Kind::Plain, message);
            Ok(())
        }
    })];
    for (zone, name) in converted {
        let as_map = dumps_map(source, hops[0], &source_root, zone);
        let mut from = (source, zone.clone());
        for (index, &game) in hops.iter().enumerate() {
            steps.extend(export_steps(
                &settings,
                environment,
                from.0,
                game,
                std::slice::from_ref(&from.1),
                as_map,
            )?);
            if game.info().builds_zones {
                let is_relay = index + 1 < hops.len();
                steps.push(plan_build(&settings, environment, game, name, is_relay)?);
            }
            from = (game, name.clone());
        }
    }
    let title = format!(
        "Auto convert {} {listed} to {}",
        source.label(),
        target.label()
    );
    Ok(environment.job(&settings, title, steps))
}

fn is_language_zone(name: &str, names: &[String]) -> bool {
    name.split_once('_').is_some_and(|(language, map)| {
        language.len() == 2 && names.iter().any(|other| other == map)
    })
}

fn plan_build(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    name: &str,
    keep_in_zone: bool,
) -> Result<Step, String> {
    let root = game_folder(settings, game)?;
    let (settings, environment, name) = (settings.clone(), environment.clone(), name.to_string());
    Ok(Step::planning(
        format!("Plan {} build", game.label()),
        move |_| {
            if !zone::source_csv(&root, &name).is_file() {
                return Err(format!(
                    "No {} for {} to build, the export wrote no CSV",
                    zone::csv(&name),
                    game.label()
                ));
            }
            build_steps(&settings, &environment, game, &name, keep_in_zone)
        },
    ))
}
