![license](https://img.shields.io/github/license/auroramod/x64-zt-gui.svg)
[![build](https://github.com/auroramod/x64-zt-gui/workflows/Build/badge.svg)](https://github.com/auroramod/x64-zt-gui/actions)
[![discord](https://img.shields.io/discord/945420505157083208?color=%237289DA&label=members&logo=discord&logoColor=%23FFFFFF)](https://discord.gg/RzzXu5EVnh)

# x64-zt-gui

x64-zt-gui is a graphical app for [x64-zt](https://github.com/auroramod/x64-zt). It lets you dump, build and convert zones for supported x64-zt Call of Duty titles extremely easily.

## Download

Get the latest build from the [Releases page](https://github.com/auroramod/x64-zt-gui/releases/tag/latest). Builds are available for Windows, Linux and macOS.

On first launch, make sure to set the path to your game folders and to `zonetool.exe`.

## Guides

- [Transient zones](docs/transient-zones.md): load the weapon models of an H1 mod only when a player needs them.

## Compile from source code

- Install [Rust](https://rustup.rs/) 1.87 or newer.
- Clone the Git repo.
- Run `cargo build --release` and run `target/release/x64-zt-gui.exe`.
