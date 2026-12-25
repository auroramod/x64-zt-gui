use crate::platform::{self, WithoutConsoleWindow};
use crate::zone;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const LIST_COMMAND: &[u8] = b"listzones";
const TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const LOG_LINE_PREFIX: char = '[';
const ERROR_PREFIX: &str = "error:";
const CACHE_FOLDER: &str = "cache";
const CACHE_EXTENSION: &str = "zones";
const STAMP_FILES: [&str; 5] = [".build.info", ".product.db", "cod23", "cod24", "cod25"];
const INDEX_FOLDER: [&str; 2] = ["Data", "data"];

fn cache_file(base: &Path, game: &str) -> PathBuf {
    base.join(CACHE_FOLDER)
        .join(format!("{game}.{CACHE_EXTENSION}"))
}

fn stamp(root: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    platform::path_text(root).to_lowercase().hash(&mut hasher);
    let index = root.join(INDEX_FOLDER[0]).join(INDEX_FOLDER[1]);
    let mut files: Vec<PathBuf> = STAMP_FILES.iter().map(|name| root.join(name)).collect();
    if let Ok(entries) = std::fs::read_dir(&index) {
        files.extend(
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| platform::has_extension(path, "idx")),
        );
    }
    files.sort();
    for file in files {
        let Ok(metadata) = std::fs::metadata(&file) else {
            continue;
        };
        platform::file_name(&file).hash(&mut hasher);
        metadata.len().hash(&mut hasher);
        if let Ok(modified) = metadata.modified() {
            modified.hash(&mut hasher);
        }
    }
    hasher.finish()
}

pub fn cached(base: &Path, game: &str, root: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(cache_file(base, game)).ok()?;
    let mut lines = text.lines();
    let stored: u64 = lines.next()?.parse().ok()?;
    if stored != stamp(root) {
        return None;
    }
    let names: Vec<String> = lines.map(str::to_owned).collect();
    (!names.is_empty()).then_some(names)
}

pub fn store(base: &Path, game: &str, root: &Path, names: &[String]) {
    let file = cache_file(base, game);
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let mut text = stamp(root).to_string();
    for name in names {
        text.push('\n');
        text.push_str(name);
    }
    let _ = std::fs::write(file, text);
}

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
        .stderr(Stdio::piped())
        .without_console_window()
        .spawn()
        .map_err(|error| format!("Could not start zonetool: {error}"))?;
    let mut stdout = child.stdout.take().ok_or("Could not read zonetool")?;
    let mut stderr = child.stderr.take().ok_or("Could not read zonetool")?;
    let reader = std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stdout.read_to_end(&mut output);
        output
    });
    let errors = std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stderr.read_to_end(&mut output);
        output
    });
    let status = wait_with_timeout(&mut child);
    let output = reader.join().unwrap_or_default();
    let errors = errors.join().unwrap_or_default();
    match status {
        None => return Err("zonetool took too long".into()),
        Some(status) if !status.success() => {
            return Err(failure(&errors)
                .or_else(|| failure(&output))
                .unwrap_or_else(|| "zonetool failed to list zones".into()));
        }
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

fn failure(output: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(output);
    let line = text
        .lines()
        .find_map(|line| line.trim().strip_prefix(ERROR_PREFIX))?
        .trim();
    let mut characters = line.chars();
    let first = characters.next()?;
    Some(first.to_uppercase().chain(characters).collect())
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
