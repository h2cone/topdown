mod cli;
mod paths;
mod update_gdext;
mod update_godot_addons;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Command};

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = paths::ProjectPaths::discover()?;

    match cli.command {
        Command::UpdateGdext(args) => update_gdext::execute(&paths, args),
        Command::UpdateGodotAddons(args) => update_godot_addons::execute(&paths, args),
    }
}
