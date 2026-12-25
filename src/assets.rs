mod index;

pub use index::{Found, Index, Progress};

use crate::download;
use crate::game::Game;
use crate::settings::Settings;
use std::path::{Path, PathBuf};

const LISTING_FOLDER: &str = "asset_listing";
const DEEPEST_LISTING_FOLDER: u8 = 4;
const DOCS_SITE: &str = "https://docs.auroramod.dev";
const DOCS_PAGE: &str = "https://docs.auroramod.dev/x64-zt";

pub fn listing_url(game: Game) -> Option<&'static str> {
    Some(match game {
        Game::Iw6 => {
            "https://docs.auroramod.dev/assets/files/iw6_asset_listing-8351b1a7108cdcae063b8f4c5cba6b57.zip"
        }
        Game::Iw7 => {
            "https://docs.auroramod.dev/assets/files/iw7_asset_listing-369e1d39d7a978353ada96d785323dc8.zip"
        }
        Game::Iw8 => {
            "https://docs.auroramod.dev/assets/files/iw8_asset_listing-465b425eb9ffd60b56c7614e87c7cb15.zip"
        }
        Game::S1 => {
            "https://docs.auroramod.dev/assets/files/s1_asset_listing-9e064891a7585f670fedfdc233a88aa4.zip"
        }
        Game::S2 => {
            "https://docs.auroramod.dev/assets/files/s2_asset_listing-faf88d18cbb31b35571aca597412e785.zip"
        }
        Game::S4 => {
            "https://docs.auroramod.dev/assets/files/s4_asset_listing-329b1b15c7d116116052355878f87119.zip"
        }
        Game::H1 => {
            "https://docs.auroramod.dev/assets/files/h1_asset_listing-0bc2f780998009e0be7fcc48d6155b2e.zip"
        }
        Game::H2 => {
            "https://docs.auroramod.dev/assets/files/h2_asset_listing-fb616758e7826b401553289252bcc228.zip"
        }
        Game::Iw3
        | Game::Iw4
        | Game::Iw5
        | Game::Iw9
        | Game::Jup
        | Game::T7
        | Game::T9
        | Game::T10
        | Game::Sat => {
            return None;
        }
    })
}

fn download_folder(base: &Path, game: Game) -> PathBuf {
    base.join(LISTING_FOLDER).join(game.name())
}

pub fn find_listing(settings: &Settings, base: &Path, game: Game) -> Option<PathBuf> {
    let chosen = settings
        .asset_listing(game)
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir());
    chosen.or_else(|| {
        Some(download_folder(base, game))
            .filter(|folder| index::has_zone_files(folder, DEEPEST_LISTING_FOLDER))
    })
}

fn published_url(game: Game) -> Option<String> {
    let page = download::text(DOCS_PAGE).ok()?;
    let start = format!("/assets/files/{}_asset_listing-", game.name());
    let at = page.find(&start)?;
    let end = at + page[at..].find(".zip")? + ".zip".len();
    Some(format!("{DOCS_SITE}{}", &page[at..end]))
}

pub fn download_listing(base: &Path, game: Game) -> Result<PathBuf, String> {
    let fallback = listing_url(game)
        .ok_or_else(|| format!("No {} asset listing to download", game.label()))?;
    let url = published_url(game).unwrap_or_else(|| fallback.to_string());
    let folder = download_folder(base, game);
    download::archive(&url, &folder)?;
    if index::has_zone_files(&folder, DEEPEST_LISTING_FOLDER) {
        Ok(folder)
    } else {
        Err("No .zone or .csv files in the download".into())
    }
}

pub fn listing_bytes(base: &Path, game: Game) -> Option<u64> {
    download::downloaded_bytes(&download_folder(base, game))
}
