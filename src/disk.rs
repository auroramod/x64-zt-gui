use crate::platform;
use std::io;
use std::path::{Path, PathBuf};

const BYTES_PER_KILOBYTE: u64 = 1024;
const BYTES_PER_MEGABYTE: u64 = 1024 * BYTES_PER_KILOBYTE;
const BYTES_PER_GIGABYTE: u64 = 1024 * BYTES_PER_MEGABYTE;

pub fn sorted_entries(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort_by_key(|path| platform::file_name(path).to_lowercase());
    paths
}

pub fn find_named(folder: &Path, name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect_named(folder, name, &mut found);
    found
}

fn collect_named(folder: &Path, name: &str, found: &mut Vec<PathBuf>) {
    for path in sorted_entries(folder) {
        if path.is_dir() {
            collect_named(&path, name, found);
        } else if platform::file_name(&path) == name {
            found.push(path);
        }
    }
}

pub fn remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

pub fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    create_parent(to)?;
    if to.exists() {
        remove(to)?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_path(from, to)?;
    remove(from)
}

pub fn copy_path(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        create_parent(to)?;
        return std::fs::copy(from, to).map(drop);
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        copy_path(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

fn create_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(parent) => std::fs::create_dir_all(parent),
        None => Ok(()),
    }
}

pub fn size_of(path: &Path) -> u64 {
    if !path.is_dir() {
        return path.metadata().map_or(0, |metadata| metadata.len());
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|entry| size_of(&entry.path())).sum()
}

pub fn size_text(bytes: u64) -> String {
    if bytes >= BYTES_PER_GIGABYTE {
        format!("{:.1} GB", bytes as f64 / BYTES_PER_GIGABYTE as f64)
    } else if bytes >= BYTES_PER_MEGABYTE {
        format!("{:.0} MB", bytes as f64 / BYTES_PER_MEGABYTE as f64)
    } else {
        format!("{} KB", bytes.div_ceil(BYTES_PER_KILOBYTE))
    }
}
