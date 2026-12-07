//! Human-readable and JSON stdout formatting for `rect-rs`.

use std::{
    fmt::Write as _,
    io::{self, Write},
};

use anyhow::Result;
use rect_rs_core::{
    config::{Config, PresetConfig, ProfileConfig},
    model::{
        ApplyReport, DoctorReport, InspectReport, PlacementStatus, Rect, UndoReport,
        WindowPlacementResult,
    },
};
use serde::Serialize;

/// Write a line or multi-line payload cleanly to stdout without invoking `println!`.
pub fn write_stdout(text: &str) -> Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    if !text.ends_with('\n') {
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(())
}

/// Serialize `value` as pretty JSON to stdout.
pub fn write_json<T: Serialize>(value: &T) -> Result<()> {
    let json = serde_json::to_string_pretty(value)?;
    write_stdout(&json)
}

/// Format [`DoctorReport`] for human reading.
#[must_use]
pub fn format_doctor(report: &DoctorReport) -> String {
    let mut s = String::new();
    let trust = if report.accessibility_trusted {
        "OK (trusted)"
    } else {
        "MISSING (not trusted)"
    };
    let _ = writeln!(s, "Accessibility:   {trust}");
    if let Some(ref host) = report.host_app {
        let _ = writeln!(s, "Host app:        {host}");
    }
    let _ = writeln!(s, "Screens:         {}", report.screen_count);
    let _ = writeln!(s, "Windows:         {}", report.window_count);
    let _ = writeln!(
        s,
        "Assistive tech:  VoiceOver={}, SwitchControl={}",
        report.voice_over_enabled, report.switch_control_enabled
    );
    let _ = writeln!(
        s,
        "Config:          {} ({})",
        report.config_path,
        if report.config_exists {
            "exists"
        } else {
            "using built-in defaults"
        }
    );
    if !report.hints.is_empty() {
        let _ = writeln!(s, "\nHints:");
        for hint in &report.hints {
            let _ = writeln!(s, "  - {hint}");
        }
    }
    s
}

/// Format [`InspectReport`] for human reading.
#[must_use]
pub fn format_inspect(report: &InspectReport) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Coordinate system: {}", report.coordinate_system);
    if let Some((cx, cy)) = report.cursor {
        let _ = writeln!(s, "Cursor: ({cx:.0}, {cy:.0})");
    }

    let _ = writeln!(s, "\nScreens ({}):", report.screens.len());
    for sc in &report.screens {
        let main_tag = if sc.is_main { " [main]" } else { "" };
        let _ = writeln!(
            s,
            "  #{} {} (display_id={}){} frame={} visible={}",
            sc.index,
            sc.name,
            sc.display_id,
            main_tag,
            fmt_rect(sc.frame),
            fmt_rect(sc.visible_frame)
        );
    }

    let _ = writeln!(s, "\nWindows ({}):", report.windows.len());
    for w in &report.windows {
        let mut flags = Vec::new();
        if w.focused {
            flags.push("focused");
        }
        if w.minimized {
            flags.push("minimized");
        }
        if w.hidden {
            flags.push("hidden");
        }
        let flag_str = if flags.is_empty() {
            String::new()
        } else {
            format!(" [{}]", flags.join(","))
        };
        let z = if w.z_index == usize::MAX {
            "-".to_owned()
        } else {
            w.z_index.to_string()
        };
        let bundle = w.bundle_id.as_deref().unwrap_or("-");
        let _ = writeln!(
            s,
            "  id:{:<6} z={:<3} screen=#{} {} ({}) frame={} \"{}\"{}",
            w.window_id,
            z,
            w.screen_index,
            w.app_name,
            bundle,
            fmt_rect(w.frame),
            truncate(&w.title, 48),
            flag_str
        );
    }
    s
}

/// Format [`ApplyReport`] for human reading.
#[must_use]
pub fn format_apply(report: &ApplyReport) -> String {
    let mut s = String::new();
    let mode = if report.dry_run { "DRY-RUN" } else { "APPLIED" };
    let profile_note = report
        .profile
        .as_deref()
        .map_or(String::new(), |p| format!(" profile={p}"));
    let _ = writeln!(
        s,
        "[{mode}] on_missing={}{profile_note} placements={} skipped={}",
        report.on_missing,
        report.placements.len(),
        report.skipped.len()
    );

    for p in &report.placements {
        fmt_placement_line(&mut s, p);
    }

    if !report.skipped.is_empty() {
        let _ = writeln!(s, "\nSkipped:");
        for sk in &report.skipped {
            let _ = writeln!(s, "  - `{}` ({}): {}", sk.selector, sk.policy, sk.reason);
        }
    }

    if !report.warnings.is_empty() {
        let _ = writeln!(s, "\nWarnings:");
        for w in &report.warnings {
            let _ = writeln!(s, "  - {w}");
        }
    }
    s
}

/// Format [`UndoReport`] for human reading.
#[must_use]
pub fn format_undo(report: &UndoReport) -> String {
    let mut s = String::new();
    let mode = if report.dry_run {
        "DRY-RUN UNDO"
    } else {
        "UNDONE"
    };
    let _ = writeln!(
        s,
        "[{mode}] steps={} snapshot=`{}` ({}) remaining_history={}",
        report.steps_undone,
        report.restored_label,
        report.restored_timestamp,
        report.remaining_history
    );

    for p in &report.placements {
        fmt_placement_line(&mut s, p);
    }

    if !report.skipped.is_empty() {
        let _ = writeln!(s, "\nSkipped:");
        for sk in &report.skipped {
            let _ = writeln!(s, "  - {}: {}", sk.selector, sk.reason);
        }
    }
    s
}

/// Format preset list for human reading.
#[must_use]
pub fn format_preset_list(cfg: &Config) -> String {
    if cfg.presets.is_empty() {
        return "No presets configured. Run `rect-rs config init` or `rect-rs preset capture \
                <name>`.\n"
            .to_owned();
    }
    let mut s = String::new();
    let _ = writeln!(s, "Presets ({}):", cfg.presets.len());
    for (name, preset) in &cfg.presets {
        let desc = preset.description.as_deref().unwrap_or("");
        let profile = preset
            .profile
            .as_deref()
            .map_or(String::new(), |p| format!(" [profile={p}]"));
        let on_missing = preset
            .on_missing
            .map_or(String::new(), |m| format!(" [on_missing={m}]"));
        let _ = writeln!(s, "  {name:<16}{profile}{on_missing}  {desc}");
    }
    s
}

/// Format single preset details for human reading.
#[must_use]
pub fn format_preset_show(name: &str, preset: &PresetConfig) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Preset: {name}");
    if let Ok(toml_str) = toml::to_string_pretty(preset) {
        s.push_str(&toml_str);
    }
    s
}

/// Format profile list for human reading.
#[must_use]
pub fn format_profile_list(cfg: &Config) -> String {
    let mut s = String::new();
    let default_prof = cfg.defaults.profile.as_deref().unwrap_or("(none)");
    let _ = writeln!(
        s,
        "Default on_missing={} gap={} padding={} active_default_profile={}",
        cfg.defaults.on_missing, cfg.defaults.gap, cfg.defaults.padding, default_prof
    );

    if cfg.profiles.is_empty() {
        let _ = writeln!(
            s,
            "\nNo profiles configured. Add `[profiles.<name>]` sections in config.toml or run \
             `rect-rs config init`."
        );
        return s;
    }

    let _ = writeln!(s, "\nProfiles ({}):", cfg.profiles.len());
    for (name, p) in &cfg.profiles {
        let display_name = if cfg.defaults.profile.as_deref() == Some(name.as_str()) {
            format!("{name} *")
        } else {
            name.clone()
        };
        let om = p
            .on_missing
            .map_or_else(|| "-".to_owned(), |m| m.to_string());
        let desc = p.description.as_deref().unwrap_or("");
        let _ = writeln!(s, "  {display_name:<16} on_missing={om:<10}  {desc}");
    }
    s
}

/// Format single profile details for human reading.
#[must_use]
pub fn format_profile_show(name: &str, profile: &ProfileConfig) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Profile: {name}");
    if let Ok(toml_str) = toml::to_string_pretty(profile) {
        s.push_str(&toml_str);
    }
    s
}

fn fmt_placement_line(s: &mut String, p: &WindowPlacementResult) {
    let tag = match p.status {
        PlacementStatus::Planned => "PLAN",
        PlacementStatus::Applied => "OK",
        PlacementStatus::AppliedWithDelta => "DELTA",
        PlacementStatus::Failed => "FAIL",
    };
    let actual_str = p
        .actual
        .map_or(String::new(), |a| format!(" -> actual={}", fmt_rect(a)));
    let delta_str = p.delta.map_or(String::new(), |d| {
        if d.max_abs() > 0.5 {
            format!(
                " (delta dx={:+.0} dy={:+.0} dw={:+.0} dh={:+.0})",
                d.dx, d.dy, d.dw, d.dh
            )
        } else {
            String::new()
        }
    });
    let _ = writeln!(
        s,
        "  [{tag:<5}] id:{:<6} {} (`{}`) screen=#{} req={}{}{}",
        p.window_id,
        p.app_name,
        p.selector,
        p.screen_index,
        fmt_rect(p.requested),
        actual_str,
        delta_str
    );
    for w in &p.warnings {
        let _ = writeln!(s, "          warning: {w}");
    }
}

fn fmt_rect(r: Rect) -> String {
    format!("({:.0},{:.0} {:.0}x{:.0})", r.x, r.y, r.width, r.height)
}

fn truncate(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}
