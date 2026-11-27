#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod assets;
mod casc;
mod disk;
mod download;
mod game;
mod job;
mod log;
mod platform;
mod settings;
mod shortcut;
mod steam;
mod storage;
mod tree;
mod ui;
mod zone;
mod zonetool;

fn main() {
    shortcut::replace_legacy();
    ui::run();
}
