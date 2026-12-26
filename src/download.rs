use crate::job::ProcessTree;
use crate::platform::{self, WithoutConsoleWindow};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

const PARTIAL_ARCHIVE: &str = "download.zip.part";
const WATCH_INTERVAL: Duration = Duration::from_millis(100);
const CANCELLED: &str = "Download cancelled";
const PATIENCE_ARGUMENTS: [&str; 8] = [
    "--connect-timeout",
    "15",
    "--speed-limit",
    "1000",
    "--speed-time",
    "30",
    "--retry",
    "2",
];
const SYMBOL_FILES: &str = "*.pdb";
const CURL_ARGUMENTS: [&str; 5] = [
    "--location",
    "--fail",
    "--silent",
    "--show-error",
    "--output",
];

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
    let unpacked = fetch.and_then(|()| unpack(&partial, folder, &[]));
    let _ = std::fs::remove_file(&partial);
    unpacked
}

pub fn file(url: &str, to: &Path, watch: impl Fn(u64) -> bool) -> Result<(), String> {
    let failure = |error: std::io::Error| format!("Download failed: {error}");
    let mut child = Command::new(system_tool("curl"))
        .args(PATIENCE_ARGUMENTS)
        .args(CURL_ARGUMENTS)
        .arg(to)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .without_console_window()
        .spawn()
        .map_err(failure)?;
    let _tree = ProcessTree::adopt(&child);
    while child.try_wait().map_err(failure)?.is_none() {
        if !watch(std::fs::metadata(to).map_or(0, |partial| partial.len())) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        std::thread::sleep(WATCH_INTERVAL);
    }
    let output = child.wait_with_output().map_err(failure)?;
    check(&output, "Download failed")
}

pub fn unpack_program(archive: &Path, folder: &Path) -> Result<(), String> {
    unpack(archive, folder, &[SYMBOL_FILES])
}

pub fn text(url: &str) -> Result<String, String> {
    let output = Command::new(system_tool("curl"))
        .args(PATIENCE_ARGUMENTS)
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

fn unpack(archive: &Path, folder: &Path, skipped: &[&str]) -> Result<(), String> {
    let mut command = if cfg!(windows) {
        let mut tar = Command::new(system_tool("tar"));
        for pattern in skipped {
            tar.arg("--exclude").arg(pattern);
        }
        tar.arg("-xf").arg(archive).arg("-C").arg(folder);
        tar
    } else {
        let mut unzip = Command::new("unzip");
        unzip.arg("-o").arg(archive).arg("-d").arg(folder);
        for pattern in skipped {
            unzip.arg("-x").arg(pattern);
        }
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
    check(&output, failure)
}

fn check(output: &Output, failure: &str) -> Result<(), String> {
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
