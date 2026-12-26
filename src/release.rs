use crate::download;
use crate::zonetool;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RELEASES: &str = "https://api.github.com/repos/auroramod/x64-zt/releases?per_page=10";
const DOWNLOADS: &str = "https://github.com/auroramod/x64-zt/releases/download/";
const ASSET: &str = "Release.zonetool.zip";
const UPLOADED: &str = "uploaded";
const DIGEST_PREFIX: &str = "sha256:";
const MANAGED_FOLDER: &str = "x64-zt";
const LEGACY_FOLDER: &str = "zonetool";
const BUILD_FILE: &str = "build.json";
const BUILD_FILE_PARTIAL: &str = "build.json.tmp";
const BUILD_PREFIX: &str = "build-";
const STAGING_PREFIX: &str = "staging-";
const ARCHIVE: &str = "download.zip";
const DEEPEST_EXECUTABLE: u8 = 3;
const CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);
const STAGING_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
const COMMIT_LENGTH: usize = 40;
const SHORT_COMMIT_LENGTH: usize = 7;
const HASH_BLOCK_BYTES: usize = 256 * 1024;
const NO_RELEASE: &str = "No x64-zt build on GitHub";
const DAMAGED: &str = "Download damaged, try again";
const CANCELLED: &str = "Download cancelled";
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Build {
    published: String,
    folder: String,
    #[serde(default)]
    commit: String,
    #[serde(default)]
    checked: u64,
}

impl Build {
    pub fn label(&self) -> String {
        let date = Stamp::parse(&self.published)
            .and_then(Stamp::local)
            .and_then(|stamp| stamp.text())
            .unwrap_or_else(|| self.published.clone());
        match self.commit.get(..SHORT_COMMIT_LENGTH) {
            Some(commit) => format!("{date} ({commit})"),
            None => date,
        }
    }
}

#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn set(&self, done: u64, total: u64) {
        self.done.store(done, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    pub fn bytes(&self) -> Option<(u64, u64)> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.done.load(Ordering::Relaxed).min(total), total))
    }
}

pub enum Update {
    Current,
    Installed(Build),
}

#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    #[serde(default)]
    target_commitish: String,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

struct Offer {
    published: String,
    commit: String,
    asset: Asset,
}

fn managed_folder(base: &Path) -> PathBuf {
    base.join(MANAGED_FOLDER)
}

pub fn installed(base: &Path) -> Option<Build> {
    let folder = managed_folder(base);
    let text = std::fs::read_to_string(folder.join(BUILD_FILE)).ok()?;
    let build: Build = serde_json::from_str(&text).ok()?;
    find_executable(&folder.join(&build.folder), DEEPEST_EXECUTABLE)?;
    Some(build)
}

pub fn executable(base: &Path) -> Option<PathBuf> {
    let build = installed(base)?;
    find_executable(&managed_folder(base).join(build.folder), DEEPEST_EXECUTABLE)
}

pub fn is_legacy_download(base: &Path, configured: &str) -> bool {
    is_legacy_path(base, configured) && installed(base).is_none()
}

pub fn is_legacy_path(base: &Path, configured: &str) -> bool {
    !configured.is_empty() && Path::new(configured).starts_with(base.join(LEGACY_FOLDER))
}

pub fn is_due(base: &Path) -> bool {
    installed(base).is_none_or(|build| {
        build.commit.is_empty()
            || now_seconds().saturating_sub(build.checked) >= CHECK_INTERVAL.as_secs()
    })
}

pub fn update(base: &Path, progress: &Progress) -> Result<Update, String> {
    let offer = latest_offer()?;
    let current = installed(base);
    if let Some(mut build) = current.filter(|build| build.published >= offer.published) {
        build.checked = now_seconds();
        if build.published == offer.published {
            build.commit = offer.commit;
        }
        write_build(base, &build)?;
        return Ok(Update::Current);
    }
    let folder = managed_folder(base);
    let staging = folder.join(format!("{STAGING_PREFIX}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let result = fetch(&folder, &staging, &offer, progress);
    let _ = std::fs::remove_dir_all(&staging);
    let build = Build {
        published: offer.published,
        commit: offer.commit,
        folder: result?,
        checked: now_seconds(),
    };
    write_build(base, &build)?;
    Ok(Update::Installed(build))
}

pub fn remove_old_builds(base: &Path) {
    let folder = managed_folder(base);
    let Some(current) = installed(base) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old_build = name.starts_with(BUILD_PREFIX) && name != current.folder;
        let abandoned = name.starts_with(STAGING_PREFIX)
            && entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > STAGING_LIFETIME));
        if !old_build && !abandoned {
            continue;
        }
        let doomed = folder.join(format!("{STAGING_PREFIX}old-{name}"));
        if std::fs::rename(entry.path(), &doomed).is_ok() {
            let _ = std::fs::remove_dir_all(&doomed);
        }
    }
}

fn latest_offer() -> Result<Offer, String> {
    let text = download::text(RELEASES).map_err(|_| "Could not reach GitHub".to_string())?;
    let releases: Vec<Release> =
        serde_json::from_str(&text).map_err(|_| "GitHub sent an unknown answer".to_string())?;
    pick_offer(releases).ok_or_else(|| NO_RELEASE.to_string())
}

fn pick_offer(releases: Vec<Release>) -> Option<Offer> {
    releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let prerelease = release.prerelease;
            let commit = commit_of(&release);
            let published = release.published_at?;
            let asset = release.assets.into_iter().find(|asset| {
                asset.name == ASSET
                    && asset.state == UPLOADED
                    && asset.browser_download_url.starts_with(DOWNLOADS)
            })?;
            Some((
                prerelease,
                Offer {
                    published,
                    commit,
                    asset,
                },
            ))
        })
        .max_by(|(a_pre, a), (b_pre, b)| (a_pre, &a.published).cmp(&(b_pre, &b.published)))
        .map(|(_, offer)| offer)
}

fn fetch(
    folder: &Path,
    staging: &Path,
    offer: &Offer,
    progress: &Progress,
) -> Result<String, String> {
    std::fs::create_dir_all(staging)
        .map_err(|error| format!("Could not create folder: {error}"))?;
    let archive = staging.join(ARCHIVE);
    let total = offer.asset.size;
    progress.set(0, total);
    download::file(&offer.asset.browser_download_url, &archive, |done| {
        progress.set(done, total);
        !progress.is_cancelled()
    })?;
    progress.set(total, total);
    verify(&archive, &offer.asset)?;
    let contents = staging.join("contents");
    std::fs::create_dir_all(&contents)
        .map_err(|error| format!("Could not create folder: {error}"))?;
    download::unpack_program(&archive, &contents)?;
    find_executable(&contents, DEEPEST_EXECUTABLE)
        .ok_or_else(|| format!("{} is not in the download", zonetool::EXECUTABLE))?;
    if progress.is_cancelled() {
        return Err(CANCELLED.into());
    }
    let stamp: String = offer
        .published
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let name = format!("{BUILD_PREFIX}{stamp}");
    let target = folder.join(&name);
    let _ = std::fs::remove_dir_all(&target);
    std::fs::rename(&contents, &target)
        .map_err(|error| format!("Could not install the build: {error}"))?;
    Ok(name)
}

fn verify(archive: &Path, asset: &Asset) -> Result<(), String> {
    let mut file = std::fs::File::open(archive).map_err(|_| DAMAGED.to_string())?;
    if file.metadata().map_or(0, |metadata| metadata.len()) != asset.size {
        return Err(DAMAGED.into());
    }
    let Some(expected) = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix(DIGEST_PREFIX))
    else {
        return Ok(());
    };
    let mut hasher = Sha256::new();
    let mut block = vec![0u8; HASH_BLOCK_BYTES];
    loop {
        let read = file.read(&mut block).map_err(|_| DAMAGED.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&block[..read]);
    }
    let found: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if found.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(DAMAGED.into())
    }
}

fn write_build(base: &Path, build: &Build) -> Result<(), String> {
    let folder = managed_folder(base);
    let failure = |error: std::io::Error| format!("Could not save the build: {error}");
    let text = serde_json::to_string_pretty(build).map_err(|error| error.to_string())?;
    let partial = folder.join(BUILD_FILE_PARTIAL);
    std::fs::write(&partial, text).map_err(failure)?;
    std::fs::rename(&partial, folder.join(BUILD_FILE)).map_err(failure)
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

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn commit_of(release: &Release) -> String {
    let is_hash = |word: &&str| {
        word.len() == COMMIT_LENGTH && word.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    let target = release.target_commitish.as_str();
    let body = release.body.as_deref().unwrap_or_default();
    std::iter::once(target)
        .chain(body.split(|letter: char| !letter.is_ascii_alphanumeric()))
        .find(is_hash)
        .unwrap_or_default()
        .to_string()
}

struct Stamp {
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
}

impl Stamp {
    fn parse(text: &str) -> Option<Stamp> {
        let part = |range: std::ops::Range<usize>| text.get(range)?.parse().ok();
        Some(Stamp {
            year: part(0..4)?,
            month: part(5..7)?,
            day: part(8..10)?,
            hour: part(11..13)?,
            minute: part(14..16)?,
        })
    }

    #[cfg(windows)]
    fn local(self) -> Option<Stamp> {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
        let utc = SYSTEMTIME {
            wYear: self.year,
            wMonth: self.month,
            wDay: self.day,
            wHour: self.hour,
            wMinute: self.minute,
            ..Default::default()
        };
        let mut local = SYSTEMTIME::default();
        let converted =
            unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) };
        (converted != 0).then_some(Stamp {
            year: local.wYear,
            month: local.wMonth,
            day: local.wDay,
            hour: local.wHour,
            minute: local.wMinute,
        })
    }

    #[cfg(unix)]
    fn local(self) -> Option<Stamp> {
        let mut time: libc::tm = unsafe { std::mem::zeroed() };
        time.tm_year = i32::from(self.year) - 1900;
        time.tm_mon = i32::from(self.month) - 1;
        time.tm_mday = i32::from(self.day);
        time.tm_hour = i32::from(self.hour);
        time.tm_min = i32::from(self.minute);
        let seconds = unsafe { libc::timegm(&mut time) };
        if unsafe { libc::localtime_r(&seconds, &mut time) }.is_null() {
            return None;
        }
        Some(Stamp {
            year: u16::try_from(time.tm_year + 1900).ok()?,
            month: u16::try_from(time.tm_mon + 1).ok()?,
            day: u16::try_from(time.tm_mday).ok()?,
            hour: u16::try_from(time.tm_hour).ok()?,
            minute: u16::try_from(time.tm_min).ok()?,
        })
    }

    fn text(&self) -> Option<String> {
        let month = MONTHS.get(usize::from(self.month).checked_sub(1)?)?;
        Some(format!(
            "{:02}:{:02}, {} {month} {}",
            self.hour, self.minute, self.day, self.year
        ))
    }
}
