use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(name = "xtask", about = "Project workflow tasks")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    UpdateGodotAddons(UpdateGodotAddonsArgs),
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
        let Command::UpdateGodotAddons(args) = cli.command;
        assert_eq!(args.addon, GodotAddonSelection::All);
        assert!(!args.dry_run);
        assert!(args.ref_name.is_none());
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
        let Command::UpdateGodotAddons(args) = cli.command;
        assert_eq!(args.addon, GodotAddonSelection::Aseprite);
        assert_eq!(args.ref_name.as_deref(), Some("v9.8.0"));
        assert!(args.dry_run);
    }
}
