use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const WINDOWS_EXECUTABLE_EXTENSION: &str = "exe";
const DEFAULT_RUNNER: &str = "wine";
const SECONDS_PER_DAY: i64 = 86_400;

pub fn executable_folder() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    executable.parent().map(Path::to_path_buf)
}

pub fn config_folder() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let folder = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".config")))
    };
    folder.unwrap_or_else(std::env::temp_dir)
}

pub fn path_text(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text.into_owned()
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => decode_code_page(bytes),
    }
}

#[cfg(windows)]
fn decode_code_page(bytes: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
    let lossy = || String::from_utf8_lossy(bytes).into_owned();
    let Ok(byte_count) = i32::try_from(bytes.len()) else {
        return lossy();
    };
    if byte_count == 0 {
        return lossy();
    }
    let wide_count = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            byte_count,
            std::ptr::null_mut(),
            0,
        )
    };
    let Ok(wide_length) = usize::try_from(wide_count) else {
        return lossy();
    };
    if wide_length == 0 {
        return lossy();
    }
    let mut wide = vec![0u16; wide_length];
    unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            byte_count,
            wide.as_mut_ptr(),
            wide_count,
        );
    }
    String::from_utf16_lossy(&wide)
}

#[cfg(not(windows))]
fn decode_code_page(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn reveal(path: &Path) {
    let path = path.to_path_buf();
    spawn_in_background(move || {
        if cfg!(windows) {
            let text = path_text(&path);
            let argument = if path.is_file() {
                format!("/select,{text}")
            } else {
                text
            };
            Command::new("explorer.exe").arg(argument).spawn()
        } else if cfg!(target_os = "macos") {
            Command::new("open").arg("-R").arg(&path).spawn()
        } else {
            let folder = match path.parent() {
                Some(parent) if path.is_file() => parent,
                _ => &path,
            };
            Command::new("xdg-open").arg(folder).spawn()
        }
    });
}

pub fn open(target: &Path) {
    let target = target.to_path_buf();
    spawn_in_background(move || {
        if cfg!(windows) {
            Command::new("cmd")
                .args(["/C", "start", ""])
                .arg(&target)
                .without_console_window()
                .spawn()
        } else if cfg!(target_os = "macos") {
            Command::new("open").arg(&target).spawn()
        } else {
            Command::new("xdg-open").arg(&target).spawn()
        }
    });
}

pub fn open_with(program: &Path, target: &Path) {
    let (program, target) = (program.to_path_buf(), target.to_path_buf());
    spawn_in_background(move || Command::new(&program).arg(&target).spawn());
}

fn spawn_in_background(
    start: impl FnOnce() -> std::io::Result<std::process::Child> + Send + 'static,
) {
    std::thread::spawn(move || {
        let _ = start();
    });
}

pub trait WithoutConsoleWindow {
    fn without_console_window(&mut self) -> &mut Self;
}

impl WithoutConsoleWindow for Command {
    #[cfg(windows)]
    fn without_console_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        self.creation_flags(CREATE_NO_WINDOW)
    }

    #[cfg(not(windows))]
    fn without_console_window(&mut self) -> &mut Self {
        self
    }
}

pub fn executable_command(exe: &Path, runner: &str) -> Command {
    if cfg!(windows) || !has_extension(exe, WINDOWS_EXECUTABLE_EXTENSION) {
        return Command::new(exe);
    }
    let runner = match runner.trim() {
        "" => DEFAULT_RUNNER,
        runner => runner,
    };
    let mut command = Command::new(runner);
    command.arg(exe);
    command
}

pub fn utc_stamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let seconds = i64::try_from(seconds).unwrap_or(i64::MAX);
    let (year, month, day) = civil_from_days(seconds.div_euclid(SECONDS_PER_DAY));
    let time = seconds.rem_euclid(SECONDS_PER_DAY);
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    format!("{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}{second:02}")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, i64, i64) {
    const DAYS_PER_ERA: i64 = 146_097;
    const DAYS_FROM_YEAR_ZERO_TO_EPOCH: i64 = 719_468;
    let shifted = days_since_epoch + DAYS_FROM_YEAR_ZERO_TO_EPOCH;
    let era = shifted.div_euclid(DAYS_PER_ERA);
    let day_of_era = shifted.rem_euclid(DAYS_PER_ERA);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
