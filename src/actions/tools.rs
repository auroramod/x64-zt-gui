use super::{Environment, game_folder};
use crate::game::Game;
use crate::job::{Job, Step};
use crate::log::Kind;
use crate::platform;
use crate::settings::Settings;
use crate::zone;
use crate::zonetool::{Command, Invocation, ZoneTool};
use std::path::Path;

const LISTING_FOLDER: &str = "asset_listing";

pub fn run_tool(
    settings: &Settings,
    environment: &Environment,
    game: Game,
    tool: ZoneTool,
    zone: &str,
) -> Result<Job, String> {
    let root = game_folder(settings, game)?;
    let name = zone::name_of(Path::new(zone));
    let title = format!("{} {name}", tool.label());
    let arguments = Invocation::new(settings, game, &root).arguments(Command::Tool { tool, zone });
    let mut steps = vec![environment.run(title.clone(), arguments, &root)];
    match tool {
        ZoneTool::Verify => {}
        ZoneTool::ListAssets => {
            let listing = root
                .join(LISTING_FOLDER)
                .join(game.name())
                .join(zone::csv(&name));
            steps.push(Step::native("Listing", move |context| {
                if listing.is_file() {
                    context.log(
                        Kind::Plain,
                        format!("Wrote {}", platform::path_text(&listing)),
                    );
                    context.after.reveal = Some(listing);
                }
                Ok(())
            }));
        }
        ZoneTool::GenerateCsv => steps.push(Step::native("Refresh", move |context| {
            context.after.refresh.push(game);
            Ok(())
        })),
    }
    Ok(environment.job(settings, title, steps))
}
