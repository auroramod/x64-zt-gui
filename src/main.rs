#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod assets;
mod casc;
mod disk;
mod download;
mod editors;
mod game;
mod job;
mod log;
mod platform;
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
    shortcut::refresh();
    ui::run();
}
