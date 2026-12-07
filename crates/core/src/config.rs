//! Configuration loading, saving, named profiles, aliases, and presets for `rect-rs`.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tokio::fs;

use crate::{
    error::{RectError, Result},
    layout::ir::{LayoutNodeSpec, ScreenLayoutSpec},
    model::{OnMissing, ScreenSelector},
};

/// Environment variable overriding the configuration file path.
pub const CONFIG_PATH_ENV: &str = "RECT_CONFIG";

/// Legacy environment variable alias for configuration file path.
pub const LEGACY_CONFIG_PATH_ENV: &str = "RECT_RS_CONFIG";

/// Environment variable overriding the state directory (for undo history).
pub const STATE_DIR_ENV: &str = "RECT_STATE_DIR";

/// Legacy environment variable alias for state directory.
pub const LEGACY_STATE_DIR_ENV: &str = "RECT_RS_STATE_DIR";

/// Default gap between adjacent windows in points.
pub const DEFAULT_GAP: f64 = 8.0;

/// Default outer padding from screen visible edges in points.
pub const DEFAULT_PADDING: f64 = 8.0;

/// Default timeout when launching missing apps under `on_missing = "launch"`.
pub const DEFAULT_LAUNCH_TIMEOUT_MS: u64 = 3000;

/// Top-level `config.toml` document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Config {
    /// Global default settings.
    #[serde(default)]
    pub defaults: DefaultsConfig,
    /// Named profiles allowing reusable bundles of `on_missing`, `gap`, `padding`, `screen`, etc.
    #[serde(default)]
    pub profiles: BTreeMap<String, ProfileConfig>,
    /// Application aliases mapping short names to bundle IDs and/or localized app names.
    #[serde(default)]
    pub aliases: BTreeMap<String, Vec<String>>,
    /// Saved layout presets invoked via `rect-rs preset <name>` or `rect-rs p <name>`.
    #[serde(default)]
    pub presets: BTreeMap<String, PresetConfig>,
}

/// `[defaults]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefaultsConfig {
    /// Default target display (`main`, `cursor`, `focused`, `1`, or screen name substring).
    #[serde(default)]
    pub screen: ScreenSelector,
    /// Default gap between tiles in points.
    #[serde(default = "default_gap")]
    pub gap: f64,
    /// Default outer padding from display `visible_frame` in points.
    #[serde(default = "default_padding")]
    pub padding: f64,
    /// Default strategy when a referenced window is missing.
    #[serde(default, alias = "onMissing")]
    pub on_missing: OnMissing,
    /// Whether to raise moved windows to the front by default.
    #[serde(default = "default_true", alias = "raiseWindows")]
    pub raise_windows: bool,
    /// Timeout in milliseconds when waiting for a launched app to open a window.
    #[serde(default = "default_launch_timeout_ms", alias = "launchTimeoutMs")]
    pub launch_timeout_ms: u64,
    /// Optional default profile name applied whenever no explicit `--profile` is passed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

impl Default for DefaultsConfig {
    fn default() -> Self {
        Self {
            screen: ScreenSelector::Main,
            gap: DEFAULT_GAP,
            padding: DEFAULT_PADDING,
            on_missing: OnMissing::KeepSlot,
            raise_windows: true,
            launch_timeout_ms: DEFAULT_LAUNCH_TIMEOUT_MS,
            profile: None,
        }
    }
}

/// `[profiles.<name>]` section allowing users to configure reusable policy & geometry presets
/// (for example: `strict` with `on_missing = "error"`, `auto-launch` with `on_missing = "launch"`,
/// or `compact` with `gap = 0` and `on_missing = "reflow"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProfileConfig {
    /// Human-readable description of this profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Target screen override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenSelector>,
    /// Window gap override in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Screen outer padding override in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<f64>,
    /// Missing-window policy override (`keep-slot`, `reflow`, `launch`, `error`).
    #[serde(default, alias = "onMissing", skip_serializing_if = "Option::is_none")]
    pub on_missing: Option<OnMissing>,
    /// Whether to raise moved windows.
    #[serde(
        default,
        alias = "raiseWindows",
        skip_serializing_if = "Option::is_none"
    )]
    pub raise_windows: Option<bool>,
    /// Launch timeout override in milliseconds.
    #[serde(
        default,
        alias = "launchTimeoutMs",
        skip_serializing_if = "Option::is_none"
    )]
    pub launch_timeout_ms: Option<u64>,
}

/// `[presets.<name>]` section representing a saved single-screen or multi-screen layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PresetConfig {
    /// Human-readable description shown in `preset list` / `preset show`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional named profile to inherit settings from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Target display override for single-screen presets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenSelector>,
    /// Window gap override in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Screen outer padding override in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<f64>,
    /// Missing-window policy override.
    #[serde(default, alias = "onMissing", skip_serializing_if = "Option::is_none")]
    pub on_missing: Option<OnMissing>,
    /// Whether to raise moved windows.
    #[serde(
        default,
        alias = "raiseWindows",
        skip_serializing_if = "Option::is_none"
    )]
    pub raise_windows: Option<bool>,
    /// Launch timeout override in milliseconds.
    #[serde(
        default,
        alias = "launchTimeoutMs",
        skip_serializing_if = "Option::is_none"
    )]
    pub launch_timeout_ms: Option<u64>,
    /// Horizontal columns shorthand (`["chrome", "ghostty:50%", "safari"]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<String>>,
    /// Compact 2D DSL expression (`"ghostty:60% | (chrome / safari)"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsl: Option<String>,
    /// Structured 2D layout tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutNodeSpec>,
    /// Multi-screen coordinated layout blocks (`[[presets.<name>.screens]]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screens: Option<Vec<ScreenLayoutSpec>>,
}

/// Partial option overrides coming from a preset, spec document, or CLI flags.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptionOverrides {
    /// Named profile override.
    pub profile: Option<String>,
    /// Target display override.
    pub screen: Option<ScreenSelector>,
    /// Gap override in points.
    pub gap: Option<f64>,
    /// Padding override in points.
    pub padding: Option<f64>,
    /// `on_missing` policy override.
    pub on_missing: Option<OnMissing>,
    /// Raise windows override.
    pub raise_windows: Option<bool>,
    /// Launch timeout override in milliseconds.
    pub launch_timeout_ms: Option<u64>,
}

/// Fully resolved effective options after merging defaults -> profile -> spec/preset -> CLI flags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveOptions {
    /// Active profile name, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Resolved target display selector.
    pub screen: ScreenSelector,
    /// Resolved gap between adjacent windows.
    pub gap: f64,
    /// Resolved outer screen padding.
    pub padding: f64,
    /// Resolved missing-window policy.
    pub on_missing: OnMissing,
    /// Whether moved windows are raised.
    pub raise_windows: bool,
    /// Timeout when launching missing apps.
    pub launch_timeout_ms: u64,
}

impl Config {
    /// Built-in default aliases merged underneath user `[aliases]`.
    #[must_use]
    pub fn builtin_aliases() -> BTreeMap<String, Vec<String>> {
        let pairs: &[(&str, &[&str])] = &[
            ("chrome", &["com.google.Chrome", "Google Chrome"]),
            ("safari", &["com.apple.Safari", "Safari"]),
            ("arc", &["company.thebrowser.Browser", "Arc"]),
            ("firefox", &["org.mozilla.firefox", "Firefox"]),
            ("ghostty", &["com.mitchellh.ghostty", "Ghostty"]),
            ("terminal", &["com.apple.Terminal", "Terminal"]),
            ("iterm", &["com.googlecode.iterm2", "iTerm2", "iTerm"]),
            ("wezterm", &["com.github.wez.wezterm", "WezTerm"]),
            ("alacritty", &["org.alacritty", "Alacritty"]),
            ("axon", &["app.iostream.axon.mac", "Axon"]),
            (
                "code",
                &["com.microsoft.VSCode", "Visual Studio Code", "Code"],
            ),
            ("cursor", &["com.todesktop.230313mzl4w4u92", "Cursor"]),
            ("zed", &["dev.zed.Zed", "Zed"]),
            ("finder", &["com.apple.finder", "Finder"]),
            ("slack", &["com.tinyspeck.slackmacgap", "Slack"]),
            ("notes", &["com.apple.Notes", "Notes"]),
            ("mail", &["com.apple.mail", "Mail"]),
            ("calendar", &["com.apple.iCal", "Calendar"]),
            ("messages", &["com.apple.MobileSMS", "Messages"]),
            ("preview", &["com.apple.Preview", "Preview"]),
        ];

        pairs
            .iter()
            .map(|(k, vals)| {
                (
                    (*k).to_owned(),
                    vals.iter().map(|v| (*v).to_owned()).collect(),
                )
            })
            .collect()
    }

    /// Return effective alias map where user-defined `[aliases]` override built-in defaults.
    #[must_use]
    pub fn effective_aliases(&self) -> BTreeMap<String, Vec<String>> {
        let mut merged = Self::builtin_aliases();
        for (k, v) in &self.aliases {
            merged.insert(k.to_ascii_lowercase(), v.clone());
        }
        merged
    }

    /// Resolve effective options by layering:
    /// `defaults` -> `profile` -> `spec_or_preset` -> `cli`.
    pub fn resolve_options(
        &self,
        spec_or_preset: &OptionOverrides,
        cli: &OptionOverrides,
    ) -> Result<EffectiveOptions> {
        let profile_name = cli
            .profile
            .as_deref()
            .or(spec_or_preset.profile.as_deref())
            .or(self.defaults.profile.as_deref());

        let profile_cfg = if let Some(name) = profile_name {
            Some(
                self.profiles
                    .get(name)
                    .ok_or_else(|| RectError::ProfileNotFound(name.to_owned()))?,
            )
        } else {
            None
        };

        let mut opts = EffectiveOptions {
            profile: profile_name.map(str::to_owned),
            screen: self.defaults.screen.clone(),
            gap: self.defaults.gap,
            padding: self.defaults.padding,
            on_missing: self.defaults.on_missing,
            raise_windows: self.defaults.raise_windows,
            launch_timeout_ms: self.defaults.launch_timeout_ms,
        };

        if let Some(p) = profile_cfg {
            if let Some(ref s) = p.screen {
                opts.screen = s.clone();
            }
            if let Some(g) = p.gap {
                opts.gap = g;
            }
            if let Some(pad) = p.padding {
                opts.padding = pad;
            }
            if let Some(om) = p.on_missing {
                opts.on_missing = om;
            }
            if let Some(r) = p.raise_windows {
                opts.raise_windows = r;
            }
            if let Some(t) = p.launch_timeout_ms {
                opts.launch_timeout_ms = t;
            }
        }

        apply_overrides(&mut opts, spec_or_preset);
        apply_overrides(&mut opts, cli);

        if !opts.gap.is_finite() || opts.gap < 0.0 {
            return Err(RectError::Config(format!(
                "gap must be finite and >= 0, got {}",
                opts.gap
            )));
        }
        if !opts.padding.is_finite() || opts.padding < 0.0 {
            return Err(RectError::Config(format!(
                "padding must be finite and >= 0, got {}",
                opts.padding
            )));
        }
        if opts.launch_timeout_ms == 0 || opts.launch_timeout_ms > 120_000 {
            return Err(RectError::Config(format!(
                "launch_timeout_ms must be in 1..=120000, got {}",
                opts.launch_timeout_ms
            )));
        }

        Ok(opts)
    }

    /// Resolve a default config file path (`$RECT_CONFIG` or `~/.config/rect/config.toml`).
    #[must_use]
    pub fn default_config_path() -> PathBuf {
        for var in [CONFIG_PATH_ENV, LEGACY_CONFIG_PATH_ENV] {
            if let Ok(custom) = std::env::var(var)
                && !custom.trim().is_empty()
            {
                return PathBuf::from(custom);
            }
        }
        if let Some(home) = dirs::home_dir() {
            return home.join(".config").join("rect").join("config.toml");
        }
        PathBuf::from("rect.toml")
    }

    /// Resolve the default state directory (`$RECT_STATE_DIR` or `~/.local/state/rect`).
    #[must_use]
    pub fn default_state_dir() -> PathBuf {
        for var in [STATE_DIR_ENV, LEGACY_STATE_DIR_ENV] {
            if let Ok(custom) = std::env::var(var)
                && !custom.trim().is_empty()
            {
                return PathBuf::from(custom);
            }
        }
        if let Some(home) = dirs::home_dir() {
            return home.join(".local").join("state").join("rect");
        }
        PathBuf::from(".rect-state")
    }

    /// Load configuration from `path`. Returns [`Config::default()`] when the file does not exist.
    pub async fn load(path: &Path) -> Result<Self> {
        let exists = fs::try_exists(path).await?;
        if !exists {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path).await?;
        let cfg: Self = toml::from_str(&raw).map_err(|err| {
            RectError::Config(format!("failed to parse `{}`: {err}", path.display()))
        })?;
        Ok(cfg)
    }

    /// Persist configuration atomically to `path`, creating parent directories as needed.
    pub async fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).await?;
        }
        let serialized = toml::to_string_pretty(self)
            .map_err(|err| RectError::Config(format!("failed to serialize config: {err}")))?;

        let tmp_path = path.with_extension("toml.tmp");
        fs::write(&tmp_path, serialized).await?;
        fs::rename(&tmp_path, path).await?;
        Ok(())
    }
}

fn apply_overrides(opts: &mut EffectiveOptions, ov: &OptionOverrides) {
    if let Some(ref s) = ov.screen {
        opts.screen = s.clone();
    }
    if let Some(g) = ov.gap {
        opts.gap = g;
    }
    if let Some(pad) = ov.padding {
        opts.padding = pad;
    }
    if let Some(om) = ov.on_missing {
        opts.on_missing = om;
    }
    if let Some(r) = ov.raise_windows {
        opts.raise_windows = r;
    }
    if let Some(t) = ov.launch_timeout_ms {
        opts.launch_timeout_ms = t;
    }
}

const fn default_gap() -> f64 {
    DEFAULT_GAP
}

const fn default_padding() -> f64 {
    DEFAULT_PADDING
}

const fn default_true() -> bool {
    true
}

const fn default_launch_timeout_ms() -> u64 {
    DEFAULT_LAUNCH_TIMEOUT_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_layer_defaults_profile_preset_and_cli_overrides() {
        let toml_str = r#"
[defaults]
screen = "main"
gap = 8
padding = 8
on_missing = "keep-slot"

[profiles.auto-launch]
description = "Launch missing apps automatically"
on_missing = "launch"
launch_timeout_ms = 5000
gap = 4

[profiles.strict]
on_missing = "error"

[presets.coding]
profile = "auto-launch"
padding = 12
columns = ["chrome", "ghostty:50%", "axon"]
"#;
        let cfg: Config = toml::from_str(toml_str).unwrap();
        let preset = &cfg.presets["coding"];

        let preset_ov = OptionOverrides {
            profile: preset.profile.clone(),
            padding: preset.padding,
            ..Default::default()
        };

        // Without CLI override: inherits profile's on_missing=launch & gap=4, preset's padding=12
        let resolved = cfg
            .resolve_options(&preset_ov, &OptionOverrides::default())
            .unwrap();
        assert_eq!(resolved.profile.as_deref(), Some("auto-launch"));
        assert_eq!(resolved.on_missing, OnMissing::Launch);
        assert_eq!(resolved.gap, 4.0);
        assert_eq!(resolved.padding, 12.0);
        assert_eq!(resolved.launch_timeout_ms, 5000);

        // With CLI --profile strict and --gap 16: CLI wins over profile and preset
        let cli_ov = OptionOverrides {
            profile: Some("strict".to_owned()),
            gap: Some(16.0),
            ..Default::default()
        };
        let resolved_cli = cfg.resolve_options(&preset_ov, &cli_ov).unwrap();
        assert_eq!(resolved_cli.profile.as_deref(), Some("strict"));
        assert_eq!(resolved_cli.on_missing, OnMissing::Error);
        assert_eq!(resolved_cli.gap, 16.0);
        assert_eq!(resolved_cli.padding, 12.0);
    }

    #[test]
    fn test_should_return_error_for_unknown_profile() {
        let cfg = Config::default();
        let cli_ov = OptionOverrides {
            profile: Some("nonexistent".to_owned()),
            ..Default::default()
        };
        let err = cfg
            .resolve_options(&OptionOverrides::default(), &cli_ov)
            .unwrap_err();
        assert!(matches!(err, RectError::ProfileNotFound(_)));
    }

    #[tokio::test]
    async fn test_should_roundtrip_save_and_load_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.toml");

        let mut cfg = Config::default();
        cfg.profiles.insert(
            "focus".to_owned(),
            ProfileConfig {
                description: Some("Tight reflow".to_owned()),
                on_missing: Some(OnMissing::Reflow),
                gap: Some(0.0),
                ..Default::default()
            },
        );
        cfg.presets.insert(
            "tri".to_owned(),
            PresetConfig {
                description: Some("Three columns".to_owned()),
                profile: Some("focus".to_owned()),
                columns: Some(vec![
                    "chrome".to_owned(),
                    "ghostty".to_owned(),
                    "axon".to_owned(),
                ]),
                ..Default::default()
            },
        );

        cfg.save(&path).await.unwrap();
        let loaded = Config::load(&path).await.unwrap();
        assert_eq!(loaded, cfg);
    }
}
