//! CLI entry point for `rect-rs`.

mod cli;
mod output;

use std::io::Read;

use anyhow::{Context, Result};
use clap::Parser;
use rect_rs_core::{
    config::{Config, OptionOverrides},
    engine::Engine,
    error::RectError,
    history::HistoryStore,
    layout::{
        ir::LayoutDocument,
        parser::{parse_center, parse_columns, parse_dsl},
    },
};
use rect_rs_macos::MacosPlatform;
use serde_json::json;
use tokio::fs;
use tracing_subscriber::EnvFilter;

use crate::cli::{Cli, Command, ConfigAction, PresetAction, PresetRunArgs, ProfileAction};

const STARTER_CONFIG_TOML: &str = r#"# rect-rs configuration
# Location: ~/.config/rect-rs/config.toml (override with --config or RECT_RS_CONFIG)

[defaults]
screen = "main"
gap = 8
padding = 8
on_missing = "keep-slot"   # keep-slot | reflow | launch | error
raise_windows = true
launch_timeout_ms = 3000
# profile = "default-work" # optionally activate a named profile by default

# Reusable profiles for different missing-window & spacing behaviors.
# Invoke with `--profile <name>` or reference `profile = "<name>"` inside a preset.
[profiles.strict]
description = "Fail fast if any referenced window is missing"
on_missing = "error"

[profiles.reflow]
description = "Reflow remaining windows to fill space when an app is missing"
on_missing = "reflow"

[profiles.auto-launch]
description = "Automatically launch missing applications and wait for windows"
on_missing = "launch"
launch_timeout_ms = 5000

[profiles.compact]
description = "Zero-gap compact layout with automatic reflow"
gap = 0
padding = 0
on_missing = "reflow"

[aliases]
chrome  = ["com.google.Chrome", "Google Chrome"]
safari  = ["com.apple.Safari", "Safari"]
ghostty = ["com.mitchellh.ghostty", "Ghostty"]
axon    = ["app.iostream.axon.mac", "Axon"]
code    = ["com.microsoft.VSCode", "Visual Studio Code"]
cursor  = ["com.todesktop.230313mzl4w4u92", "Cursor"]
zed     = ["dev.zed.Zed", "Zed"]
finder  = ["com.apple.finder", "Finder"]

[presets.tri]
description = "Chrome / Ghostty / Axon three-way equal split"
columns = ["chrome", "ghostty", "axon"]

[presets.focus-term]
description = "Ghostty centered at 50% with browsers flanking both sides"
gap = 10
on_missing = "keep-slot"
columns = ["chrome", "ghostty:50%", "safari"]

[presets.code-review]
description = "2D nested layout: Ghostty left 60%, Chrome / Safari stacked on right"
profile = "reflow"
[presets.code-review.layout]
direction = "row"
children = [
  { app = "ghostty", size = "60%" },
  { direction = "col", children = [
    { app = "chrome" },
    { app = "safari" },
  ] },
]
"#;

// Use current_thread runtime so AppKit (`NSScreen` / `MainThreadMarker`) always runs on the macOS
// main thread, while preserving fast single-thread CLI startup and full Tokio async support.
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let cli = Cli::parse();
    init_tracing(cli.verbose);

    if let Err(err) = run(cli).await {
        let msg = format!("error: {err}\n");
        let _ = std::io::Write::write_all(&mut std::io::stderr(), msg.as_bytes());
        std::process::exit(1);
    }
}

fn init_tracing(verbose: bool) {
    let filter = if verbose {
        EnvFilter::new("rect_rs=debug,rect_rs_core=debug,rect_rs_macos=debug")
    } else {
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"))
    };

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .without_time()
        .try_init();
}

async fn run(cli: Cli) -> Result<()> {
    let config_path = cli.config.unwrap_or_else(Config::default_config_path);
    let state_dir = Config::default_state_dir();

    // Handle `config` subcommands before parsing existing config so `config init` can recover
    // broken files.
    if let Command::Config(ref cfg_cmd) = cli.command {
        match &cfg_cmd.action {
            ConfigAction::Path { json } => {
                let exists = fs::try_exists(&config_path).await.unwrap_or(false);
                if *json {
                    output::write_json(&json!({
                        "path": config_path.display().to_string(),
                        "exists": exists,
                    }))?;
                } else {
                    output::write_stdout(&config_path.display().to_string())?;
                }
                return Ok(());
            }
            ConfigAction::Init { force, json } => {
                let exists = fs::try_exists(&config_path).await?;
                if exists && !force {
                    anyhow::bail!(
                        "config file `{}` already exists (pass `--force` to overwrite)",
                        config_path.display()
                    );
                }
                if let Some(parent) = config_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).await?;
                }
                fs::write(&config_path, STARTER_CONFIG_TOML).await?;
                if *json {
                    output::write_json(&json!({
                        "initialized": true,
                        "path": config_path.display().to_string(),
                    }))?;
                } else {
                    output::write_stdout(&format!(
                        "Initialized starter config at {}",
                        config_path.display()
                    ))?;
                }
                return Ok(());
            }
        }
    }

    let config = Config::load(&config_path)
        .await
        .with_context(|| format!("failed to load config `{}`", config_path.display()))?;
    let history = HistoryStore::in_state_dir(&state_dir);
    let mut engine = Engine::new(MacosPlatform::new(), config, config_path, history);

    match cli.command {
        Command::Doctor(args) => {
            let report = engine.doctor(args.prompt).await?;
            if args.json {
                output::write_json(&report)?;
            } else {
                output::write_stdout(&output::format_doctor(&report))?;
            }
            if !report.accessibility_trusted {
                anyhow::bail!("accessibility permission is not granted");
            }
        }
        Command::Inspect(args) => {
            let report = engine.inspect(args.screen.as_ref(), args.all_windows)?;
            if args.json {
                output::write_json(&report)?;
            } else {
                output::write_stdout(&output::format_inspect(&report))?;
            }
        }
        Command::Tile(args) => {
            let layout = parse_columns(&args.items)?;
            let label = format!("tile {}", args.items.join(" "));
            let report = engine
                .apply_single(
                    &label,
                    layout,
                    &OptionOverrides::default(),
                    &args.common.to_overrides(),
                    args.common.dry_run,
                )
                .await?;
            if args.common.json {
                output::write_json(&report)?;
            } else {
                output::write_stdout(&output::format_apply(&report))?;
            }
            if !report.ok {
                anyhow::bail!("one or more window placements failed");
            }
        }
        Command::Center(args) => {
            let layout = parse_center(&args.app, &args.size, &args.sides)?;
            let label = format!("center {} {}", args.app, args.size);
            let report = engine
                .apply_single(
                    &label,
                    layout,
                    &OptionOverrides::default(),
                    &args.common.to_overrides(),
                    args.common.dry_run,
                )
                .await?;
            if args.common.json {
                output::write_json(&report)?;
            } else {
                output::write_stdout(&output::format_apply(&report))?;
            }
            if !report.ok {
                anyhow::bail!("one or more window placements failed");
            }
        }
        Command::Apply(args) => {
            let report = if let Some(ref spec_src) = args.spec {
                let raw = read_spec_source(spec_src).await?;
                let doc: LayoutDocument = serde_json::from_str(&raw).with_context(|| {
                    format!("failed to parse JSON layout spec from `{spec_src}`")
                })?;
                engine
                    .apply_document(
                        &format!("apply --spec {spec_src}"),
                        &doc,
                        &args.common.to_overrides(),
                        args.common.dry_run,
                    )
                    .await?
            } else if let Some(ref dsl_expr) = args.dsl {
                let layout = parse_dsl(dsl_expr)?;
                engine
                    .apply_single(
                        &format!("apply --dsl {dsl_expr}"),
                        layout,
                        &OptionOverrides::default(),
                        &args.common.to_overrides(),
                        args.common.dry_run,
                    )
                    .await?
            } else {
                anyhow::bail!("either --spec or --dsl must be provided");
            };

            if args.common.json {
                output::write_json(&report)?;
            } else {
                output::write_stdout(&output::format_apply(&report))?;
            }
            if !report.ok {
                anyhow::bail!("one or more window placements failed");
            }
        }
        Command::Preset(preset_cmd) => match preset_cmd.action {
            PresetAction::List { json } => {
                if json {
                    output::write_json(&engine.config().presets)?;
                } else {
                    output::write_stdout(&output::format_preset_list(engine.config()))?;
                }
            }
            PresetAction::Show { name, json } => {
                let preset = engine
                    .config()
                    .presets
                    .get(&name)
                    .ok_or_else(|| RectError::PresetNotFound(name.clone()))?;
                if json {
                    output::write_json(&json!({ "name": name, "preset": preset }))?;
                } else {
                    output::write_stdout(&output::format_preset_show(&name, preset))?;
                }
            }
            PresetAction::Capture {
                name,
                screen,
                description,
                profile,
                json,
            } => {
                let captured = engine
                    .capture_preset(&name, screen.as_ref(), description, profile)
                    .await?;
                if json {
                    output::write_json(&json!({ "name": name, "captured": captured }))?;
                } else {
                    output::write_stdout(&format!(
                        "Captured preset `{name}`:\n{}",
                        output::format_preset_show(&name, &captured)
                    ))?;
                }
            }
            PresetAction::Delete { name, json } => {
                let removed = engine.delete_preset(&name).await?;
                if json {
                    output::write_json(&json!({ "deleted": name, "preset": removed }))?;
                } else {
                    output::write_stdout(&format!("Deleted preset `{name}`"))?;
                }
            }
            PresetAction::Apply(run_args) => {
                run_preset(&engine, run_args).await?;
            }
            PresetAction::Run(raw_args) => {
                let run_args = PresetRunArgs::try_parse_from(
                    std::iter::once("preset".to_owned()).chain(raw_args),
                )?;
                run_preset(&engine, run_args).await?;
            }
        },
        Command::Profile(profile_cmd) => match profile_cmd.action {
            ProfileAction::List { json } => {
                if json {
                    output::write_json(&json!({
                        "defaultProfile": engine.config().defaults.profile,
                        "defaults": engine.config().defaults,
                        "profiles": engine.config().profiles,
                    }))?;
                } else {
                    output::write_stdout(&output::format_profile_list(engine.config()))?;
                }
            }
            ProfileAction::Show { name, json } => {
                let profile = engine
                    .config()
                    .profiles
                    .get(&name)
                    .ok_or_else(|| RectError::ProfileNotFound(name.clone()))?;
                if json {
                    output::write_json(&json!({ "name": name, "profile": profile }))?;
                } else {
                    output::write_stdout(&output::format_profile_show(&name, profile))?;
                }
            }
        },
        Command::Undo(args) => {
            let report = engine.undo(args.steps, args.dry_run).await?;
            if args.json {
                output::write_json(&report)?;
            } else {
                output::write_stdout(&output::format_undo(&report))?;
            }
        }
        Command::Config(_) => unreachable!("handled above"),
    }

    Ok(())
}

async fn run_preset(engine: &Engine<MacosPlatform>, args: PresetRunArgs) -> Result<()> {
    let report = engine
        .apply_preset(&args.name, &args.common.to_overrides(), args.common.dry_run)
        .await?;
    if args.common.json {
        output::write_json(&report)?;
    } else {
        output::write_stdout(&output::format_apply(&report))?;
    }
    if !report.ok {
        anyhow::bail!("one or more window placements failed");
    }
    Ok(())
}

async fn read_spec_source(source: &str) -> Result<String> {
    const MAX_SPEC_BYTES: usize = 512 * 1024;
    if source == "-" {
        let mut buf = Vec::new();
        std::io::stdin()
            .take((MAX_SPEC_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .context("failed to read JSON layout spec from stdin")?;
        if buf.len() > MAX_SPEC_BYTES {
            anyhow::bail!("JSON layout spec from stdin exceeds {MAX_SPEC_BYTES} bytes");
        }
        String::from_utf8(buf).context("stdin JSON layout spec is not valid UTF-8")
    } else {
        let bytes = fs::read(source)
            .await
            .with_context(|| format!("failed to read spec file `{source}`"))?;
        if bytes.len() > MAX_SPEC_BYTES {
            anyhow::bail!("JSON layout spec `{source}` exceeds {MAX_SPEC_BYTES} bytes");
        }
        String::from_utf8(bytes).with_context(|| format!("spec file `{source}` is not valid UTF-8"))
    }
}
