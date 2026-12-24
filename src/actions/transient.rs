use super::{Environment, build, game_folder};
use crate::disk;
use crate::game::Game;
use crate::job::{Context, Job, Step};
use crate::log::Kind;
use crate::platform::{self, WithoutConsoleWindow};
use crate::settings::Settings;
use crate::transient::{AssetList, ZoneEntry, asset_hash};
use crate::xmodel;
use crate::zone;
use crate::zonetool::{Command, Invocation, ZoneTool};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

const WORK_FOLDER: &str = "transient_zones";
const GAME_FROM_WORK: &str = "..\\..\\..";
const SOURCE_FROM_WORK: &str = "..\\..\\..\\..\\zone_source";
const PATHS_FOLDER: &str = "zonetool_paths";

const STOCK_LIST: &str = "transient/patch_common_mp.asslist";
const STOCK_LIST_ZONE: &str = "patch_common_mp";
const STOCK_ZONES_IN_COMMON: usize = 236;
const GAME_ZONE_LIMIT: usize = 7144;
const LIST_BYTE_LIMIT: usize = 0x44C00;
const TEMPORARY_BLOCK_LIMIT: u32 = 0x10000;
const BLOCK_ALIGNMENT: u32 = 0x1000;
const ZONE_NAME_LIMIT: usize = 34;

const USES_TRANSIENT_MODELS: &str = "hasTransientModels";
const VIEW_MODEL: &str = "gunModel";
const WORLD_MODEL: &str = "worldModel";
const LOBBY_MODEL: &str = "lobWorldModelName";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    View,
    World,
}

impl Side {
    const ALL: [Side; 2] = [Side::View, Side::World];

    fn field(self) -> &'static str {
        match self {
            Side::View => VIEW_MODEL,
            Side::World => WORLD_MODEL,
        }
    }

    fn pool(self) -> &'static str {
        match self {
            Side::View => "mp_viewweap",
            Side::World => "mp_worldweap",
        }
    }

    fn zone_prefix(self) -> &'static str {
        match self {
            Side::View => "mp_vm_",
            Side::World => "mp_wm_",
        }
    }

    fn largest_zone(self) -> u32 {
        match self {
            Side::View => 0xA1_C000,
            Side::World => 0x8C_0000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Placement {
    Transient,
    Resident(&'static str),
}

pub struct PlannedWeapon {
    pub name: String,
    definition: Option<Value>,
    placements: Vec<(Side, Placement)>,
}

impl PlannedWeapon {
    fn is_transient(&self, side: Side) -> bool {
        self.placements.contains(&(side, Placement::Transient))
    }

    pub fn is_ready(&self) -> bool {
        Side::ALL.into_iter().any(|side| self.is_transient(side))
    }

    pub fn summary(&self) -> &'static str {
        match Side::ALL.map(|side| self.is_transient(side)) {
            [true, true] => "View and world model",
            [true, false] => "View model only",
            [false, true] => "World model only",
            [false, false] => self
                .placements
                .iter()
                .find_map(|(_, placement)| match placement {
                    Placement::Resident(reason) => Some(*reason),
                    Placement::Transient => None,
                })
                .unwrap_or("No weapon file"),
        }
    }
}

struct TransientModel {
    weapon: String,
    side: Side,
    name: String,
    parts: xmodel::Parts,
}

pub struct TransientPlan {
    pub zone: String,
    pub weapons: Vec<PlannedWeapon>,
    game: Game,
    root: PathBuf,
    source: Source,
    models: Vec<TransientModel>,
}

impl TransientPlan {
    pub fn is_ready(&self) -> bool {
        !self.models.is_empty() && !self.weapons.iter().any(|weapon| self.is_missing(weapon))
    }

    pub fn is_missing(&self, weapon: &PlannedWeapon) -> bool {
        weapon.definition.is_none() && !self.source.uses_other_zones
    }

    fn work(&self) -> PathBuf {
        self.root
            .join(zone::DUMP_FOLDER)
            .join(WORK_FOLDER)
            .join(&self.zone)
    }

    fn is_transient_model(&self, name: &str) -> bool {
        self.models.iter().any(|model| model.name == name)
    }
}

pub fn plan_transient(
    settings: &Settings,
    game: Game,
    zone: &str,
) -> Result<TransientPlan, String> {
    let root = game_folder(settings, game)?;
    let zone = zone::name_of(Path::new(zone));
    if !zone::source_csv(&root, &zone).is_file() {
        return Err(format!(
            "{} has no {}",
            zone::SOURCE_FOLDER,
            zone::csv(&zone)
        ));
    }
    if zone::has_map_entities(&root, &zone) {
        return Err(format!(
            "{zone} is a map. Put the weapons in a mod zone, such as mod.csv."
        ));
    }
    let source = Source::read(&root, &zone)?;
    let shared_models = source.shared_models();

    let mut models: Vec<TransientModel> = Vec::new();
    let mut weapons = Vec::new();
    for weapon in &source.weapons {
        let mut placements = Vec::new();
        for side in Side::ALL {
            let Some(name) = weapon
                .definition
                .as_ref()
                .and_then(|definition| first_model(definition, side))
            else {
                continue;
            };
            let known = models.iter().find(|model| model.name == name);
            let placement =
                if shared_models.contains(name) || known.is_some_and(|model| model.side != side) {
                    Placement::Resident("Model has another use")
                } else if known.is_some() {
                    Placement::Transient
                } else {
                    match weapon.model_parts(name) {
                        Ok(parts) => {
                            models.push(TransientModel {
                                weapon: weapon.name.clone(),
                                side,
                                name: name.to_string(),
                                parts,
                            });
                            Placement::Transient
                        }
                        Err(reason) => Placement::Resident(reason),
                    }
                };
            placements.push((side, placement));
        }
        weapons.push(PlannedWeapon {
            name: weapon.name.clone(),
            definition: weapon.definition.clone(),
            placements,
        });
    }
    Ok(TransientPlan {
        zone,
        weapons,
        game,
        root,
        source,
        models,
    })
}

struct SourceWeapon {
    name: String,
    definition: Option<Value>,
    paths: Vec<PathBuf>,
}

impl SourceWeapon {
    fn model_parts(&self, model: &str) -> Result<xmodel::Parts, &'static str> {
        let file = find_file(&self.paths, &format!("xmodel/{model}.xmb"))
            .ok_or("Model not in this mod")?;
        let parts = std::fs::read(file)
            .ok()
            .and_then(|bytes| xmodel::parts(&bytes))
            .ok_or("Model file is not valid")?;
        let has_surfaces = parts
            .surfaces
            .iter()
            .all(|surface| find_file(&self.paths, &format!("xsurface/{surface}.xsb")).is_some());
        if has_surfaces {
            Ok(parts)
        } else {
            Err("Surfaces not in this mod")
        }
    }
}

fn find_file(paths: &[PathBuf], file: &str) -> Option<PathBuf> {
    paths
        .iter()
        .map(|path| path.join(file))
        .find(|path| path.is_file())
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn first_model(definition: &Value, side: Side) -> Option<&str> {
    let field = definition.get(side.field())?;
    field
        .get(0)
        .unwrap_or(field)
        .as_str()
        .filter(|name| !name.is_empty())
}

fn collect_names(value: &Value, names: &mut HashSet<String>) {
    match value {
        Value::String(name) if !name.is_empty() => {
            names.insert(name.clone());
        }
        Value::Array(values) => values.iter().for_each(|value| collect_names(value, names)),
        _ => {}
    }
}

#[derive(Default)]
struct Source {
    rows: Vec<String>,
    path_rows: Vec<String>,
    paths: Vec<PathBuf>,
    weapons: Vec<SourceWeapon>,
    attachments: Vec<Value>,
    uses_other_zones: bool,
}

impl Source {
    fn read(root: &Path, zone: &str) -> Result<Source, String> {
        let export = format!("{}\\{zone}", zone::EXPORT_FOLDER);
        let mut source = Source::default();
        source.add_paths(root, [export.as_str(), zone::EXPORT_FOLDER], false);
        source.add_path_folder(root, PATHS_FOLDER, false);
        source.rows.clone_from(&source.path_rows);
        source.read_csv(root, zone, zone, &mut Vec::new())?;
        Ok(source)
    }

    fn read_csv(
        &mut self,
        root: &Path,
        zone: &str,
        csv: &str,
        open: &mut Vec<String>,
    ) -> Result<(), String> {
        if open.iter().any(|other| other == csv) {
            return Err(format!("{csv}.csv includes itself"));
        }
        let file = zone::source_csv(root, csv);
        let text = std::fs::read(&file)
            .map(|bytes| platform::decode(&bytes))
            .map_err(|error| format!("Could not read {}: {error}", platform::path_text(&file)))?;
        open.push(csv.to_string());
        let mut references = false;
        for row in text.lines().map(str::trim) {
            if row.is_empty() || row.starts_with('#') || row.starts_with("//") {
                continue;
            }
            let mut cells = row.split(',').map(str::trim);
            let kind = cells.next().unwrap_or_default();
            let name = cells.next().unwrap_or_default();
            let first = cells.next() == Some("true");
            match kind {
                "include" => self.read_csv(root, zone, name, open)?,
                "ignore" => {
                    self.uses_other_zones = true;
                    self.rows.push(format!("{kind},{SOURCE_FROM_WORK}\\{name}"));
                }
                "addpath" | "addpaths" => {
                    let known = self.path_rows.len();
                    if kind == "addpath" {
                        self.add_paths(root, [name], first);
                    } else {
                        self.add_path_folder(root, name, first);
                    }
                    self.rows.extend_from_slice(&self.path_rows[known..]);
                    if first {
                        self.rows
                            .push(format!("addpath,{}\\{zone},true", zone::EXPORT_FOLDER));
                    }
                }
                "iterate" => self.add_folder_rows(&zone::export_of(root, zone), name),
                _ => {
                    if kind == "reference" {
                        references = name == "true";
                    } else if kind == "require" {
                        self.uses_other_zones = true;
                    } else if !references && !name.is_empty() {
                        self.add_definition(kind, name);
                    }
                    self.rows.push(row.to_string());
                }
            }
        }
        open.pop();
        Ok(())
    }

    fn add_paths<const COUNT: usize>(&mut self, root: &Path, paths: [&str; COUNT], first: bool) {
        for path in paths {
            let position = if first { 0 } else { self.paths.len() };
            self.paths
                .insert(position, root.join(path.replace('\\', "/")));
            self.path_rows.push(path_row("addpath", path, first));
        }
    }

    fn add_path_folder(&mut self, root: &Path, folder: &str, first: bool) {
        let folders = disk::sorted_entries(&root.join(folder.replace('\\', "/")))
            .into_iter()
            .filter(|path| path.is_dir());
        let position = if first { 0 } else { self.paths.len() };
        self.paths.splice(position..position, folders);
        self.path_rows.push(path_row("addpaths", folder, first));
    }

    fn add_definition(&mut self, kind: &str, name: &str) {
        match kind {
            "weapon" if !self.weapons.iter().any(|weapon| weapon.name == name) => {
                let definition = find_file(&self.paths, &format!("weapons/{name}.json"))
                    .and_then(|file| read_json(&file));
                self.weapons.push(SourceWeapon {
                    name: name.to_string(),
                    definition,
                    paths: self.paths.clone(),
                });
            }
            "attachment" => self.attachments.extend(
                find_file(&self.paths, &format!("attachments/{name}.json"))
                    .and_then(|file| read_json(&file)),
            ),
            _ => {}
        }
    }

    fn add_folder_rows(&mut self, export: &Path, wanted: &str) {
        const FOLDERS: [(&str, &str, &str); 4] = [
            ("fx", "effects", ".fxe"),
            ("material", "materials", ""),
            ("xmodel", "xmodel", ".xmb"),
            ("xanim", "xanim", ".xab"),
        ];
        for (kind, folder, extension) in FOLDERS {
            if wanted != "true" && wanted != kind {
                continue;
            }
            let mut files = Vec::new();
            collect_files(&export.join(folder), &mut files);
            for file in files.iter().map(|file| platform::file_name(file)) {
                let name = match file.strip_suffix(extension) {
                    Some(name) if !extension.is_empty() => name,
                    _ if !file.contains('.') => &file,
                    _ => continue,
                };
                if !name.starts_with(',') {
                    self.rows.push(format!("{kind},{name}"));
                }
            }
        }
    }

    fn shared_models(&self) -> HashSet<String> {
        let mut names = HashSet::new();
        let definitions = self
            .weapons
            .iter()
            .filter_map(|weapon| weapon.definition.as_ref())
            .chain(&self.attachments);
        for (key, value) in definitions
            .filter_map(Value::as_object)
            .flatten()
            .filter(|(key, _)| key.contains("odel") && *key != LOBBY_MODEL)
        {
            let is_streamed = Side::ALL.into_iter().any(|side| side.field() == key);
            match value {
                Value::Array(models) if is_streamed => {
                    for model in models.iter().skip(1) {
                        collect_names(model, &mut names);
                    }
                }
                _ if is_streamed => {}
                _ => collect_names(value, &mut names),
            }
        }
        names
    }
}

fn path_row(kind: &str, path: &str, first: bool) -> String {
    let is_absolute = path.starts_with(['\\', '/']) || path.get(1..2) == Some(":");
    let path = if is_absolute {
        path.to_string()
    } else {
        format!("{GAME_FROM_WORK}\\{path}")
    };
    format!("{kind},{path},{first}")
}

fn collect_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for path in disk::sorted_entries(folder) {
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

struct TransientZone {
    name: String,
    side: Side,
    model: String,
}

pub fn build_transient(
    settings: &Settings,
    environment: &Environment,
    plan: Arc<TransientPlan>,
) -> Result<Job, String> {
    let (game, root, work) = (plan.game, plan.root.clone(), plan.work());
    std::fs::create_dir_all(&work)
        .map_err(|error| format!("Could not create {}: {error}", platform::path_text(&work)))?;
    let title = format!("Build Transient Zones {}", plan.zone);
    let stock_list = Invocation::new(settings, game, &root).arguments(Command::DumpAsset {
        kind: "rawfile",
        name: STOCK_LIST,
        zone: STOCK_LIST_ZONE,
    });
    let mut steps = vec![
        build::ignore_lists(settings, environment, game, &root, &plan.zone),
        environment.run("Read the stock zone list", stock_list, &work),
    ];
    let (settings_copy, environment_copy) = (settings.clone(), environment.clone());
    steps.push(Step::planning("Prepare", move |context| {
        prepare(context, &settings_copy, &environment_copy, &plan)
    }));
    Ok(environment.job(settings, title, steps))
}

fn prepare(
    context: &mut Context,
    settings: &Settings,
    environment: &Environment,
    plan: &TransientPlan,
) -> Result<Vec<Step>, String> {
    let work = plan.work();
    let list = read_stock_list(&work)?;
    let free = GAME_ZONE_LIMIT.saturating_sub(STOCK_ZONES_IN_COMMON + list.zone_count());
    if plan.models.len() > free {
        return Err(format!(
            "{} needs {} transient zones, but the game has room for {free}",
            plan.zone,
            plan.models.len()
        ));
    }
    for folder in [zone::SOURCE_FOLDER, zone::EXPORT_FOLDER] {
        let folder = work.join(folder);
        if folder.is_dir() {
            std::fs::remove_dir_all(&folder).map_err(|error| {
                format!("Could not clear {}: {error}", platform::path_text(&folder))
            })?;
        }
    }

    let zones = name_zones(plan, &list);
    for (zone, model) in zones.iter().zip(&plan.models) {
        write_file(
            &zone::source_csv(&work, &zone.name),
            model_csv(plan, model).as_bytes(),
        )?;
    }
    write_file(
        &zone::source_csv(&work, &plan.zone),
        main_csv(plan).as_bytes(),
    )?;
    for weapon in &plan.weapons {
        for (side, placement) in &weapon.placements {
            if let Placement::Resident(reason) = placement {
                context.log(
                    Kind::Plain,
                    format!(
                        "{} of {} stays in {}: {reason}",
                        side.field(),
                        weapon.name,
                        plan.zone
                    ),
                );
            }
        }
        write_definition(&work, &plan.zone, weapon)?;
    }

    let root = &plan.root;
    let invocation = Invocation::new(settings, plan.game, root);
    let build = |zone: &str| {
        let arguments = invocation.arguments(Command::BuildZone {
            zone,
            uncompressed: false,
            in_usermaps: false,
        });
        environment.run(format!("Build {zone}"), arguments, &work)
    };
    let verify = |zone: &str| {
        let arguments = invocation.arguments(Command::Tool {
            tool: ZoneTool::Verify,
            zone,
        });
        environment.run(format!("Verify {zone}"), arguments, &work)
    };
    let names: Vec<String> = zones.iter().map(|zone| zone.name.clone()).collect();
    let list = Arc::new(Mutex::new(list));

    let mut steps: Vec<Step> = names.iter().map(|zone| build(zone)).collect();
    for zone in zones {
        let arguments = invocation.arguments(Command::Inspect { zone: &zone.name });
        let (exe, runner) = (environment.exe.clone(), settings.runner.clone());
        let (work, list) = (work.clone(), list.clone());
        steps.push(Step::native(
            format!("Measure {}", zone.name),
            move |context| {
                let text = platform::executable_command(&exe, &runner)
                    .args(arguments)
                    .current_dir(&work)
                    .stdin(Stdio::null())
                    .without_console_window()
                    .output()
                    .map_err(|error| format!("Could not measure {}: {error}", zone.name))?;
                let size = slot_size(&zone, &platform::decode(&text.stdout))?;
                context.log(
                    Kind::Plain,
                    format!("{} needs {}", zone.name, disk::size_text(size.into())),
                );
                let entry = ZoneEntry {
                    name: zone.name,
                    assets: vec![asset_hash(&zone.model)],
                };
                let mut list = list.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if list.add(zone.side.pool(), entry, size) {
                    Ok(())
                } else {
                    Err(format!("The stock list has no {} pool", zone.side.pool()))
                }
            },
        ));
    }
    let list_file = zone::export_of(&work, &plan.zone).join(override_list());
    steps.push(Step::native("Write the zone list", move |_| {
        let list = list.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let bytes = list.to_bytes();
        if bytes.len() > LIST_BYTE_LIMIT {
            return Err("The transient zone list is too large for the game".into());
        }
        write_file(&list_file, &bytes)
    }));
    steps.push(build(&plan.zone));
    steps.extend(names.iter().map(|zone| verify(zone)));
    steps.push(verify(&plan.zone));

    let (game, zone, built) = (plan.game, plan.zone.clone(), root.join(zone::ZONE_FOLDER));
    steps.push(Step::native("Finish", move |context| {
        let main = [zone::fastfile(&zone), zone::pak(&zone)];
        let files: Vec<String> = main
            .into_iter()
            .chain(names.iter().map(|zone| zone::fastfile(zone)))
            .filter(|file| built.join(file).is_file())
            .collect();
        context.log(
            Kind::Plain,
            format!(
                "Wrote {} files to {}",
                files.len(),
                platform::path_text(&built)
            ),
        );
        context.log(Kind::Plain, "Ship these files together in the mod folder:");
        for file in files {
            context.log(Kind::Plain, file);
        }
        context.after.refresh.push(game);
        Ok(())
    }));
    Ok(steps)
}

fn override_list() -> String {
    format!("override/{STOCK_LIST}")
}

fn read_stock_list(work: &Path) -> Result<AssetList, String> {
    let file = work.join(zone::DUMP_FOLDER).join("assets").join(STOCK_LIST);
    std::fs::read(&file)
        .ok()
        .and_then(|bytes| AssetList::parse(&bytes))
        .ok_or_else(|| format!("Could not read {}", platform::path_text(&file)))
}

fn name_zones(plan: &TransientPlan, list: &AssetList) -> Vec<TransientZone> {
    let mut zones: Vec<TransientZone> = Vec::new();
    for model in &plan.models {
        let is_taken = |name: &str| {
            name.len() > ZONE_NAME_LIMIT
                || name.ends_with("_p_tr")
                || list.has_zone(name)
                || zones.iter().any(|zone| zone.name == name)
                || zone::source_csv(&plan.root, name).is_file()
        };
        let weapon = model.weapon.to_ascii_lowercase();
        let stem = weapon.strip_prefix("h1_").unwrap_or(&weapon);
        let stem = stem.strip_suffix("_mp").unwrap_or(stem);
        let prefix = model.side.zone_prefix();
        let mut name = format!("{prefix}{stem}_tr");
        if is_taken(&name) {
            let start: String = stem.chars().take(16).collect();
            name = format!("{prefix}{start}_{:08x}_tr", asset_hash(&weapon));
        }
        zones.push(TransientZone {
            name,
            side: model.side,
            model: model.name.clone(),
        });
    }
    zones
}

fn model_csv(plan: &TransientPlan, model: &TransientModel) -> String {
    let mut rows = plan.source.path_rows.clone();
    rows.extend(
        model
            .parts
            .shared
            .iter()
            .map(|(kind, name)| format!("{kind},,{name}")),
    );
    rows.push(format!("xmodel,{}", model.name));
    join_rows(&rows)
}

fn main_csv(plan: &TransientPlan) -> String {
    let is_moved = |row: &str| {
        let mut cells = row.split(',').map(str::trim);
        cells.next() == Some("xmodel")
            && cells
                .next()
                .is_some_and(|name| plan.is_transient_model(name))
    };
    let mut rows: Vec<String> = plan
        .source
        .rows
        .iter()
        .filter(|row| !is_moved(row))
        .cloned()
        .collect();
    rows.push("reference,false".into());
    for model in &plan.models {
        rows.push(format!("xmodel,,{}", model.name));
    }
    for (kind, name) in plan.models.iter().flat_map(|model| &model.parts.shared) {
        let row = format!("{kind},{name}");
        if !is_moved(&row) && !rows.contains(&row) {
            rows.push(row);
        }
    }
    rows.push(format!("rawfile,{}", override_list()));
    join_rows(&rows)
}

fn join_rows(rows: &[String]) -> String {
    rows.iter().flat_map(|row| [row.as_str(), "\n"]).collect()
}

fn write_definition(work: &Path, zone: &str, weapon: &PlannedWeapon) -> Result<(), String> {
    let Some(mut definition) = weapon.definition.clone().filter(|_| weapon.is_ready()) else {
        return Ok(());
    };
    definition[USES_TRANSIENT_MODELS] = Value::Bool(true);
    let text = serde_json::to_vec_pretty(&definition).map_err(|error| error.to_string())?;
    let file = zone::export_of(work, zone)
        .join("weapons")
        .join(format!("{}.json", weapon.name));
    write_file(&file, &text)
}

fn slot_size(zone: &TransientZone, inspected: &str) -> Result<u32, String> {
    let blocks: Vec<u32> = inspected
        .lines()
        .filter_map(|line| line.strip_prefix("block ")?.split_once(':'))
        .filter_map(|(_, size)| u32::from_str_radix(size.trim().strip_prefix("0x")?, 16).ok())
        .collect();
    let Some((temporary, stored)) = blocks.split_first() else {
        return Err(format!("Could not measure {}", zone.name));
    };
    if *temporary > TEMPORARY_BLOCK_LIMIT {
        return Err(format!("{} has too many parts to stream", zone.model));
    }
    let size: u32 = stored
        .iter()
        .map(|block| block.next_multiple_of(BLOCK_ALIGNMENT))
        .sum();
    if size > zone.side.largest_zone() {
        return Err(format!(
            "{} needs {}, but the game allows {}. Use a smaller model.",
            zone.model,
            disk::size_text(size.into()),
            disk::size_text(zone.side.largest_zone().into())
        ));
    }
    Ok(size)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |error| format!("Could not write {}: {error}", platform::path_text(path));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(path, bytes).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(temporary: u32, stored: u32) -> Result<u32, String> {
        let zone = TransientZone {
            name: "mp_vm_test_tr".into(),
            side: Side::View,
            model: "test".into(),
        };
        let text = format!("block 0: {temporary:#X}\nblock 1: 0x20\nblock 2: {stored:#X}\n")
            .replace("0X", "0x");
        slot_size(&zone, &text)
    }

    #[test]
    fn slot_size_aligns_each_block_and_skips_the_first() {
        assert_eq!(measured(0x7B8, 0x99550), Ok(0x9B000));
    }

    #[test]
    fn slot_size_rejects_zones_that_do_not_fit() {
        assert!(measured(0x10001, 0x20).is_err());
        assert!(measured(0x7B8, 0xA1_C000).is_err());
    }

    #[test]
    fn relative_paths_start_at_the_work_folder() {
        assert_eq!(
            path_row("addpath", "shared", false),
            "addpath,..\\..\\..\\shared,false"
        );
        assert_eq!(
            path_row("addpath", "D:\\models", true),
            "addpath,D:\\models,true"
        );
    }

    #[test]
    fn models_with_a_second_use_stay_resident() {
        let source = Source {
            weapons: vec![SourceWeapon {
                name: "h1_test_mp".into(),
                definition: Some(serde_json::json!({
                    "gunModel": ["view", "second"],
                    "worldModel": ["world", ""],
                    "projectileModel": "world",
                    "lobWorldModelName": "view",
                })),
                paths: Vec::new(),
            }],
            ..Source::default()
        };
        let shared = source.shared_models();
        assert!(shared.contains("world") && shared.contains("second"));
        assert!(!shared.contains("view"));
    }
}
