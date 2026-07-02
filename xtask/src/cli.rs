use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(name = "xtask", about = "Project workflow tasks")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    UpdateGdext(UpdateGdextArgs),
    UpdateGodotAddons(UpdateGodotAddonsArgs),
}

#[derive(Debug, Args)]
pub struct UpdateGdextArgs {
    #[arg(long, default_value = "https://github.com/godot-rust/gdext.git")]
    pub repo_url: String,
    #[arg(long, default_value = "master")]
    pub branch: String,
    #[arg(long)]
    pub dry_run: bool,
    #[arg(long)]
    pub skip_lockfile: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum GodotAddonSelection {
    All,
    Ldtk,
    Aseprite,
}

#[derive(Debug, Args)]
pub struct UpdateGodotAddonsArgs {
    #[arg(long, value_enum, default_value_t = GodotAddonSelection::All)]
    pub addon: GodotAddonSelection,
    /// Pin to a specific git ref (tag or branch). Single-addon only.
    #[arg(long = "ref")]
    pub ref_name: Option<String>,
    #[arg(long)]
    pub dry_run: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_to_all_addons() {
        let cli = Cli::try_parse_from(["xtask", "update-godot-addons"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::UpdateGodotAddons(UpdateGodotAddonsArgs {
                addon: GodotAddonSelection::All,
                dry_run: false,
                ref_name: None,
            })
        ));
    }

    #[test]
    fn parses_single_addon_with_ref() {
        let cli = Cli::try_parse_from([
            "xtask",
            "update-godot-addons",
            "--addon",
            "aseprite",
            "--ref",
            "v9.8.0",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::UpdateGodotAddons(UpdateGodotAddonsArgs {
                addon: GodotAddonSelection::Aseprite,
                ref_name: Some(_),
                dry_run: true,
            })
        ));
    }

    #[test]
    fn parses_update_gdext_defaults() {
        let cli = Cli::try_parse_from(["xtask", "update-gdext"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::UpdateGdext(UpdateGdextArgs {
                dry_run: false,
                skip_lockfile: false,
                ..
            })
        ));
    }
}
