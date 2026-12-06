use crate::disk;
use crate::platform;
use crate::zone;
use memchr::memmem;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering as Atomic};
use std::thread;

pub const MOST_HITS: usize = 1000;
const LISTING_EXTENSIONS: [&str; 2] = ["zone", "csv"];
const MOST_ZONES: usize = u16::MAX as usize;
const NAME_END: u8 = b'\n';
const MOST_READERS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub zone: String,
    pub kind: String,
    pub name: String,
    pub reference: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub total: usize,
    pub zones: usize,
    pub kinds: Vec<(String, usize)>,
    pub all: usize,
}

#[derive(Default)]
pub struct Progress {
    read: AtomicUsize,
    total: AtomicUsize,
}

impl Progress {
    pub fn zones(&self) -> (usize, usize) {
        (
            self.read.load(Atomic::Relaxed),
            self.total.load(Atomic::Relaxed),
        )
    }

    pub fn start(&self, total: usize) {
        self.read.store(0, Atomic::Relaxed);
        self.total.store(total, Atomic::Relaxed);
    }

    pub fn advance(&self) {
        self.read.fetch_add(1, Atomic::Relaxed);
    }
}

#[derive(Clone, Copy, Default)]
struct Entry {
    zone: u16,
    kind: u16,
    reference: bool,
}

pub struct Index {
    lowercase_names: Vec<u8>,
    name_starts: Vec<u32>,
    entry_starts: Vec<u32>,
    entries: Vec<Entry>,
    cased_names: Vec<(u32, Box<str>)>,
    zones: Vec<Box<str>>,
    kinds: Vec<Box<str>>,
}

pub fn has_zone_files(folder: &Path, deeper_levels: u8) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().map(|entry| entry.path()).any(|path| {
        if path.is_dir() {
            deeper_levels > 0 && has_zone_files(&path, deeper_levels - 1)
        } else {
            is_zone_file(&path)
        }
    })
}

fn is_zone_file(path: &Path) -> bool {
    LISTING_EXTENSIONS
        .iter()
        .any(|extension| platform::has_extension(path, extension))
}

fn collect_zone_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for path in disk::sorted_entries(folder) {
        if path.is_dir() {
            collect_zone_files(&path, found);
        } else if is_zone_file(&path) {
            found.push(path);
        }
    }
}

fn read_all(files: &[PathBuf], progress: &Progress) -> Vec<Option<Vec<u8>>> {
    let readers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MOST_READERS);
    let share = files.len().div_ceil(readers).max(1);
    thread::scope(|scope| {
        let workers: Vec<_> = files
            .chunks(share)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|file| {
                            let contents = std::fs::read(file).ok();
                            progress.advance();
                            contents
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .collect()
    })
}

struct Row<'a> {
    kind: &'a [u8],
    name: &'a [u8],
    reference: bool,
}

impl<'a> Row<'a> {
    fn parse(line: &'a [u8]) -> Option<Row<'a>> {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let comma = memchr::memchr(b',', line)?;
        let (kind, rest) = (&line[..comma], &line[comma + 1..]);
        let (name, reference) = match rest.strip_prefix(b",") {
            Some(name) => (name, true),
            None => (rest, false),
        };
        (!kind.is_empty() && !name.is_empty()).then_some(Row {
            kind,
            name,
            reference,
        })
    }
}

#[derive(Default)]
struct Builder {
    name_ids: HashMap<Box<[u8]>, u32>,
    kind_ids: HashMap<Box<[u8]>, u16>,
    lowercase_names: Vec<u8>,
    name_starts: Vec<u32>,
    cased_names: Vec<(u32, Box<str>)>,
    kinds: Vec<Box<str>>,
    zones: Vec<Box<str>>,
    entries_by_name: Vec<(u32, Entry)>,
}

impl Builder {
    fn add_zone(&mut self, name: String, listing: &[u8]) {
        let zone = self.zones.len() as u16;
        self.zones.push(name.into());
        for row in listing.split(|&byte| byte == b'\n').filter_map(Row::parse) {
            let entry = Entry {
                zone,
                kind: self.kind_id(row.kind),
                reference: row.reference,
            };
            let name = self.name_id(row.name);
            self.entries_by_name.push((name, entry));
        }
    }

    fn kind_id(&mut self, kind: &[u8]) -> u16 {
        if let Some(&id) = self.kind_ids.get(kind) {
            return id;
        }
        let id = self.kinds.len() as u16;
        self.kinds.push(String::from_utf8_lossy(kind).into());
        self.kind_ids.insert(kind.into(), id);
        id
    }

    fn name_id(&mut self, name: &[u8]) -> u32 {
        let lowercase = name.to_ascii_lowercase();
        if let Some(&id) = self.name_ids.get(lowercase.as_slice()) {
            return id;
        }
        let id = self.name_starts.len() as u32;
        self.name_starts.push(self.lowercase_names.len() as u32);
        self.lowercase_names.extend_from_slice(&lowercase);
        self.lowercase_names.push(NAME_END);
        if lowercase != name {
            self.cased_names
                .push((id, String::from_utf8_lossy(name).into()));
        }
        self.name_ids.insert(lowercase.into(), id);
        id
    }

    fn finish(mut self) -> Index {
        drop(self.name_ids);
        self.name_starts.push(self.lowercase_names.len() as u32);
        let name_count = self.name_starts.len() - 1;
        let mut entry_starts = vec![0u32; name_count + 1];
        for (name, _) in &self.entries_by_name {
            entry_starts[*name as usize + 1] += 1;
        }
        for name in 0..name_count {
            entry_starts[name + 1] += entry_starts[name];
        }
        let mut next_slot = entry_starts.clone();
        let mut entries = vec![Entry::default(); self.entries_by_name.len()];
        for (name, entry) in self.entries_by_name {
            let slot = &mut next_slot[name as usize];
            entries[*slot as usize] = entry;
            *slot += 1;
        }
        self.lowercase_names.shrink_to_fit();
        Index {
            lowercase_names: self.lowercase_names,
            name_starts: self.name_starts,
            entry_starts,
            entries,
            cased_names: self.cased_names,
            zones: self.zones,
            kinds: self.kinds,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MatchRank {
    Exact,
    Prefix,
    Inside,
}

struct Ranked {
    rank: MatchRank,
    length: usize,
    name: usize,
}

struct Query<'a> {
    name: &'a [u8],
    anchored: bool,
    kind_matches: Vec<bool>,
    only_kind: Option<usize>,
    with_references: bool,
}

impl Query<'_> {
    fn accepts(&self, entry: &Entry) -> bool {
        (self.with_references || !entry.reference) && self.kind_matches[usize::from(entry.kind)]
    }

    fn shows(&self, entry: &Entry) -> bool {
        self.only_kind
            .is_none_or(|kind| kind == usize::from(entry.kind))
    }

    fn rank(&self, lowercase_name: &[u8]) -> MatchRank {
        if lowercase_name == self.name {
            MatchRank::Exact
        } else if lowercase_name.starts_with(self.name) {
            MatchRank::Prefix
        } else {
            MatchRank::Inside
        }
    }
}

impl Index {
    pub fn build(listing: &Path, progress: &Progress) -> Result<Index, String> {
        let mut files = Vec::new();
        collect_zone_files(listing, &mut files);
        if files.is_empty() {
            return Err("No .zone or .csv files in the asset listing".into());
        }
        files.truncate(MOST_ZONES);
        progress.start(files.len());
        let mut builder = Builder::default();
        for (file, contents) in files.iter().zip(read_all(&files, progress)) {
            if let Some(contents) = contents {
                builder.add_zone(zone::name_of(file), &contents);
            }
        }
        Ok(builder.finish())
    }

    fn name_count(&self) -> usize {
        self.name_starts.len() - 1
    }

    fn lowercase_name(&self, name: usize) -> &[u8] {
        let start = self.name_starts[name] as usize;
        let end = self.name_starts[name + 1] as usize - 1;
        &self.lowercase_names[start..end]
    }

    fn display_name(&self, name: usize) -> String {
        match self
            .cased_names
            .binary_search_by_key(&(name as u32), |(id, _)| *id)
        {
            Ok(found) => self.cased_names[found].1.to_string(),
            Err(_) => String::from_utf8_lossy(self.lowercase_name(name)).into_owned(),
        }
    }

    fn entries_of(&self, name: usize) -> &[Entry] {
        let range: Range<usize> =
            self.entry_starts[name] as usize..self.entry_starts[name + 1] as usize;
        &self.entries[range]
    }

    fn names_matching(&self, needle: &[u8], anchored: bool) -> Vec<usize> {
        if needle.is_empty() {
            return (0..self.name_count()).collect();
        }
        let mut names = Vec::new();
        for at in memmem::find_iter(&self.lowercase_names, needle) {
            let name = self
                .name_starts
                .partition_point(|&start| start as usize <= at)
                - 1;
            let starts_name = self.name_starts[name] as usize == at;
            if names.last() != Some(&name) && (starts_name || !anchored) {
                names.push(name);
            }
        }
        names
    }

    fn compare(&self, left: &Ranked, right: &Ranked) -> Ordering {
        (left.rank, left.length)
            .cmp(&(right.rank, right.length))
            .then_with(|| {
                self.lowercase_name(left.name)
                    .cmp(self.lowercase_name(right.name))
            })
    }

    pub fn search(&self, query: &str, with_references: bool, only_kind: Option<&str>) -> Found {
        let text = query.trim().to_ascii_lowercase();
        let (kind_suffix, name) = match text.split_once(',') {
            Some((kind, name)) => (Some(kind), name),
            None => (None, text.as_str()),
        };
        let query = Query {
            name: name.as_bytes(),
            anchored: kind_suffix.is_some(),
            kind_matches: self
                .kinds
                .iter()
                .map(|kind| {
                    kind_suffix.is_none_or(|suffix| kind.to_ascii_lowercase().ends_with(suffix))
                })
                .collect(),
            only_kind: only_kind.map(|wanted| {
                self.kinds
                    .iter()
                    .position(|kind| kind.eq_ignore_ascii_case(wanted))
                    .unwrap_or(usize::MAX)
            }),
            with_references,
        };

        let mut kind_counts = vec![0usize; self.kinds.len()];
        let mut zone_seen = vec![false; self.zones.len()];
        let mut ranked = Vec::new();
        let mut found = Found::default();
        for name in self.names_matching(query.name, query.anchored) {
            let mut shown = false;
            for entry in self
                .entries_of(name)
                .iter()
                .filter(|entry| query.accepts(entry))
            {
                kind_counts[usize::from(entry.kind)] += 1;
                if query.shows(entry) {
                    found.total += 1;
                    zone_seen[usize::from(entry.zone)] = true;
                    shown = true;
                }
            }
            if shown {
                let lowercase = self.lowercase_name(name);
                ranked.push(Ranked {
                    rank: query.rank(lowercase),
                    length: if query.name.is_empty() {
                        0
                    } else {
                        lowercase.len()
                    },
                    name,
                });
            }
        }
        if ranked.len() > MOST_HITS {
            ranked.select_nth_unstable_by(MOST_HITS, |left, right| self.compare(left, right));
            ranked.truncate(MOST_HITS);
        }
        ranked.sort_unstable_by(|left, right| self.compare(left, right));

        found.hits = ranked
            .iter()
            .flat_map(|ranked| {
                let name = self.display_name(ranked.name);
                self.entries_of(ranked.name)
                    .iter()
                    .filter(|entry| query.accepts(entry) && query.shows(entry))
                    .map(move |entry| Hit {
                        zone: self.zones[usize::from(entry.zone)].to_string(),
                        kind: self.kinds[usize::from(entry.kind)].to_string(),
                        name: name.clone(),
                        reference: entry.reference,
                    })
            })
            .take(MOST_HITS)
            .collect();
        found.zones = zone_seen.iter().filter(|seen| **seen).count();
        found.all = kind_counts.iter().sum();
        found.kinds = kind_counts
            .into_iter()
            .enumerate()
            .filter(|(_, count)| *count > 0)
            .map(|(kind, count)| (self.kinds[kind].to_string(), count))
            .collect();
        found
            .kinds
            .sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
        found
    }
}
