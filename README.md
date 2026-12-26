![license](https://img.shields.io/github/license/auroramod/x64-zt-gui.svg)
[![build](https://github.com/auroramod/x64-zt-gui/workflows/Build/badge.svg)](https://github.com/auroramod/x64-zt-gui/actions)
[![discord](https://img.shields.io/discord/945420505157083208?color=%237289DA&label=members&logo=discord&logoColor=%23FFFFFF)](https://discord.gg/RzzXu5EVnh)

# x64-zt-gui

x64-zt-gui is a graphical app for [x64-zt](https://github.com/auroramod/x64-zt). It lets you dump, build and convert zones for supported x64-zt Call of Duty titles extremely easily.

<p align="center">
  <img src="docs/images/main.png" alt="x64-zt-gui window" width="420">
</p>

## Download

- [Windows](https://github.com/auroramod/x64-zt-gui/releases/latest/download/x64-zt-gui.exe)
- [Ubuntu and Debian](https://github.com/auroramod/x64-zt-gui/releases/latest/download/x64-zt-gui-ubuntu-x86_64)
- [Arch Linux](https://github.com/auroramod/x64-zt-gui/releases/latest/download/x64-zt-gui-arch-x86_64)
- [macOS (Apple Silicon)](https://github.com/auroramod/x64-zt-gui/releases/latest/download/x64-zt-gui-macos-arm64)

Open the file. On Linux and macOS, run `chmod +x` on it first.

The first launch can install x64-zt-gui as an app. It then downloads the latest x64-zt develop build, finds your Steam games and shows a short tutorial.

x64-zt updates itself at launch. If you select your own `zonetool.exe`, the app uses that file and does not update it.

## Guides

- [Transient zones](docs/transient-zones.md): load the weapon models of an H1 mod only when a player needs them.

## Compile from source code

- Install [Rust](https://rustup.rs/) 1.87 or newer.
- Clone the Git repo.
- Run `cargo build --release` and run `target/release/x64-zt-gui.exe`.
