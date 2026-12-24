use super::{Environment, game_folder};
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Job, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use crate::zonetool::{Command, Invocation, ZoneTool};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

const SOURCE: Game = Game::Iw7;
const TARGET: Game = Game::Iw8;

const SOURCE_PREFIX: &str = "iw7_";
const PACKAGE_PREFIX: &str = "iw8_cw_";
const LONGEST_PACKAGE_NAME: usize = 48;
const HAND_SUFFIXES: [(&str, &str); 3] = [("_mp", ""), ("_mpl", "_l"), ("_mpr", "_r")];
const VIEW_ZONE_TRIMS: RangeInclusive<usize> = 0..=2;

const DEFINITION_ZONE: &str = "global_core_mp";
const ZONE_PREFIXES: [&str; 4] = ["", "techsets_", "ww_", "eng_"];
const SHARED_SUFFIX: &str = "_common";
const SHARED_ROW_TYPES: [&str; 2] = ["animpkg", "xanim"];
const DROPPED_ROW_TYPES: [&str; 1] = ["netconststrings"];
const REQUIRE_ROW_TYPE: &str = "require";

const WORK_FOLDER: &str = "quick_port";
const NATIVE_FOLDER: &str = "native";
const DUMPED_ASSETS: [&str; 2] = [zone::DUMP_FOLDER, "assets"];
const WEAPON_DEFINITIONS: &str = "weapons";
const SOUND_BANK_FOLDER: &str = "soundbank";
const SOUND_BANK_EXTENSION: &str = "sabs";
const INSTALL_FOLDER: [&str; 3] = ["mods", "mw120r", "weapons"];
const MANIFEST_SUFFIX: &str = ".weapon.json";
const MANIFEST_FORMAT: &str = "replay-custom-weapon-v2";
const LOADOUT_SLOTS: RangeInclusive<u64> = 61..=254;
const DEFAULT_REFERENCE: &str = "iw8_ar_mike4_mp";

struct Weapon {
    name: String,
    package: String,
    view_zone_stem: String,
    hand: &'static str,
}

impl Weapon {
    fn parse(name: &str) -> Result<Weapon, String> {
        let unsupported =
            || format!("{name} is not an IW7 multiplayer weapon (iw7_<name>_mp, _mpl or _mpr)");
        let is_asset_name = name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !is_asset_name {
            return Err(unsupported());
        }
        let (stem, hand) = HAND_SUFFIXES
            .iter()
            .find_map(|(suffix, hand)| Some((name.strip_suffix(suffix)?, *hand)))
            .ok_or_else(unsupported)?;
        let family = stem
            .strip_prefix(SOURCE_PREFIX)
            .filter(|family| !family.is_empty())
            .ok_or_else(unsupported)?;
        let package = format!("{PACKAGE_PREFIX}{family}{hand}");
        if package.len() > LONGEST_PACKAGE_NAME {
            return Err(format!("{name} is too long for a custom weapon package"));
        }
        Ok(Weapon {
            name: name.to_string(),
            package,
            view_zone_stem: stem.to_string(),
            hand,
        })
    }

    fn view_zone(&self, source_root: &Path) -> Result<String, String> {
        let zones = source_root.join(zone::ZONE_FOLDER);
        let stem = &self.view_zone_stem;
        VIEW_ZONE_TRIMS
            .map(|trimmed| &stem[..stem.len() - trimmed])
            .take_while(|family| family.len() > SOURCE_PREFIX.len())
            .map(|family| format!("mp_weapon_view_{family}{}_tr", self.hand))
            .find(|view| zones.join(zone::fastfile(view)).is_file())
            .ok_or_else(|| {
                format!(
                    "No mp_weapon_view_*_tr zone found for {} in {}",
                    self.name,
                    platform::path_text(&zones)
                )
            })
    }

    fn shared_package(&self) -> String {
        format!("{}{SHARED_SUFFIX}", self.package)
    }

    fn asset(&self) -> String {
        format!("{}_mp", self.package)
    }

    fn zones(&self) -> impl Iterator<Item = String> {
        [self.package.clone(), self.shared_package()]
            .into_iter()
            .flat_map(|group| ZONE_PREFIXES.map(|prefix| format!("{prefix}{group}")))
    }

    fn default_display_name(&self) -> String {
        self.package[PACKAGE_PREFIX.len()..].to_ascii_uppercase()
    }
}

struct Port {
    weapon: Weapon,
    display_name: String,
    target_root: PathBuf,
    work: PathBuf,
}

impl Port {
    fn native_work(&self) -> PathBuf {
        self.work.join(NATIVE_FOLDER)
    }

    fn export(&self) -> PathBuf {
        zone::export_of(&self.target_root, &self.weapon.package)
    }

    fn install_folder(&self) -> PathBuf {
        INSTALL_FOLDER
            .iter()
            .fold(self.target_root.clone(), |folder, part| folder.join(part))
    }
}

pub fn port_weapon(
    settings: &Settings,
    environment: &Environment,
    request: &str,
) -> Result<Job, String> {
    let request = request.trim();
    let (name, display_name) = request
        .split_once(char::is_whitespace)
        .unwrap_or((request, ""));
    let weapon = Weapon::parse(&name.to_ascii_lowercase())?;
    let source_root = game_folder(settings, SOURCE)?;
    let target_root = game_folder(settings, TARGET)?;
    let view_zone = weapon.view_zone(&source_root)?;
    let port = std::sync::Arc::new(Port {
        work: target_root
            .join(zone::DUMP_FOLDER)
            .join(WORK_FOLDER)
            .join(&weapon.package),
        display_name: display_name.trim().to_string(),
        target_root,
        weapon,
    });
    let (weapon, target_root) = (&port.weapon, &port.target_root);
    let native_work = port.native_work();
    std::fs::create_dir_all(&native_work).map_err(|error| {
        format!(
            "Could not create {}: {error}",
            platform::path_text(&native_work)
        )
    })?;

    let read = Invocation::new(settings, SOURCE, &source_root);
    let convert = read.converting_to(TARGET, target_root);
    let build = Invocation::new(settings, TARGET, target_root);
    let title = format!("Quick port {}", weapon.name);

    let mut steps = vec![
        environment.run(
            format!("Read {}", weapon.name),
            read.arguments(Command::DumpAsset {
                kind: "weapon",
                name: &weapon.name,
                zone: DEFINITION_ZONE,
            }),
            &native_work,
        ),
        environment.run(
            format!("Convert {}", weapon.name),
            convert.arguments(Command::DumpAsset {
                kind: "weapon",
                name: &weapon.name,
                zone: &view_zone,
            }),
            &port.work,
        ),
    ];
    let packaging = port.clone();
    steps.push(Step::native("Package", move |context| {
        package(context, &packaging)
    }));
    steps.extend(weapon.zones().map(|zone| {
        let arguments = build.arguments(Command::BuildZone {
            zone: &zone,
            uncompressed: true,
            in_usermaps: false,
        });
        environment.run(format!("Build {zone}"), arguments, target_root)
    }));
    steps.extend(
        [weapon.package.clone(), weapon.shared_package()].map(|zone| {
            let built = format!("{}/{zone}", zone::ZONE_FOLDER);
            let arguments = build.arguments(Command::Tool {
                tool: ZoneTool::Verify,
                zone: &built,
            });
            environment.run(format!("Verify {zone}"), arguments, target_root)
        }),
    );
    let installing = port.clone();
    steps.push(Step::native("Install", move |context| {
        install(context, &installing)?;
        context.after.refresh.push(TARGET);
        Ok(())
    }));
    Ok(environment.job(settings, title, steps))
}

struct ZoneSources {
    package: String,
    shared: String,
}

impl ZoneSources {
    fn split(dumped_rows: &str, weapon: &Weapon) -> ZoneSources {
        let (mut requires, mut own, mut shared) = (Vec::new(), Vec::new(), Vec::new());
        let rows = dumped_rows
            .lines()
            .map(str::trim)
            .filter(|row| !row.is_empty());
        for row in rows {
            let row_type = row.split(',').next().unwrap_or_default();
            let rows = if row_type == REQUIRE_ROW_TYPE {
                &mut requires
            } else if DROPPED_ROW_TYPES.contains(&row_type) {
                continue;
            } else if SHARED_ROW_TYPES.contains(&row_type) {
                &mut shared
            } else {
                &mut own
            };
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        let join = |head: String, rows: &[&str]| -> String {
            let head = [head.as_str()];
            requires
                .iter()
                .chain(&head)
                .chain(rows)
                .flat_map(|row| [*row, "\n"])
                .collect()
        };
        ZoneSources {
            package: join(format!("rename,{},{}", weapon.name, weapon.asset()), &own),
            shared: join(
                format!("addpath,{}\\{}", zone::EXPORT_FOLDER, weapon.package),
                &shared,
            ),
        }
    }
}

fn package(context: &mut Context, port: &Port) -> Result<(), String> {
    let weapon = &port.weapon;
    let dumped = DUMPED_ASSETS
        .iter()
        .fold(port.work.clone(), |folder, part| folder.join(part));
    let csv = dumped.join(zone::csv(&weapon.name));
    let rows = std::fs::read_to_string(&csv)
        .map_err(|error| format!("Could not read {}: {error}", platform::path_text(&csv)))?;
    let weapon_row = format!("weapon,{}", weapon.name);
    if !rows.lines().any(|row| row.trim() == weapon_row) {
        return Err(format!("The dump of {} has no weapon row", weapon.name));
    }
    let export = port.export();
    if export.is_dir() {
        std::fs::remove_dir_all(&export).map_err(|error| {
            format!(
                "Could not replace {}: {error}",
                platform::path_text(&export)
            )
        })?;
    }
    disk::copy_path(&dumped, &export)
        .map_err(|error| format!("Failed to copy the dump of {}: {error}", weapon.name))?;

    let sources = ZoneSources::split(&rows, weapon);
    let shared_package = weapon.shared_package();
    for zone in weapon.zones() {
        let text = if zone == weapon.package {
            sources.package.as_str()
        } else if zone == shared_package {
            sources.shared.as_str()
        } else {
            ""
        };
        let csv = zone::source_csv(&port.target_root, &zone);
        write_file(&csv, text)?;
    }
    context.log(
        Kind::Plain,
        format!(
            "Packaged {} as {} ({} rows, {} shared rows)",
            weapon.name,
            weapon.package,
            sources.package.lines().count(),
            sources.shared.lines().count()
        ),
    );
    Ok(())
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let failed = |error| format!("Could not write {}: {error}", platform::path_text(path));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(path, text).map_err(failed)
}

#[derive(Serialize)]
struct Manifest {
    asset: String,
    attachments: bool,
    base: String,
    display_name: String,
    format: String,
    loadout_slot: u64,
    reference: String,
}

#[derive(Deserialize)]
struct InstalledManifest {
    loadout_slot: u64,
    display_name: Option<String>,
}

fn install(context: &mut Context, port: &Port) -> Result<(), String> {
    let weapon = &port.weapon;
    let installed = port.install_folder();
    std::fs::create_dir_all(&installed).map_err(|error| {
        format!(
            "Could not create {}: {error}",
            platform::path_text(&installed)
        )
    })?;
    let built = port.target_root.join(zone::ZONE_FOLDER);
    for file in weapon.zones().map(|zone| zone::fastfile(&zone)) {
        if !built.join(&file).is_file() {
            return Err(format!("No {file} was written"));
        }
        disk::move_path(&built.join(&file), &installed.join(&file))
            .map_err(|error| format!("Failed to move {file}: {error}"))?;
    }
    let _ = std::fs::remove_dir(&built);

    let sound_banks = disk::sorted_entries(&port.export().join(SOUND_BANK_FOLDER))
        .into_iter()
        .filter(|path| platform::has_extension(path, SOUND_BANK_EXTENSION));
    for bank in sound_banks {
        let name = platform::file_name(&bank);
        disk::copy_path(&bank, &installed.join(&name))
            .map_err(|error| format!("Failed to copy {name}: {error}"))?;
    }

    let (loadout_slot, previous_name) = loadout_slot(&installed, &weapon.package)?;
    let class = weapon_class(&port.native_work(), &weapon.name);
    if class.is_none() {
        context.log(
            Kind::Warning,
            format!(
                "Could not read the class of {}, using a rifle as reference",
                weapon.name
            ),
        );
    }
    let display_name = if port.display_name.is_empty() {
        previous_name.unwrap_or_else(|| weapon.default_display_name())
    } else {
        port.display_name.clone()
    };
    let manifest = Manifest {
        asset: weapon.asset(),
        attachments: false,
        base: weapon.package.clone(),
        display_name,
        format: MANIFEST_FORMAT.into(),
        loadout_slot,
        reference: class.map_or(DEFAULT_REFERENCE, reference_weapon).into(),
    };
    let path = installed.join(format!("{}{MANIFEST_SUFFIX}", weapon.package));
    let text = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    write_file(&path, &text)?;
    context.log(
        Kind::Plain,
        format!(
            "Installed {} ({}, slot {loadout_slot}) to {}",
            weapon.package,
            manifest.display_name,
            platform::path_text(&installed)
        ),
    );
    context.after.reveal = Some(path);
    Ok(())
}

fn reference_weapon(weapon_class: u64) -> &'static str {
    match weapon_class {
        1 => "iw8_sn_alpha50_mp",
        2 => "iw8_lm_kilo121_mp",
        3 => "iw8_sm_mpapa5_mp",
        4 => "iw8_sh_romeo870_mp",
        5 => "iw8_pi_mike1911_mp",
        7 => "iw8_la_rpapa7_mp",
        _ => DEFAULT_REFERENCE,
    }
}

fn weapon_class(native_work: &Path, weapon: &str) -> Option<u64> {
    const CLASS_KEY: &str = "weapClass";
    let definition = DUMPED_ASSETS
        .iter()
        .fold(native_work.to_path_buf(), |folder, part| folder.join(part))
        .join(WEAPON_DEFINITIONS)
        .join(format!("{weapon}.json"));
    let text = std::fs::read_to_string(definition).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let nested = || {
        value
            .as_object()?
            .values()
            .find_map(|inner| inner.get(CLASS_KEY))
    };
    value.get(CLASS_KEY).or_else(nested)?.as_u64()
}

fn loadout_slot(installed: &Path, package: &str) -> Result<(u64, Option<String>), String> {
    let mut taken = Vec::new();
    let mut previous = None;
    for path in disk::sorted_entries(installed) {
        let name = platform::file_name(&path);
        let Some(other_package) = name.strip_suffix(MANIFEST_SUFFIX) else {
            continue;
        };
        let manifest = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<InstalledManifest>(&text).ok());
        let Some(manifest) = manifest else {
            continue;
        };
        if other_package == package {
            previous = Some(manifest);
        } else {
            taken.push(manifest.loadout_slot);
        }
    }
    let is_free = |slot: &u64| LOADOUT_SLOTS.contains(slot) && !taken.contains(slot);
    if let Some(previous) = previous.filter(|previous| is_free(&previous.loadout_slot)) {
        return Ok((previous.loadout_slot, previous.display_name));
    }
    LOADOUT_SLOTS
        .into_iter()
        .find(is_free)
        .map(|slot| (slot, None))
        .ok_or_else(|| "Every custom weapon slot is in use".to_string())
}
