use std::path::PathBuf;
use std::sync::OnceLock;

struct Known {
    name: &'static str,
    installs: &'static [(&'static str, &'static str)],
    commands: &'static [&'static str],
    launcher: Option<(&'static str, &'static str)>,
}

const KNOWN: [Known; 3] = [
    Known {
        name: "VS Code",
        installs: &[
            ("LOCALAPPDATA", "Programs/Microsoft VS Code/Code.exe"),
            ("ProgramFiles", "Microsoft VS Code/Code.exe"),
            (
                "HOME",
                "Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
            ),
            (
                "",
                "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
            ),
        ],
        commands: &["code"],
        launcher: Some(("code.cmd", "../Code.exe")),
    },
    Known {
        name: "Notepad++",
        installs: &[
            ("ProgramFiles", "Notepad++/notepad++.exe"),
            ("ProgramFiles(x86)", "Notepad++/notepad++.exe"),
        ],
        commands: &["notepad++"],
        launcher: None,
    },
    Known {
        name: "Sublime Text",
        installs: &[
            ("ProgramFiles", "Sublime Text/sublime_text.exe"),
            ("ProgramFiles", "Sublime Text 3/sublime_text.exe"),
            (
                "",
                "/Applications/Sublime Text.app/Contents/SharedSupport/bin/subl",
            ),
        ],
        commands: &["subl"],
        launcher: None,
    },
];

pub struct External {
    pub name: &'static str,
    pub program: PathBuf,
}

pub fn installed() -> &'static [External] {
    static FOUND: OnceLock<Vec<External>> = OnceLock::new();
    FOUND.get_or_init(|| {
        KNOWN
            .iter()
            .filter_map(|known| {
                find(known).map(|program| External {
                    name: known.name,
                    program,
                })
            })
            .collect()
    })
}

fn find(known: &Known) -> Option<PathBuf> {
    let installed = known.installs.iter().find_map(|(variable, relative)| {
        let base = if variable.is_empty() {
            PathBuf::new()
        } else {
            PathBuf::from(std::env::var_os(variable)?)
        };
        Some(base.join(relative)).filter(|path| path.is_file())
    });
    installed.or_else(|| on_path(known))
}

fn on_path(known: &Known) -> Option<PathBuf> {
    let folders = std::env::var_os("PATH")?;
    std::env::split_paths(&folders).find_map(|folder| {
        if let Some((launcher, program)) = known.launcher {
            let beside = folder.join(program);
            if folder.join(launcher).is_file() && beside.is_file() {
                return Some(beside);
            }
        }
        known.commands.iter().find_map(|command| {
            let name = if cfg!(windows) {
                format!("{command}.exe")
            } else {
                command.to_string()
            };
            Some(folder.join(name)).filter(|path| path.is_file())
        })
    })
}
