use crate::install;
use crate::platform;
use crate::settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

const APPLICATION_FOLDER: &str = "x64-zt-gui";
const LEGACY_APPLICATION_FOLDER: &str = "pyon";
const SETTINGS_FILE: &str = "settings.json";
const HISTORY_FILE: &str = "history.log";
const LOG_FOLDER: &str = "logs";
const WRITE_PROBE: &str = ".x64-zt-gui-write-test";
const MANAGED_FOLDER: &str = "x64-zt";
const WRITER_THREAD: &str = "settings";

pub fn folder() -> PathBuf {
    if install::is_running_installed() {
        if let Some(folder) = install::data_folder() {
            return folder;
        }
    }
    platform::executable_folder()
        .filter(|folder| is_writable(folder))
        .unwrap_or_else(config_folder)
}

pub fn config_folder() -> PathBuf {
    platform::config_folder().join(APPLICATION_FOLDER)
}

pub fn hand_over(settings: &Settings, from: &Path, to: &Path) {
    let _ = std::fs::create_dir_all(to);
    if to.join(SETTINGS_FILE).exists() {
        return;
    }
    if let Ok(text) = serde_json::to_string_pretty(settings) {
        write_atomically(to, SETTINGS_FILE, &text);
    }
    let _ = std::fs::copy(from.join(HISTORY_FILE), to.join(HISTORY_FILE));
    let _ = std::fs::rename(from.join(MANAGED_FOLDER), to.join(MANAGED_FOLDER));
}

pub fn remove_data(folder: &Path) {
    let _ = std::fs::remove_file(folder.join(SETTINGS_FILE));
    let _ = std::fs::remove_file(folder.join(HISTORY_FILE));
    let _ = std::fs::remove_dir_all(folder.join(LOG_FOLDER));
    let _ = std::fs::remove_dir_all(folder.join(MANAGED_FOLDER));
}

pub fn log_folder(folder: &Path) -> PathBuf {
    folder.join(LOG_FOLDER)
}

pub fn load_settings(folder: &Path) -> Option<Settings> {
    let legacy = platform::config_folder().join(LEGACY_APPLICATION_FOLDER);
    let text = std::fs::read_to_string(folder.join(SETTINGS_FILE))
        .or_else(|_| std::fs::read_to_string(legacy.join(SETTINGS_FILE)))
        .ok()?;
    Some(Settings::from_json(&text))
}

pub fn load_history(folder: &Path) -> Option<String> {
    std::fs::read_to_string(folder.join(HISTORY_FILE)).ok()
}

fn is_writable(folder: &Path) -> bool {
    let probe = folder.join(WRITE_PROBE);
    let written = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    written
}

fn write_atomically(folder: &Path, name: &str, text: &str) {
    let _ = std::fs::create_dir_all(folder);
    let temporary = folder.join(format!("{name}.tmp"));
    if std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, folder.join(name));
    }
}

enum Message {
    Settings(Box<Settings>),
    History(String),
}

pub struct Writer {
    sender: mpsc::Sender<Message>,
}

impl Writer {
    pub fn start(folder: PathBuf) -> Writer {
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name(WRITER_THREAD.into())
            .spawn(move || write_latest(&folder, &receiver))
            .expect("settings thread starts");
        Writer { sender }
    }

    pub fn save_settings(&self, settings: &Settings) {
        let _ = self
            .sender
            .send(Message::Settings(Box::new(settings.clone())));
    }

    pub fn save_history(&self, history: String) {
        let _ = self.sender.send(Message::History(history));
    }
}

fn write_latest(folder: &Path, receiver: &mpsc::Receiver<Message>) {
    while let Ok(first) = receiver.recv() {
        let (mut settings, mut history) = (None, None);
        for message in std::iter::once(first).chain(receiver.try_iter()) {
            match message {
                Message::Settings(newer) => settings = Some(newer),
                Message::History(newer) => history = Some(newer),
            }
        }
        if let Some(text) =
            settings.and_then(|settings| serde_json::to_string_pretty(&settings).ok())
        {
            write_atomically(folder, SETTINGS_FILE, &text);
        }
        match history {
            Some(text) if text.is_empty() => {
                let _ = std::fs::remove_file(folder.join(HISTORY_FILE));
            }
            Some(text) => write_atomically(folder, HISTORY_FILE, &text),
            None => {}
        }
    }
}
