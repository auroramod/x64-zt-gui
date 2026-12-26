#[cfg(windows)]
use crate::platform;
use crate::settings::Settings;
use crate::shortcut;
use crate::storage;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const IS_SUPPORTED: bool = cfg!(any(windows, target_os = "linux", target_os = "macos"));
pub const UNINSTALL_ARGUMENT: &str = "--uninstall";
pub const BENEFIT: [&str; 2] = if cfg!(windows) {
    [
        "This lets you open it easily from the Windows Start menu,",
        "the taskbar and search.",
    ]
} else if cfg!(target_os = "macos") {
    [
        "This lets you open it easily from Launchpad,",
        "the Dock and Spotlight.",
    ]
} else {
    [
        "This lets you open it easily from the app menu,",
        "the dock and search.",
    ]
};

const EXECUTABLE: &str = if cfg!(windows) {
    "x64-zt-gui.exe"
} else {
    "x64-zt-gui"
};
const REPLACED_EXTENSION: &str = "old";
const PARTIAL_EXTENSION: &str = "new";
const NO_HOME: &str = "No home folder on this system";

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn program_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        return Some(local.join("Programs").join("x64-zt-gui"));
    }
    if cfg!(target_os = "macos") {
        return Some(home()?.join("Applications/x64-zt-gui.app/Contents/MacOS"));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(home()?.join(".local/share")))?;
    Some(data.join("x64-zt-gui"))
}

fn installed_executable() -> Option<PathBuf> {
    Some(program_folder()?.join(EXECUTABLE))
}

pub fn exists() -> bool {
    installed_executable().is_some_and(|executable| executable.is_file())
}

pub fn is_running_installed() -> bool {
    let (Some(installed), Ok(running)) = (installed_executable(), std::env::current_exe()) else {
        return false;
    };
    match (installed.canonicalize(), running.canonicalize()) {
        (Ok(installed), Ok(running)) => installed == running,
        _ => false,
    }
}

fn has_same_build() -> bool {
    let (Some(installed), Ok(running)) = (installed_executable(), std::env::current_exe()) else {
        return false;
    };
    match (std::fs::read(installed), std::fs::read(running)) {
        (Ok(installed), Ok(running)) => installed == running,
        _ => false,
    }
}

pub fn should_offer(settings: &Settings) -> bool {
    IS_SUPPORTED
        && !cfg!(debug_assertions)
        && settings.offer_install
        && !is_running_installed()
        && !has_same_build()
}

pub fn data_folder() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        return Some(storage::config_folder());
    }
    program_folder()
}

pub fn install(settings: &Settings, data: &Path) -> Result<PathBuf, String> {
    let folder = program_folder().ok_or(NO_HOME)?;
    let executable = folder.join(EXECUTABLE);
    let running = std::env::current_exe().map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("Could not create folder: {error}"))?;
    replace_executable(&running, &executable)
        .map_err(|error| format!("Could not copy the app: {error}"))?;
    if let Some(target) = data_folder().filter(|target| target != data) {
        storage::hand_over(settings, data, &target);
    }
    register(&folder, &executable)?;
    Ok(executable)
}

fn replace_executable(from: &Path, to: &Path) -> std::io::Result<()> {
    let partial = to.with_extension(PARTIAL_EXTENSION);
    std::fs::write(&partial, std::fs::read(from)?)?;
    make_executable(&partial)?;
    let replaced = to.with_extension(REPLACED_EXTENSION);
    let _ = std::fs::remove_file(&replaced);
    if to.exists() {
        std::fs::rename(to, &replaced)?;
    }
    if let Err(error) = std::fs::rename(&partial, to) {
        let _ = std::fs::rename(&replaced, to);
        return Err(error);
    }
    let _ = std::fs::remove_file(&replaced);
    Ok(())
}

pub fn clean_up() {
    if !is_running_installed() {
        return;
    }
    if let Some(executable) = installed_executable() {
        let _ = std::fs::remove_file(executable.with_extension(REPLACED_EXTENSION));
    }
}

pub fn launch(executable: &Path) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        let bundle = executable.ancestors().nth(3).unwrap_or(executable);
        let mut open = Command::new("open");
        open.arg("-n").arg(bundle);
        open
    } else {
        Command::new(executable)
    };
    if let Some(folder) = executable.parent() {
        command.current_dir(folder);
    }
    command
        .spawn()
        .map(drop)
        .map_err(|error| format!("Could not start the app: {error}"))
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(windows)]
fn register(folder: &Path, executable: &Path) -> Result<(), String> {
    shortcut::create(executable)?;
    let program = platform::path_text(executable);
    for (name, value) in [
        ("DisplayName", "x64-zt-gui".to_string()),
        ("DisplayVersion", env!("CARGO_PKG_VERSION").to_string()),
        ("DisplayIcon", program.clone()),
        ("Publisher", "Aurora".to_string()),
        ("InstallLocation", platform::path_text(folder)),
        (
            "UninstallString",
            format!("\"{program}\" {UNINSTALL_ARGUMENT}"),
        ),
    ] {
        registry::set_text(name, &value)?;
    }
    registry::set_number("NoModify", 1)?;
    registry::set_number("NoRepair", 1)
}

#[cfg(target_os = "linux")]
fn register(folder: &Path, executable: &Path) -> Result<(), String> {
    let _ = std::fs::write(
        folder.join(shortcut::ICON),
        include_bytes!("../assets/h1_icon.png"),
    );
    shortcut::create(executable)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn register(folder: &Path, _executable: &Path) -> Result<(), String> {
    let contents = folder.parent().unwrap_or(folder);
    std::fs::write(
        contents.join("Info.plist"),
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
            "<plist version=\"1.0\"><dict>\n",
            "<key>CFBundleName</key><string>x64-zt-gui</string>\n",
            "<key>CFBundleIdentifier</key><string>dev.auroramod.x64-zt-gui</string>\n",
            "<key>CFBundleExecutable</key><string>x64-zt-gui</string>\n",
            "<key>CFBundlePackageType</key><string>APPL</string>\n",
            "<key>CFBundleShortVersionString</key><string>",
            env!("CARGO_PKG_VERSION"),
            "</string>\n",
            "<key>NSHighResolutionCapable</key><true/>\n",
            "</dict></plist>\n",
        ),
    )
    .map_err(|error| format!("Could not write the app: {error}"))
}

pub fn uninstall() {
    if !is_running_installed() {
        return;
    }
    let answer = rfd::MessageDialog::new()
        .set_title("Uninstall x64-zt-gui")
        .set_description("Remove x64-zt-gui, its settings and the x64-zt build it downloaded?")
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if answer != rfd::MessageDialogResult::Yes {
        return;
    }
    let (Some(folder), Some(executable)) = (program_folder(), installed_executable()) else {
        return;
    };
    let _ = shortcut::set_present(false);
    if let Some(data) = data_folder() {
        storage::remove_data(&data);
    }
    #[cfg(windows)]
    registry::remove();
    #[cfg(target_os = "linux")]
    let _ = std::fs::remove_file(folder.join(shortcut::ICON));
    let _ = std::fs::remove_file(executable.with_extension(REPLACED_EXTENSION));
    remove_program(&folder, &executable);
}

#[cfg(windows)]
fn remove_program(folder: &Path, executable: &Path) {
    use platform::WithoutConsoleWindow;
    use std::os::windows::process::CommandExt;
    let line = format!(
        "/D /C \"ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"\"",
        platform::path_text(executable),
        platform::path_text(folder)
    );
    let _ = Command::new("cmd")
        .raw_arg(line)
        .current_dir(std::env::temp_dir())
        .without_console_window()
        .spawn();
}

#[cfg(not(windows))]
fn remove_program(folder: &Path, executable: &Path) {
    let _ = std::fs::remove_file(executable);
    let _ = std::fs::remove_dir(folder);
}

#[cfg(windows)]
mod registry {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
    };

    const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\x64-zt-gui";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn set_text(name: &str, value: &str) -> Result<(), String> {
        let value = wide(value);
        set(
            name,
            REG_SZ,
            value.as_ptr().cast(),
            size_of_val(value.as_slice()),
        )
    }

    pub fn set_number(name: &str, value: u32) -> Result<(), String> {
        set(
            name,
            REG_DWORD,
            std::ptr::from_ref(&value).cast(),
            size_of::<u32>(),
        )
    }

    fn set(
        name: &str,
        kind: u32,
        data: *const core::ffi::c_void,
        bytes: usize,
    ) -> Result<(), String> {
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(KEY).as_ptr(),
                wide(name).as_ptr(),
                kind,
                data,
                bytes as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("Could not add to the app list: error {status}"))
        }
    }

    pub fn remove() {
        unsafe {
            RegDeleteTreeW(HKEY_CURRENT_USER, wide(KEY).as_ptr());
        }
    }
}
