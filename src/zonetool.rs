use crate::game::Game;
use crate::platform;
use crate::release;
use crate::settings::{Settings, Threads};
use std::path::{Path, PathBuf};

pub const EXECUTABLE: &str = "zonetool.exe";
pub const NOT_FOUND: &str = "zonetool.exe not found";
const SOURCE_BUILD_FOLDERS: [&str; 2] = ["build/bin/x64/Release", "build/bin/x64/Debug"];
const FALLBACK_CORES: usize = 2;

pub fn locate(settings: &Settings, base: &Path) -> Option<PathBuf> {
    candidates(settings, base)
        .into_iter()
        .find(|path| path.is_file())
}

fn candidates(settings: &Settings, base: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let configured = settings.zonetool_path.trim();
    if !configured.is_empty() {
        let path = PathBuf::from(configured);
        if path.is_dir() {
            candidates.push(path.join(EXECUTABLE));
            candidates.extend(
                SOURCE_BUILD_FOLDERS
                    .iter()
                    .map(|folder| path.join(folder).join(EXECUTABLE)),
            );
        } else {
            candidates.push(path);
        }
    }
    candidates.extend(release::executable(base));
    if let Some(folder) = platform::executable_folder() {
        candidates.push(folder.join(EXECUTABLE));
    }
    let h1 = settings.path(Game::H1).trim();
    if !h1.is_empty() {
        candidates.push(Path::new(h1).join(EXECUTABLE));
    }
    candidates
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZoneTool {
    Verify,
    ListAssets,
    GenerateCsv,
}

impl ZoneTool {
    pub const ALL: [ZoneTool; 3] = [
        ZoneTool::Verify,
        ZoneTool::ListAssets,
        ZoneTool::GenerateCsv,
    ];

    fn command(self) -> &'static str {
        match self {
            ZoneTool::Verify => "verifyzone",
            ZoneTool::ListAssets => "listzone",
            ZoneTool::GenerateCsv => "generatecsv",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ZoneTool::Verify => "Verify zone",
            ZoneTool::ListAssets => "List assets",
            ZoneTool::GenerateCsv => "Generate CSV",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            ZoneTool::Verify => "Verify Zone",
            ZoneTool::ListAssets => "List Assets",
            ZoneTool::GenerateCsv => "Generate CSV",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Command<'a> {
    BuildZone {
        zone: &'a str,
        uncompressed: bool,
        in_usermaps: bool,
    },
    DumpZone {
        zone: &'a str,
    },
    DumpAssetList {
        zone: &'a str,
    },
    DumpImages {
        zone: &'a str,
    },
    DumpMap {
        map: &'a str,
    },
    DumpAsset {
        kind: &'a str,
        name: &'a str,
        zone: &'a str,
    },
    Inspect {
        zone: &'a str,
    },
    Tool {
        tool: ZoneTool,
        zone: &'a str,
    },
    ListZones,
}

#[derive(Clone, Copy)]
pub struct Invocation<'a> {
    settings: &'a Settings,
    game: Game,
    root: &'a Path,
    target: Option<(Game, &'a Path)>,
}

impl<'a> Invocation<'a> {
    pub fn new(settings: &'a Settings, game: Game, root: &'a Path) -> Invocation<'a> {
        Invocation {
            settings,
            game,
            root,
            target: None,
        }
    }

    pub fn converting_to(mut self, target: Game, target_root: &'a Path) -> Invocation<'a> {
        self.target = (target != self.game).then_some((target, target_root));
        self
    }

    pub fn arguments(&self, command: Command) -> Vec<String> {
        let mut arguments = self.common_arguments();
        match command {
            Command::BuildZone {
                zone,
                uncompressed,
                in_usermaps,
            } => {
                if self.settings.more_memory {
                    arguments.push("-more_memory".into());
                }
                arguments.extend(["buildzone".into(), zone.into()]);
                if uncompressed {
                    arguments.push("-uncompressed".into());
                }
                if in_usermaps {
                    arguments.push("-use_usermaps".into());
                }
            }
            Command::DumpZone { zone } => self.push_dump(&mut arguments, "dumpzone", zone),
            Command::DumpAssetList { zone } => {
                arguments.extend(["dumpzone".into(), zone.into()]);
            }
            Command::DumpImages { zone } => {
                arguments.extend(["-dds".into(), "dumpzone".into(), zone.into()]);
            }
            Command::DumpMap { map } => self.push_dump(&mut arguments, "dumpmap", map),
            Command::DumpAsset { kind, name, zone } => {
                self.push_target_path(&mut arguments);
                arguments.extend(["dumpasset", kind, name, zone].map(String::from));
                self.push_target(&mut arguments);
            }
            Command::Inspect { zone } => {
                arguments.extend(["inspect".into(), zone.into()]);
            }
            Command::Tool { tool, zone } => {
                arguments.extend([tool.command().into(), zone.into()]);
            }
            Command::ListZones => arguments.push("listzones".into()),
        }
        arguments
    }

    fn common_arguments(&self) -> Vec<String> {
        let mut arguments = vec![
            "-game".into(),
            self.game.name().into(),
            "-path".into(),
            platform::path_text(self.root),
        ];
        let threads = match self.settings.threads {
            Threads::All => None,
            Threads::Half => Some((available_cores() / 2).max(1)),
            Threads::Single => Some(1),
        };
        if let Some(threads) = threads {
            arguments.extend(["-threads".into(), threads.to_string()]);
        }
        if !self.settings.build_cache {
            arguments.push("-no_cache".into());
        }
        arguments
    }

    fn push_dump(&self, arguments: &mut Vec<String>, command: &str, name: &str) {
        self.push_target_path(arguments);
        let switches = [
            (self.settings.dds, "-dds"),
            (
                self.settings.streamed_images
                    || self.target.is_some_and(|(target, _)| target == Game::Sat),
                "-dump_streamed_image",
            ),
            (self.settings.cast_files, "-castdump"),
        ];
        arguments.extend(
            switches
                .into_iter()
                .filter(|(enabled, _)| *enabled)
                .map(|(_, switch)| switch.to_string()),
        );
        arguments.extend([command.into(), name.into()]);
        self.push_target(arguments);
    }

    fn push_target_path(&self, arguments: &mut Vec<String>) {
        if let Some((_, target_root)) = self.target {
            arguments.extend(["-target_path".into(), platform::path_text(target_root)]);
            if let Some(size) = self.settings.max_image_size.pixels() {
                arguments.extend(["-max_image_size".into(), size.to_string()]);
            }
        }
    }

    fn push_target(&self, arguments: &mut Vec<String>) {
        if let Some((target, _)) = self.target {
            arguments.extend(["--target".into(), target.name().into()]);
        }
    }
}

fn available_cores() -> usize {
    std::thread::available_parallelism().map_or(FALLBACK_CORES, |cores| cores.get())
}

pub fn command_line(exe: &Path, arguments: &[String]) -> String {
    let quoted = |text: &str| {
        if text.contains(' ') {
            format!("\"{text}\"")
        } else {
            text.to_string()
        }
    };
    std::iter::once(quoted(&platform::file_name(exe)))
        .chain(arguments.iter().map(|argument| quoted(argument)))
        .collect::<Vec<_>>()
        .join(" ")
}
