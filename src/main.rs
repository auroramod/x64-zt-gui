#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod assets;
mod casc;
mod disk;
mod download;
mod editors;
mod game;
mod install;
mod job;
mod log;
mod platform;
mod release;
mod settings;
mod shortcut;
mod steam;
mod storage;
mod syntax;
mod text_file;
mod transient;
mod tree;
mod ui;
mod xmodel;
mod zone;
mod zonetool;

fn main() {
    if std::env::args().any(|argument| argument == install::UNINSTALL_ARGUMENT) {
        return install::uninstall();
    }
    install::clean_up();
    shortcut::refresh();
    ui::run();
}
