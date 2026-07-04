use anyhow::Result;
use clap::{Args, Parser, Subcommand, ValueEnum};
use gdxtask::{addons, paths, update};

const DEFAULT_USER_AGENT: &str = "topdown-xtask";

#[derive(Debug, Parser)]
#[command(name = "xtask", about = "Project workflow tasks")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    UpdateGdext(update::gdext::UpdateGdextArgs),
    UpdateGodotAddons(UpdateGodotAddonsCommand),
}

#[derive(Debug, Args)]
struct UpdateGodotAddonsCommand {
    #[arg(long, value_enum, default_value_t = GodotAddonSelection::All)]
    addon: GodotAddonSelection,
    #[command(flatten)]
    args: addons::UpdateGodotAddonsArgs,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum GodotAddonSelection {
    All,
    Ldtk,
    Aseprite,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = paths::ProjectPaths::discover(&paths::Layout::default())?;
    paths.validate(&paths::Validate {
        godot_addons_dir: true,
        ..paths::Validate::default()
    })?;

    match cli.command {
        Command::UpdateGdext(mut args) => {
            use_default_user_agent(&mut args.user_agent);
            update::gdext::execute(&paths, args)
        }
        Command::UpdateGodotAddons(mut command) => {
            use_default_user_agent(&mut command.args.user_agent);
            addons::execute(&paths, ADDONS, command.addon.into(), command.args)
        }
    }
}

impl From<GodotAddonSelection> for addons::AddonSelection<'static> {
    fn from(selection: GodotAddonSelection) -> Self {
        match selection {
            GodotAddonSelection::All => Self::All,
            GodotAddonSelection::Ldtk => Self::One("ldtk"),
            GodotAddonSelection::Aseprite => Self::One("aseprite"),
        }
    }
}

fn use_default_user_agent(user_agent: &mut String) {
    if user_agent == "gdxtask" {
        *user_agent = DEFAULT_USER_AGENT.to_owned();
    }
}

const ADDONS: &[addons::AddonSpec] = &[
    addons::AddonSpec {
        label: "ldtk",
        repo: "heygleeson/godot-ldtk-importer",
        package_dir: "ldtk-importer",
        target_dir: "addons/ldtk-importer",
        download: addons::DownloadKind::ReleaseAssetZip,
    },
    addons::AddonSpec {
        label: "aseprite",
        repo: "viniciusgerevini/godot-aseprite-wizard",
        package_dir: "AsepriteWizard",
        target_dir: "addons/AsepriteWizard",
        download: addons::DownloadKind::Zipball,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_to_all_addons() {
        let cli = Cli::try_parse_from(["xtask", "update-godot-addons"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::UpdateGodotAddons(UpdateGodotAddonsCommand {
                addon: GodotAddonSelection::All,
                args: addons::UpdateGodotAddonsArgs {
                    dry_run: false,
                    ref_name: None,
                    ..
                },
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
            Command::UpdateGodotAddons(UpdateGodotAddonsCommand {
                addon: GodotAddonSelection::Aseprite,
                args: addons::UpdateGodotAddonsArgs {
                    ref_name: Some(_),
                    dry_run: true,
                    ..
                },
            })
        ));
    }

    #[test]
    fn parses_update_gdext_defaults() {
        let cli = Cli::try_parse_from(["xtask", "update-gdext"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::UpdateGdext(update::gdext::UpdateGdextArgs {
                dry_run: false,
                skip_lockfile: false,
                ..
            })
        ));
    }
}
