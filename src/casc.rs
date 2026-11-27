use crate::platform::{self, WithoutConsoleWindow};
use crate::zone;
use std::io::Read;
use std::path::Path;
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const LIST_COMMAND: &[u8] = b"listzones";
const TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const LOG_LINE_PREFIX: char = '[';

pub fn list_zones(
    exe: &Path,
    arguments: &[String],
    runner: &str,
    root: &Path,
) -> Result<Vec<String>, String> {
    if !supports_listing(exe) {
        return Err("This zonetool cannot list zones".into());
    }
    let mut child = platform::executable_command(exe, runner)
        .args(arguments)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .without_console_window()
        .spawn()
        .map_err(|error| format!("Could not start zonetool: {error}"))?;
    let mut stdout = child.stdout.take().ok_or("Could not read zonetool")?;
    let reader = std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stdout.read_to_end(&mut output);
        output
    });
    let status = wait_with_timeout(&mut child);
    let output = reader.join().unwrap_or_default();
    match status {
        None => return Err("zonetool took too long".into()),
        Some(status) if !status.success() => return Err("zonetool failed to list zones".into()),
        Some(_) => {}
    }
    let fastfile_suffix = format!(".{}", zone::FASTFILE_EXTENSION);
    let names: Vec<String> = String::from_utf8_lossy(&output)
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.starts_with(LOG_LINE_PREFIX)
                && line.to_ascii_lowercase().ends_with(&fastfile_suffix)
        })
        .map(str::to_owned)
        .collect();
    if names.is_empty() {
        return Err("No zones found".into());
    }
    Ok(names)
}

fn supports_listing(exe: &Path) -> bool {
    std::fs::read(exe).is_ok_and(|bytes| memchr::memmem::find(&bytes, LIST_COMMAND).is_some())
}

fn wait_with_timeout(child: &mut Child) -> Option<ExitStatus> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if started.elapsed() < TIMEOUT => std::thread::sleep(POLL_INTERVAL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
