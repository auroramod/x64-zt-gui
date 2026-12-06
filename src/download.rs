use crate::platform::{self, WithoutConsoleWindow};
use crate::zonetool;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ZONETOOL_RELEASE: &str =
    "https://github.com/auroramod/x64-zt/releases/latest/download/Release.zonetool.zip";
const ZONETOOL_FOLDER: &str = "zonetool";
const PARTIAL_ARCHIVE: &str = "download.zip.part";
const DEEPEST_EXECUTABLE: u8 = 3;
const CURL_ARGUMENTS: [&str; 5] = [
    "--location",
    "--fail",
    "--silent",
    "--show-error",
    "--output",
];

pub fn zonetool(base: &Path) -> Result<PathBuf, String> {
    let folder = base.join(ZONETOOL_FOLDER);
    archive(ZONETOOL_RELEASE, &folder)?;
    find_executable(&folder, DEEPEST_EXECUTABLE)
        .ok_or_else(|| format!("{} is not in the download", zonetool::EXECUTABLE))
}

pub fn zonetool_bytes(base: &Path) -> Option<u64> {
    downloaded_bytes(&base.join(ZONETOOL_FOLDER))
}

pub fn archive(url: &str, folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| format!("Could not create folder: {error}"))?;
    let partial = folder.join(PARTIAL_ARCHIVE);
    let fetch = run(
        Command::new(system_tool("curl"))
            .args(CURL_ARGUMENTS)
            .arg(&partial)
            .arg(url),
        "Download failed",
    );
    let unpacked = fetch.and_then(|()| unpack(&partial, folder));
    let _ = std::fs::remove_file(&partial);
    unpacked
}

pub fn text(url: &str) -> Result<String, String> {
    let output = Command::new(system_tool("curl"))
        .args(&CURL_ARGUMENTS[..4])
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .without_console_window()
        .output()
        .map_err(|error| format!("Download failed: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err("Download failed".into())
    }
}

pub fn downloaded_bytes(folder: &Path) -> Option<u64> {
    let partial = std::fs::metadata(folder.join(PARTIAL_ARCHIVE)).ok()?;
    Some(partial.len())
}

fn unpack(archive: &Path, folder: &Path) -> Result<(), String> {
    let mut command = if cfg!(windows) {
        let mut tar = Command::new(system_tool("tar"));
        tar.arg("-xf").arg(archive).arg("-C").arg(folder);
        tar
    } else {
        let mut unzip = Command::new("unzip");
        unzip.arg("-o").arg(archive).arg("-d").arg(folder);
        unzip
    };
    run(&mut command, "Unpack failed")
}

fn system_tool(name: &str) -> PathBuf {
    let bundled = std::env::var_os("SystemRoot")
        .filter(|_| cfg!(windows))
        .map(|root| {
            Path::new(&root)
                .join("System32")
                .join(format!("{name}.exe"))
        })
        .filter(|tool| tool.is_file());
    bundled.unwrap_or_else(|| PathBuf::from(name))
}

fn run(command: &mut Command, failure: &str) -> Result<(), String> {
    let output = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .without_console_window()
        .output()
        .map_err(|error| format!("{failure}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let errors = platform::decode(&output.stderr);
    let reason = errors.lines().map(str::trim).rfind(|line| !line.is_empty());
    Err(match reason {
        Some(reason) => format!("{failure}: {reason}"),
        None => failure.to_string(),
    })
}

fn find_executable(folder: &Path, deeper_levels: u8) -> Option<PathBuf> {
    let direct = folder.join(zonetool::EXECUTABLE);
    if direct.is_file() {
        return Some(direct);
    }
    let deeper_levels = deeper_levels.checked_sub(1)?;
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .find_map(|path| find_executable(&path, deeper_levels))
}
