//! Clap CLI command definitions for `rect-rs`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use rect_rs_core::{
    config::OptionOverrides,
    model::{OnMissing, ScreenSelector},
};

/// Declarative, daemonless, agent-first macOS multi-window layout CLI.
#[derive(Debug, Parser)]
#[command(name = "rect-rs", version, about, long_about = None)]
pub struct Cli {
    /// Path to configuration file (defaults to `$RECT_RS_CONFIG` or
    /// `~/.config/rect-rs/config.toml`).
    #[arg(long, global = true, env = "RECT_RS_CONFIG")]
    pub config: Option<PathBuf>,

    /// Enable verbose diagnostic logging to stderr.
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Command to execute.
    #[command(subcommand)]
    pub command: Command,
}

/// Top-level `rect-rs` subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check macOS Accessibility permissions, displays, windows, and configuration.
    Doctor(DoctorArgs),

    /// Inspect displays and windows on the current Space in unified AX top-left coordinates.
    Inspect(InspectArgs),

    /// Arrange windows horizontally left-to-right (e.g. `rect-rs tile chrome ghostty:50% safari`).
    Tile(TileArgs),

    /// Focus one window in the center with optional flanking windows on left and right sides.
    Center(CenterArgs),

    /// Apply a declarative 2D layout from a JSON spec (`--spec -` or file) or compact DSL
    /// (`--dsl`).
    Apply(ApplyArgs),

    /// Invoke, list, inspect, capture, or delete saved presets (short alias: `p`).
    #[command(visible_alias = "p")]
    Preset(PresetCommand),

    /// List or inspect reusable configuration profiles (`[profiles.<name>]`).
    Profile(ProfileCommand),

    /// Inspect or initialize the `rect-rs` configuration file.
    Config(ConfigCommand),

    /// Restore window frames from the undo snapshot stack (up to 20 recent layouts).
    Undo(UndoArgs),
}

/// Shared layout execution options accepted by `tile`, `center`, `apply`, and `preset`.
#[derive(Debug, Clone, Args)]
pub struct LayoutCommonArgs {
    /// Target screen (`main`, `cursor`, `focused`, 1-based index, or display name substring).
    #[arg(long)]
    pub screen: Option<ScreenSelector>,

    /// Gap between adjacent tiles in logical points.
    #[arg(long)]
    pub gap: Option<f64>,

    /// Outer padding from the display's usable frame in logical points.
    #[arg(long)]
    pub padding: Option<f64>,

    /// Named profile from `[profiles.<name>]` in `config.toml`.
    #[arg(long)]
    pub profile: Option<String>,

    /// Policy when a referenced window is missing (`keep-slot`, `reflow`, `launch`, `error`).
    #[arg(long = "on-missing")]
    pub on_missing: Option<OnMissing>,

    /// Timeout in milliseconds when `--on-missing launch` waits for a window.
    #[arg(long = "launch-timeout-ms")]
    pub launch_timeout_ms: Option<u64>,

    /// Do not raise moved windows to the front.
    #[arg(long = "no-raise")]
    pub no_raise: bool,

    /// Compute and report target coordinates without moving any windows or modifying undo history.
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Output machine-readable JSON to stdout.
    #[arg(long)]
    pub json: bool,
}

impl LayoutCommonArgs {
    /// Convert CLI flags into [`OptionOverrides`] for config resolution.
    #[must_use]
    pub fn to_overrides(&self) -> OptionOverrides {
        OptionOverrides {
            profile: self.profile.clone(),
            screen: self.screen.clone(),
            gap: self.gap,
            padding: self.padding,
            on_missing: self.on_missing,
            raise_windows: self.no_raise.then_some(false),
            launch_timeout_ms: self.launch_timeout_ms,
        }
    }
}

/// Arguments for `rect-rs doctor`.
#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Trigger the macOS Accessibility permission prompt if not yet trusted.
    #[arg(long)]
    pub prompt: bool,

    /// Output machine-readable JSON to stdout.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `rect-rs inspect`.
#[derive(Debug, Args)]
pub struct InspectArgs {
    /// Filter output to a single screen (`main`, `cursor`, `focused`, index, or name substring).
    #[arg(long)]
    pub screen: Option<ScreenSelector>,

    /// Include non-standard window subroles (dialogs, sheets, floating panels).
    #[arg(long = "all-windows")]
    pub all_windows: bool,

    /// Output machine-readable JSON to stdout.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `rect-rs tile`.
#[derive(Debug, Args)]
pub struct TileArgs {
    /// Ordered list of windows/placeholders (e.g. `chrome`, `ghostty:50%`, `chrome#2`, `_`).
    #[arg(required = true)]
    pub items: Vec<String>,

    /// Shared layout options.
    #[command(flatten)]
    pub common: LayoutCommonArgs,
}

/// Arguments for `rect-rs center`.
#[derive(Debug, Args)]
pub struct CenterArgs {
    /// Window selector for the centered application.
    pub app: String,

    /// Width specification for the centered window (e.g. `50%`, `1000px`, `2`).
    pub size: String,

    /// Flanking applications placed symmetrically on the left and right sides.
    #[arg(long, num_args = 1..)]
    pub sides: Vec<String>,

    /// Shared layout options.
    #[command(flatten)]
    pub common: LayoutCommonArgs,
}

/// Arguments for `rect-rs apply`.
#[derive(Debug, Args)]
#[command(group(
    clap::ArgGroup::new("source")
        .required(true)
        .args(["spec", "dsl"]),
))]
pub struct ApplyArgs {
    /// Path to a JSON layout spec file, or `-` to read JSON from stdin.
    #[arg(long)]
    pub spec: Option<String>,

    /// Compact 2D layout DSL (e.g. `'ghostty:60% | (chrome / safari)'`).
    #[arg(long)]
    pub dsl: Option<String>,

    /// Shared layout options.
    #[command(flatten)]
    pub common: LayoutCommonArgs,
}

/// Wrapper for `rect-rs preset` / `rect-rs p`.
#[derive(Debug, Args)]
pub struct PresetCommand {
    /// Preset management subcommand or `<NAME>` shorthand.
    #[command(subcommand)]
    pub action: PresetAction,
}

/// Subcommands under `rect-rs preset`.
#[derive(Debug, Subcommand)]
pub enum PresetAction {
    /// List all configured presets.
    List {
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Show the definition of a specific preset.
    Show {
        /// Preset name.
        name: String,
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Capture current horizontal window layout on a screen into `config.toml`.
    Capture {
        /// Name for the captured preset.
        name: String,
        /// Target display to capture from.
        #[arg(long)]
        screen: Option<ScreenSelector>,
        /// Optional human-readable description.
        #[arg(long)]
        description: Option<String>,
        /// Optional profile name to attach to the captured preset.
        #[arg(long)]
        profile: Option<String>,
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Delete a saved preset from `config.toml`.
    Delete {
        /// Preset name to delete.
        name: String,
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Explicitly apply a named preset.
    Apply(PresetRunArgs),
    /// Direct shorthand `rect-rs preset <NAME> [OPTIONS]` / `rect-rs p <NAME> [OPTIONS]`.
    #[command(external_subcommand)]
    Run(Vec<String>),
}

/// Arguments for running a named preset (`preset apply <NAME>` or `p <NAME>`).
#[derive(Debug, Parser)]
#[command(name = "preset")]
pub struct PresetRunArgs {
    /// Preset name defined under `[presets.<name>]`.
    pub name: String,

    /// Shared layout options.
    #[command(flatten)]
    pub common: LayoutCommonArgs,
}

/// Wrapper for `rect-rs profile`.
#[derive(Debug, Args)]
pub struct ProfileCommand {
    /// Profile inspection subcommand.
    #[command(subcommand)]
    pub action: ProfileAction,
}

/// Subcommands under `rect-rs profile`.
#[derive(Debug, Subcommand)]
pub enum ProfileAction {
    /// List all configured profiles and the active default profile.
    List {
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Show the effective settings of a named profile.
    Show {
        /// Profile name.
        name: String,
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
}

/// Wrapper for `rect-rs config`.
#[derive(Debug, Args)]
pub struct ConfigCommand {
    /// Config subcommand.
    #[command(subcommand)]
    pub action: ConfigAction,
}

/// Subcommands under `rect-rs config`.
#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Print the active configuration file path.
    Path {
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Generate a starter `config.toml` with documented defaults, profiles, aliases, and presets.
    Init {
        /// Overwrite an existing configuration file.
        #[arg(long)]
        force: bool,
        /// Output machine-readable JSON to stdout.
        #[arg(long)]
        json: bool,
    },
}

/// Arguments for `rect-rs undo`.
#[derive(Debug, Args)]
pub struct UndoArgs {
    /// Number of layout steps to roll back (default: 1).
    #[arg(long, default_value_t = 1)]
    pub steps: usize,

    /// Preview the windows that would be restored without moving them or popping history.
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Output machine-readable JSON to stdout.
    #[arg(long)]
    pub json: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_parse_preset_shorthand_and_flags() {
        let cli = Cli::try_parse_from([
            "rect-rs",
            "p",
            "focus-term",
            "--profile",
            "strict",
            "--dry-run",
            "--json",
        ])
        .unwrap();

        let Command::Preset(PresetCommand {
            action: PresetAction::Run(raw),
        }) = cli.command
        else {
            panic!("expected external shorthand Run");
        };

        let parsed =
            PresetRunArgs::try_parse_from(std::iter::once("preset".to_owned()).chain(raw)).unwrap();
        assert_eq!(parsed.name, "focus-term");
        assert_eq!(parsed.common.profile.as_deref(), Some("strict"));
        assert!(parsed.common.dry_run);
        assert!(parsed.common.json);
    }

    #[test]
    fn test_should_parse_tile_and_center_and_apply_dsl() {
        let tile = Cli::try_parse_from([
            "rect-rs",
            "tile",
            "chrome",
            "ghostty:50%",
            "safari",
            "--on-missing",
            "reflow",
        ])
        .unwrap();
        assert!(matches!(tile.command, Command::Tile(_)));

        let center = Cli::try_parse_from([
            "rect-rs", "center", "ghostty", "50%", "--sides", "chrome", "safari",
        ])
        .unwrap();
        assert!(matches!(center.command, Command::Center(_)));

        let dsl = Cli::try_parse_from([
            "rect-rs",
            "apply",
            "--dsl",
            "ghostty:60% | (chrome / safari)",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(dsl.command, Command::Apply(_)));
    }
}
