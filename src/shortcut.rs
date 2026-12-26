use crate::install;
#[cfg(windows)]
use crate::platform;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const IS_SUPPORTED: bool = cfg!(any(windows, target_os = "linux"));
#[cfg(target_os = "linux")]
pub const ICON: &str = "icon.png";
const UNSUPPORTED: &str = "No Start menu on this system";

struct Entries {
    current: PathBuf,
    legacy: PathBuf,
}

#[cfg(windows)]
fn entries() -> Option<Entries> {
    let programs = PathBuf::from(std::env::var_os("APPDATA")?)
        .join("Microsoft\\Windows\\Start Menu\\Programs");
    Some(Entries {
        current: programs.join("x64-zt-gui.lnk"),
        legacy: programs.join("pyon.lnk"),
    })
}

#[cfg(target_os = "linux")]
fn entries() -> Option<Entries> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })?;
    let applications = data.join("applications");
    Some(Entries {
        current: applications.join("x64-zt-gui.desktop"),
        legacy: applications.join("pyon.desktop"),
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn entries() -> Option<Entries> {
    None
}

pub fn is_present() -> bool {
    entries().is_some_and(|entries| entries.current.exists() || entries.legacy.exists())
}

pub fn refresh() {
    let belongs_to_installed = install::exists() && !install::is_running_installed();
    if cfg!(debug_assertions) || belongs_to_installed || !is_present() {
        return;
    }
    std::thread::spawn(|| {
        let _ = set_present(true);
    });
}

pub fn set_present(present: bool) -> Result<(), String> {
    let entries = entries().ok_or(UNSUPPORTED)?;
    let _ = std::fs::remove_file(&entries.legacy);
    let entry = entries.current;
    if !present {
        return match std::fs::remove_file(&entry) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(format!("Could not remove {}: {error}", entry.display()))
            }
            _ => Ok(()),
        };
    }
    create(&std::env::current_exe().map_err(|error| error.to_string())?)
}

pub fn create(executable: &Path) -> Result<(), String> {
    let entries = entries().ok_or(UNSUPPORTED)?;
    let _ = std::fs::remove_file(&entries.legacy);
    let entry = entries.current;
    if let Some(folder) = entry.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    write_entry(executable, &entry)
        .map_err(|error| format!("Could not write {}: {error}", entry.display()))
}

#[cfg(windows)]
fn write_entry(executable: &Path, entry: &Path) -> Result<(), String> {
    let mut link = mslnk::ShellLink::new(executable).map_err(|error| error.to_string())?;
    link.set_working_dir(executable.parent().map(platform::path_text));
    link.set_icon_location(Some(platform::path_text(executable)));
    link.create_lnk(entry).map_err(|error| error.to_string())
}

#[cfg(target_os = "linux")]
fn write_entry(executable: &Path, entry: &Path) -> Result<(), String> {
    let program = executable.display();
    let mut desktop_entry = format!(
        "[Desktop Entry]\nType=Application\nName=x64-zt-gui\nExec=\"{program}\"\nTerminal=false\nCategories=Development;\n"
    );
    let icon = executable.with_file_name(ICON);
    if icon.is_file() {
        desktop_entry.push_str(&format!(
            "Icon={}\nActions=uninstall;\n\n[Desktop Action uninstall]\nName=Uninstall\nExec=\"{program}\" {}\n",
            icon.display(),
            install::UNINSTALL_ARGUMENT
        ));
    }
    std::fs::write(entry, desktop_entry).map_err(|error| error.to_string())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn write_entry(_executable: &Path, _entry: &Path) -> Result<(), String> {
    Err(UNSUPPORTED.into())
}
