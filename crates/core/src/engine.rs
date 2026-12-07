//! High-level layout orchestration engine tying together config, profiles, presets,
//! screen/window discovery, matching, two-pass solving, history snapshots, and platform moves.

use std::{collections::HashSet, path::PathBuf, time::Duration};

use jiff::Timestamp;
use tokio::time::{Instant, sleep};
use tracing::{debug, warn};

use crate::{
    config::{Config, EffectiveOptions, OptionOverrides, PresetConfig},
    error::{RectError, Result},
    history::HistoryStore,
    layout::{
        ir::{LayoutDocument, LayoutNode, ScreenLayoutSpec, WindowSelector},
        parser::{compile_node_spec, parse_columns, parse_dsl},
        solver::{apply_missing_mask, solve_layout},
    },
    matcher::{MatchOutcome, WindowMatcher, launch_candidates},
    model::{
        ApplyReport, DoctorReport, HistoryEntry, InspectReport, OnMissing, PlacementStatus, Rect,
        ScreenInfo, ScreenSelector, SkippedSlot, UndoReport, WindowInfo, WindowPlacementResult,
        WindowSnapshot,
    },
    platform::Platform,
};

/// Tolerance in points below which `actual` vs `requested` is considered an exact match.
const DELTA_TOLERANCE_PT: f64 = 1.5;

/// Polling interval while waiting for launched applications to create a standard window.
const LAUNCH_POLL_INTERVAL_MS: u64 = 100;

/// Single compiled screen plan ready for execution.
#[derive(Debug, Clone)]
pub struct ScreenPlanRequest {
    /// Layout IR tree for this screen.
    pub layout: LayoutNode,
    /// Per-screen/preset/spec option overrides.
    pub spec_overrides: OptionOverrides,
}

/// Core orchestrator parameterized by [`Platform`].
#[derive(Debug)]
pub struct Engine<P: Platform> {
    platform: P,
    config: Config,
    config_path: PathBuf,
    history: HistoryStore,
}

impl<P: Platform> Engine<P> {
    /// Create a new engine with an explicit platform adapter, config, config path, and history
    /// store.
    #[must_use]
    pub const fn new(
        platform: P,
        config: Config,
        config_path: PathBuf,
        history: HistoryStore,
    ) -> Self {
        Self {
            platform,
            config,
            config_path,
            history,
        }
    }

    /// Borrow the loaded configuration.
    #[must_use]
    pub const fn config(&self) -> &Config {
        &self.config
    }

    /// Borrow the underlying platform adapter.
    #[must_use]
    pub const fn platform(&self) -> &P {
        &self.platform
    }

    /// Run `doctor` diagnostics checking Accessibility trust, displays, windows, and config file.
    pub async fn doctor(&self, prompt: bool) -> Result<DoctorReport> {
        let status = self.platform.check_accessibility(prompt)?;
        let screens = self.platform.list_screens().unwrap_or_default();
        let windows = if status.accessibility_trusted {
            self.platform.list_windows(false).unwrap_or_default()
        } else {
            Vec::new()
        };
        let config_exists = tokio::fs::try_exists(&self.config_path)
            .await
            .unwrap_or(false);

        Ok(DoctorReport {
            accessibility_trusted: status.accessibility_trusted,
            host_app: status.host_app,
            screen_count: screens.len(),
            window_count: windows.len(),
            voice_over_enabled: status.voice_over_enabled,
            switch_control_enabled: status.switch_control_enabled,
            config_path: self.config_path.display().to_string(),
            config_exists,
            hints: status.hints,
        })
    }

    /// Run `inspect` returning unified AX-coordinate displays and windows.
    pub fn inspect(
        &self,
        screen_filter: Option<&ScreenSelector>,
        all_windows: bool,
    ) -> Result<InspectReport> {
        let all_screens = self.platform.list_screens()?;
        let cursor = self.platform.cursor_position().unwrap_or(None);
        let mut windows = self.platform.list_windows(all_windows)?;

        let screens = if let Some(sel) = screen_filter {
            let target = resolve_screen(&all_screens, sel, cursor, &windows)?;
            windows.retain(|w| w.screen_index == target.index);
            vec![target]
        } else {
            all_screens
        };

        Ok(InspectReport {
            coordinate_system: "ax-top-left".to_owned(),
            cursor,
            screens,
            windows,
        })
    }

    /// Execute a single-screen layout plan (`tile`, `center`, single-screen `apply` / `preset`).
    pub async fn apply_single(
        &self,
        label: &str,
        layout: LayoutNode,
        spec_overrides: &OptionOverrides,
        cli_overrides: &OptionOverrides,
        dry_run: bool,
    ) -> Result<ApplyReport> {
        let req = ScreenPlanRequest {
            layout,
            spec_overrides: spec_overrides.clone(),
        };
        self.apply_multi(label, &[req], cli_overrides, dry_run)
            .await
    }

    /// Execute a [`LayoutDocument`] (single-screen or multi-screen JSON spec).
    pub async fn apply_document(
        &self,
        label: &str,
        doc: &LayoutDocument,
        cli_overrides: &OptionOverrides,
        dry_run: bool,
    ) -> Result<ApplyReport> {
        let doc_ov = OptionOverrides {
            profile: doc.profile.clone(),
            screen: doc.screen.clone(),
            gap: doc.gap,
            padding: doc.padding,
            on_missing: doc.on_missing,
            raise_windows: doc.raise_windows,
            launch_timeout_ms: doc.launch_timeout_ms,
        };

        let requests = compile_screen_requests(
            &doc_ov,
            doc.columns.as_deref(),
            doc.dsl.as_deref(),
            doc.layout.as_ref(),
            doc.screens.as_deref(),
        )?;

        self.apply_multi(label, &requests, cli_overrides, dry_run)
            .await
    }

    /// Execute a named preset from configuration.
    pub async fn apply_preset(
        &self,
        name: &str,
        cli_overrides: &OptionOverrides,
        dry_run: bool,
    ) -> Result<ApplyReport> {
        let preset = self
            .config
            .presets
            .get(name)
            .ok_or_else(|| RectError::PresetNotFound(name.to_owned()))?;

        let preset_ov = OptionOverrides {
            profile: preset.profile.clone(),
            screen: preset.screen.clone(),
            gap: preset.gap,
            padding: preset.padding,
            on_missing: preset.on_missing,
            raise_windows: preset.raise_windows,
            launch_timeout_ms: preset.launch_timeout_ms,
        };

        let requests = compile_screen_requests(
            &preset_ov,
            preset.columns.as_deref(),
            preset.dsl.as_deref(),
            preset.layout.as_ref(),
            preset.screens.as_deref(),
        )?;

        self.apply_multi(&format!("preset:{name}"), &requests, cli_overrides, dry_run)
            .await
    }

    /// Capture the current horizontal window arrangement on a screen and save it as a preset.
    pub async fn capture_preset(
        &mut self,
        name: &str,
        screen_override: Option<&ScreenSelector>,
        description: Option<String>,
        profile: Option<String>,
    ) -> Result<PresetConfig> {
        validate_preset_name(name)?;

        let screens = self.platform.list_screens()?;
        let cursor = self.platform.cursor_position().unwrap_or(None);
        let windows = self.platform.list_windows(false)?;
        let selector = screen_override.unwrap_or(&self.config.defaults.screen);
        let target_screen = resolve_screen(&screens, selector, cursor, &windows)?;

        let mut on_screen: Vec<&WindowInfo> = windows
            .iter()
            .filter(|w| w.screen_index == target_screen.index && !w.minimized && !w.hidden)
            .collect();

        if on_screen.is_empty() {
            return Err(RectError::WindowNotFound {
                selector: target_screen.name.clone(),
                reason: "no visible standard windows found on target screen to capture".to_owned(),
            });
        }

        // Sort left-to-right by X origin, tie-breaking by Z-order (frontmost first).
        on_screen.sort_by(|a, b| {
            a.frame
                .x
                .total_cmp(&b.frame.x)
                .then_with(|| a.z_index.cmp(&b.z_index))
        });

        let aliases = self.config.effective_aliases();
        let total_w = on_screen
            .iter()
            .map(|w| w.frame.width.max(1.0))
            .sum::<f64>()
            .max(1.0);

        let mut columns = Vec::with_capacity(on_screen.len());
        let mut remaining_pct: i64 = 100;
        for (idx, win) in on_screen.iter().enumerate() {
            let short_name = reverse_alias(&aliases, win);
            let pct = if idx + 1 == on_screen.len() {
                remaining_pct.max(1)
            } else {
                let raw = ((win.frame.width / total_w) * 100.0).round() as i64;
                let clamped = raw.clamp(
                    1,
                    (remaining_pct - (on_screen.len() - 1 - idx) as i64).max(1),
                );
                remaining_pct -= clamped;
                clamped
            };
            columns.push(format!("{short_name}:{pct}%"));
        }

        let preset = PresetConfig {
            description: description.or_else(|| {
                Some(format!(
                    "Captured from {} ({} windows)",
                    target_screen.name,
                    columns.len()
                ))
            }),
            profile,
            screen: screen_override.cloned(),
            columns: Some(columns),
            ..Default::default()
        };

        self.config.presets.insert(name.to_owned(), preset.clone());
        self.config.save(&self.config_path).await?;
        Ok(preset)
    }

    /// Delete a named preset from configuration and save to disk.
    pub async fn delete_preset(&mut self, name: &str) -> Result<PresetConfig> {
        let removed = self
            .config
            .presets
            .remove(name)
            .ok_or_else(|| RectError::PresetNotFound(name.to_owned()))?;
        self.config.save(&self.config_path).await?;
        Ok(removed)
    }

    /// Restore window frames from the undo history stack.
    pub async fn undo(&self, steps: usize, dry_run: bool) -> Result<UndoReport> {
        let (entry, remaining_history) = self.history.undo(steps, !dry_run).await?;
        let screens = self.platform.list_screens()?;
        let windows = self.platform.list_windows(true)?;

        let mut placements = Vec::new();
        let mut skipped = Vec::new();

        for snap in &entry.windows {
            let current = windows
                .iter()
                .find(|w| w.window_id == snap.window_id)
                .or_else(|| {
                    windows
                        .iter()
                        .find(|w| w.pid == snap.pid && w.title == snap.title)
                });

            let Some(win) = current else {
                skipped.push(SkippedSlot {
                    selector: format!("{} (id:{})", snap.app_name, snap.window_id),
                    reason: "window is no longer open on the current Space".to_owned(),
                    policy: OnMissing::KeepSlot,
                });
                continue;
            };

            let visible_frame = screens
                .iter()
                .find(|s| s.index == snap.screen_index)
                .or_else(|| screens.first())
                .map_or(snap.frame, |s| s.visible_frame);

            if dry_run {
                placements.push(WindowPlacementResult {
                    selector: format!("id:{}", snap.window_id),
                    window_id: win.window_id,
                    app_name: win.app_name.clone(),
                    title: win.title.clone(),
                    screen_index: snap.screen_index,
                    previous: win.frame,
                    requested: snap.frame,
                    actual: None,
                    delta: None,
                    status: PlacementStatus::Planned,
                    warnings: Vec::new(),
                });
                continue;
            }

            match self
                .platform
                .apply_window_frame(win, snap.frame, visible_frame, false)
            {
                Ok(move_res) => {
                    let delta = move_res.actual.delta_from(snap.frame);
                    let status = if delta.max_abs() <= DELTA_TOLERANCE_PT {
                        PlacementStatus::Applied
                    } else {
                        PlacementStatus::AppliedWithDelta
                    };
                    placements.push(WindowPlacementResult {
                        selector: format!("id:{}", snap.window_id),
                        window_id: win.window_id,
                        app_name: win.app_name.clone(),
                        title: win.title.clone(),
                        screen_index: snap.screen_index,
                        previous: win.frame,
                        requested: snap.frame,
                        actual: Some(move_res.actual),
                        delta: Some(delta),
                        status,
                        warnings: move_res.warnings,
                    });
                }
                Err(err) => {
                    placements.push(WindowPlacementResult {
                        selector: format!("id:{}", snap.window_id),
                        window_id: win.window_id,
                        app_name: win.app_name.clone(),
                        title: win.title.clone(),
                        screen_index: snap.screen_index,
                        previous: win.frame,
                        requested: snap.frame,
                        actual: None,
                        delta: None,
                        status: PlacementStatus::Failed,
                        warnings: vec![err.to_string()],
                    });
                }
            }
        }

        Ok(UndoReport {
            dry_run,
            steps_undone: steps,
            restored_label: entry.label,
            restored_timestamp: entry.timestamp,
            placements,
            skipped,
            remaining_history,
        })
    }

    async fn apply_multi(
        &self,
        label: &str,
        requests: &[ScreenPlanRequest],
        cli_overrides: &OptionOverrides,
        dry_run: bool,
    ) -> Result<ApplyReport> {
        let screens = self.platform.list_screens()?;
        if screens.is_empty() {
            return Err(RectError::ScreenNotFound(
                "no connected displays were discovered".to_owned(),
            ));
        }

        let cursor = self.platform.cursor_position().unwrap_or(None);
        let aliases = self.config.effective_aliases();

        // Pre-resolve options for every screen block so profile/config errors fail fast before any
        // mutation.
        let mut resolved_blocks: Vec<(&ScreenPlanRequest, EffectiveOptions, ScreenInfo)> =
            Vec::with_capacity(requests.len());

        let mut windows = self.platform.list_windows(false)?;

        for req in requests {
            let opts = self
                .config
                .resolve_options(&req.spec_overrides, cli_overrides)?;
            let target_screen = resolve_screen(&screens, &opts.screen, cursor, &windows)?;
            resolved_blocks.push((req, opts, target_screen));
        }

        // Launch missing apps when any block uses `on_missing = launch` (skip launching during
        // dry-run!).
        let mut launch_warnings = Vec::new();
        if !dry_run {
            let max_timeout = resolved_blocks
                .iter()
                .filter(|(_, opts, _)| opts.on_missing == OnMissing::Launch)
                .map(|(_, opts, _)| opts.launch_timeout_ms)
                .max();

            if let Some(timeout_ms) = max_timeout {
                let mut to_launch: Vec<WindowSelector> = Vec::new();
                {
                    let mut probe_matcher = WindowMatcher::new(&aliases, &windows);
                    for (req, opts, _) in &resolved_blocks {
                        if opts.on_missing != OnMissing::Launch {
                            continue;
                        }
                        let mut selectors = Vec::new();
                        req.layout.collect_selectors(&mut selectors);
                        for sel in selectors {
                            if let MatchOutcome::Missing { .. } =
                                probe_matcher.match_selector(&sel)?
                            {
                                to_launch.push(sel);
                            }
                        }
                    }
                }

                if !to_launch.is_empty() {
                    let mut launched_keys = HashSet::new();
                    for sel in &to_launch {
                        if let Some(ref app) = sel.app {
                            let key = app.to_ascii_lowercase();
                            if launched_keys.insert(key) {
                                let cands = launch_candidates(&aliases, app);
                                debug!(app = %app, candidates = ?cands, "launching missing application");
                                if let Err(err) = self.platform.launch_app(&cands).await {
                                    warn!(app = %app, error = %err, "failed to launch application");
                                    launch_warnings
                                        .push(format!("failed to launch `{app}`: {err}"));
                                }
                            }
                        }
                    }

                    // Poll until all launched apps have matching windows or timeout elapses.
                    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
                    loop {
                        windows = self.platform.list_windows(false)?;
                        let mut check_matcher = WindowMatcher::new(&aliases, &windows);
                        let mut still_missing = false;
                        for sel in &to_launch {
                            if matches!(
                                check_matcher.match_selector(sel)?,
                                MatchOutcome::Missing { .. }
                            ) {
                                still_missing = true;
                                break;
                            }
                        }
                        if !still_missing || Instant::now() >= deadline {
                            if still_missing {
                                launch_warnings.push(format!(
                                    "timed out after {timeout_ms}ms waiting for one or more \
                                     launched apps to open a standard window"
                                ));
                            }
                            break;
                        }
                        sleep(Duration::from_millis(LAUNCH_POLL_INTERVAL_MS)).await;
                    }
                }
            }
        }

        // Match windows and solve frames across all blocks using a shared matcher so multi-screen
        // presets never accidentally move the same window to two screens.
        let mut matcher = WindowMatcher::new(&aliases, &windows);
        let mut planned_moves: Vec<(String, WindowInfo, Rect, ScreenInfo, bool)> = Vec::new();
        let mut skipped: Vec<SkippedSlot> = Vec::new();
        let mut warnings = launch_warnings;

        for (req, opts, target_screen) in &resolved_blocks {
            let mut selectors = Vec::new();
            req.layout.collect_selectors(&mut selectors);

            let mut matched_by_leaf: Vec<Option<WindowInfo>> = Vec::with_capacity(selectors.len());
            let mut present_flags: Vec<bool> = Vec::with_capacity(selectors.len());

            for sel in &selectors {
                match matcher.match_selector(sel)? {
                    MatchOutcome::Matched(win) => {
                        matched_by_leaf.push(Some(win));
                        present_flags.push(true);
                    }
                    MatchOutcome::Missing { selector, reason } => {
                        if opts.on_missing == OnMissing::Error {
                            return Err(RectError::WindowNotFound { selector, reason });
                        }
                        if opts.on_missing == OnMissing::Launch && dry_run {
                            warnings.push(format!(
                                "dry-run did not launch missing app `{selector}`; showing slot as \
                                 reserved"
                            ));
                        }
                        skipped.push(SkippedSlot {
                            selector,
                            reason,
                            policy: opts.on_missing,
                        });
                        matched_by_leaf.push(None);
                        present_flags.push(false);
                    }
                }
            }

            let reflow = opts.on_missing == OnMissing::Reflow;
            let Some(effective_tree) = apply_missing_mask(&req.layout, &present_flags, reflow)
            else {
                warnings.push(format!(
                    "no matching windows to place on screen `{}`",
                    target_screen.name
                ));
                continue;
            };

            let solved_slots = solve_layout(
                &effective_tree,
                target_screen.visible_frame,
                opts.padding,
                opts.gap,
            )?;

            // Collect present matched windows in order matching solved_slots.
            let present_windows: Vec<WindowInfo> = matched_by_leaf.into_iter().flatten().collect();

            for (slot, win) in solved_slots.into_iter().zip(present_windows) {
                planned_moves.push((
                    slot.selector.raw,
                    win,
                    slot.frame,
                    target_screen.clone(),
                    opts.raise_windows,
                ));
            }
        }

        let summary_profile = resolved_blocks
            .first()
            .and_then(|(_, opts, _)| opts.profile.clone());
        let summary_on_missing = resolved_blocks
            .first()
            .map_or(self.config.defaults.on_missing, |(_, opts, _)| {
                opts.on_missing
            });

        if dry_run {
            let placements = planned_moves
                .into_iter()
                .map(
                    |(selector, win, requested, screen, _)| WindowPlacementResult {
                        selector,
                        window_id: win.window_id,
                        app_name: win.app_name,
                        title: win.title,
                        screen_index: screen.index,
                        previous: win.frame,
                        requested,
                        actual: None,
                        delta: None,
                        status: PlacementStatus::Planned,
                        warnings: Vec::new(),
                    },
                )
                .collect();

            return Ok(ApplyReport {
                dry_run: true,
                profile: summary_profile,
                on_missing: summary_on_missing,
                ok: true,
                placements,
                skipped,
                warnings,
            });
        }

        // Persist pre-apply undo snapshot before mutating any window.
        if !planned_moves.is_empty() {
            let snapshot_windows = planned_moves
                .iter()
                .map(|(_, win, _, _, _)| WindowSnapshot {
                    window_id: win.window_id,
                    app_name: win.app_name.clone(),
                    bundle_id: win.bundle_id.clone(),
                    pid: win.pid,
                    title: win.title.clone(),
                    frame: win.frame,
                    screen_index: win.screen_index,
                })
                .collect();

            self.history
                .push(HistoryEntry {
                    timestamp: Timestamp::now(),
                    label: label.to_owned(),
                    windows: snapshot_windows,
                })
                .await?;
        }

        let mut placements = Vec::with_capacity(planned_moves.len());
        let mut all_ok = true;

        for (selector, win, requested, screen, raise) in planned_moves {
            match self
                .platform
                .apply_window_frame(&win, requested, screen.visible_frame, raise)
            {
                Ok(move_res) => {
                    let delta = move_res.actual.delta_from(requested);
                    let status = if delta.max_abs() <= DELTA_TOLERANCE_PT {
                        PlacementStatus::Applied
                    } else {
                        PlacementStatus::AppliedWithDelta
                    };
                    placements.push(WindowPlacementResult {
                        selector,
                        window_id: win.window_id,
                        app_name: win.app_name,
                        title: win.title,
                        screen_index: screen.index,
                        previous: win.frame,
                        requested,
                        actual: Some(move_res.actual),
                        delta: Some(delta),
                        status,
                        warnings: move_res.warnings,
                    });
                }
                Err(err) => {
                    all_ok = false;
                    placements.push(WindowPlacementResult {
                        selector,
                        window_id: win.window_id,
                        app_name: win.app_name,
                        title: win.title,
                        screen_index: screen.index,
                        previous: win.frame,
                        requested,
                        actual: None,
                        delta: None,
                        status: PlacementStatus::Failed,
                        warnings: vec![err.to_string()],
                    });
                }
            }
        }

        Ok(ApplyReport {
            dry_run: false,
            profile: summary_profile,
            on_missing: summary_on_missing,
            ok: all_ok,
            placements,
            skipped,
            warnings,
        })
    }
}

fn compile_screen_requests(
    parent_ov: &OptionOverrides,
    columns: Option<&[String]>,
    dsl: Option<&str>,
    layout: Option<&crate::layout::ir::LayoutNodeSpec>,
    screens: Option<&[ScreenLayoutSpec]>,
) -> Result<Vec<ScreenPlanRequest>> {
    if let Some(screen_blocks) = screens {
        if screen_blocks.is_empty() {
            return Err(RectError::InvalidSpec(
                "multi-screen spec `screens` array must not be empty".to_owned(),
            ));
        }
        let mut out = Vec::with_capacity(screen_blocks.len());
        for block in screen_blocks {
            let block_ov = OptionOverrides {
                profile: block.profile.clone().or_else(|| parent_ov.profile.clone()),
                screen: block.screen.clone().or_else(|| parent_ov.screen.clone()),
                gap: block.gap.or(parent_ov.gap),
                padding: block.padding.or(parent_ov.padding),
                on_missing: block.on_missing.or(parent_ov.on_missing),
                raise_windows: block.raise_windows.or(parent_ov.raise_windows),
                launch_timeout_ms: block.launch_timeout_ms.or(parent_ov.launch_timeout_ms),
            };
            let ir = compile_single_body(
                block.columns.as_deref(),
                block.dsl.as_deref(),
                block.layout.as_ref(),
            )?;
            out.push(ScreenPlanRequest {
                layout: ir,
                spec_overrides: block_ov,
            });
        }
        return Ok(out);
    }

    let ir = compile_single_body(columns, dsl, layout)?;
    Ok(vec![ScreenPlanRequest {
        layout: ir,
        spec_overrides: parent_ov.clone(),
    }])
}

fn compile_single_body(
    columns: Option<&[String]>,
    dsl: Option<&str>,
    layout: Option<&crate::layout::ir::LayoutNodeSpec>,
) -> Result<LayoutNode> {
    let count =
        usize::from(columns.is_some()) + usize::from(dsl.is_some()) + usize::from(layout.is_some());
    if count == 0 {
        return Err(RectError::InvalidSpec(
            "layout spec must specify one of `columns`, `dsl`, `layout`, or `screens`".to_owned(),
        ));
    }
    if count > 1 {
        return Err(RectError::InvalidSpec(
            "layout spec must specify only one of `columns`, `dsl`, or `layout`".to_owned(),
        ));
    }
    if let Some(cols) = columns {
        return parse_columns(cols);
    }
    if let Some(expr) = dsl {
        return parse_dsl(expr);
    }
    if let Some(tree) = layout {
        return compile_node_spec(tree);
    }
    Err(RectError::InvalidSpec("missing layout body".to_owned()))
}

/// Resolve a [`ScreenSelector`] against discovered displays.
pub fn resolve_screen(
    screens: &[ScreenInfo],
    selector: &ScreenSelector,
    cursor: Option<(f64, f64)>,
    windows: &[WindowInfo],
) -> Result<ScreenInfo> {
    if screens.is_empty() {
        return Err(RectError::ScreenNotFound("no screens available".to_owned()));
    }

    match selector {
        ScreenSelector::Main => screens
            .iter()
            .find(|s| s.is_main)
            .or_else(|| screens.first())
            .cloned()
            .ok_or_else(|| RectError::ScreenNotFound("main screen not found".to_owned())),
        ScreenSelector::Cursor => {
            if let Some((cx, cy)) = cursor
                && let Some(screen) = screens.iter().find(|s| s.frame.contains_point(cx, cy))
            {
                return Ok(screen.clone());
            }
            screens
                .iter()
                .find(|s| s.is_main)
                .or_else(|| screens.first())
                .cloned()
                .ok_or_else(|| RectError::ScreenNotFound("cursor screen not found".to_owned()))
        }
        ScreenSelector::Focused => {
            if let Some(focused) = windows.iter().find(|w| w.focused)
                && let Some(screen) = screens.iter().find(|s| s.index == focused.screen_index)
            {
                return Ok(screen.clone());
            }
            screens
                .iter()
                .find(|s| s.is_main)
                .or_else(|| screens.first())
                .cloned()
                .ok_or_else(|| RectError::ScreenNotFound("focused screen not found".to_owned()))
        }
        ScreenSelector::Index(idx) => screens
            .iter()
            .find(|s| s.index == *idx)
            .cloned()
            .ok_or_else(|| {
                RectError::ScreenNotFound(format!(
                    "screen index {idx} out of range (found {} display(s))",
                    screens.len()
                ))
            }),
        ScreenSelector::Name(query) => {
            let q = query.to_ascii_lowercase();
            screens
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(&q))
                .or_else(|| {
                    screens
                        .iter()
                        .find(|s| s.name.to_ascii_lowercase().contains(&q))
                })
                .cloned()
                .ok_or_else(|| {
                    let available: Vec<&str> = screens.iter().map(|s| s.name.as_str()).collect();
                    RectError::ScreenNotFound(format!(
                        "no display matching `{query}` (available: {})",
                        available.join(", ")
                    ))
                })
        }
    }
}

fn reverse_alias(
    aliases: &std::collections::BTreeMap<String, Vec<String>>,
    win: &WindowInfo,
) -> String {
    let app_l = win.app_name.to_ascii_lowercase();
    let bid_l = win
        .bundle_id
        .as_deref()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    for (alias, targets) in aliases {
        if targets.iter().any(|t| {
            let tl = t.to_ascii_lowercase();
            tl == app_l || (!bid_l.is_empty() && tl == bid_l)
        }) {
            return alias.clone();
        }
    }
    win.app_name.clone()
}

fn validate_preset_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(RectError::InvalidSpec(
            "preset name must be 1..=64 bytes".to_owned(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(RectError::InvalidSpec(format!(
            "preset name `{trimmed}` may only contain ASCII letters, digits, `-`, and `_`"
        )));
    }
    if matches!(
        trimmed,
        "list" | "show" | "capture" | "delete" | "apply" | "help"
    ) {
        return Err(RectError::InvalidSpec(format!(
            "preset name `{trimmed}` conflicts with a reserved subcommand"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::ProfileConfig, layout::parser::parse_columns, platform::MockPlatform};

    fn test_screens() -> Vec<ScreenInfo> {
        vec![
            ScreenInfo {
                index: 1,
                display_id: 1,
                name: "Studio Display".to_owned(),
                is_main: true,
                frame: Rect::new(0.0, 0.0, 1600.0, 900.0),
                visible_frame: Rect::new(0.0, 25.0, 1600.0, 875.0),
            },
            ScreenInfo {
                index: 2,
                display_id: 2,
                name: "Built-in Retina Display".to_owned(),
                is_main: false,
                frame: Rect::new(1600.0, 0.0, 1440.0, 900.0),
                visible_frame: Rect::new(1600.0, 25.0, 1440.0, 875.0),
            },
        ]
    }

    fn test_windows() -> Vec<WindowInfo> {
        vec![
            WindowInfo {
                window_id: 101,
                app_name: "Google Chrome".to_owned(),
                bundle_id: Some("com.google.Chrome".to_owned()),
                pid: 1001,
                title: "Docs".to_owned(),
                screen_index: 1,
                frame: Rect::new(100.0, 100.0, 800.0, 600.0),
                z_index: 0,
                minimized: false,
                hidden: false,
                focused: true,
                subrole: Some("AXStandardWindow".to_owned()),
            },
            WindowInfo {
                window_id: 102,
                app_name: "Ghostty".to_owned(),
                bundle_id: Some("com.mitchellh.ghostty".to_owned()),
                pid: 1002,
                title: "zsh".to_owned(),
                screen_index: 1,
                frame: Rect::new(200.0, 120.0, 900.0, 650.0),
                z_index: 1,
                minimized: false,
                hidden: false,
                focused: false,
                subrole: Some("AXStandardWindow".to_owned()),
            },
            WindowInfo {
                window_id: 103,
                app_name: "Axon".to_owned(),
                bundle_id: Some("ai.cellis.axon".to_owned()),
                pid: 1003,
                title: "Axon".to_owned(),
                screen_index: 1,
                frame: Rect::new(300.0, 140.0, 1000.0, 700.0),
                z_index: 2,
                minimized: false,
                hidden: false,
                focused: false,
                subrole: Some("AXStandardWindow".to_owned()),
            },
        ]
    }

    #[tokio::test]
    async fn test_should_tile_report_min_width_delta_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let platform = MockPlatform::with_single_screen(test_screens(), test_windows());
        // Simulate Axon's 1000pt minimum width constraint from RFC-63
        platform.set_min_size(103, 1000.0, 400.0);

        let engine = Engine::new(
            platform,
            Config::default(),
            dir.path().join("config.toml"),
            HistoryStore::in_state_dir(dir.path()),
        );

        let layout = parse_columns(&["chrome".into(), "ghostty".into(), "axon".into()]).unwrap();
        let report = engine
            .apply_single(
                "tile",
                layout,
                &OptionOverrides::default(),
                &OptionOverrides::default(),
                false,
            )
            .await
            .unwrap();

        assert!(report.ok);
        assert_eq!(report.placements.len(), 3);
        assert_eq!(report.placements[0].status, PlacementStatus::Applied);
        assert_eq!(report.placements[1].status, PlacementStatus::Applied);
        // Axon requested ~523pt wide, clamped to 1000pt min width & shifted left to stay on screen
        assert_eq!(
            report.placements[2].status,
            PlacementStatus::AppliedWithDelta
        );
        let actual_axon = report.placements[2].actual.unwrap();
        assert_eq!(actual_axon.width, 1000.0);
        assert!(actual_axon.right() <= 1600.0);

        // Undo restores all three windows to original frames
        let undo = engine.undo(1, false).await.unwrap();
        assert_eq!(undo.placements.len(), 3);
        assert_eq!(undo.remaining_history, 0);
        let wins = engine.platform().current_windows();
        assert_eq!(wins[0].frame, Rect::new(100.0, 100.0, 800.0, 600.0));
        assert_eq!(wins[1].frame, Rect::new(200.0, 120.0, 900.0, 650.0));
        assert_eq!(wins[2].frame, Rect::new(300.0, 140.0, 1000.0, 700.0));
    }

    #[tokio::test]
    async fn test_should_auto_launch_missing_app_via_profile() {
        let dir = tempfile::tempdir().unwrap();
        let platform = MockPlatform::with_single_screen(test_screens(), test_windows());
        platform.register_launchable(
            "com.apple.Safari",
            WindowInfo {
                window_id: 204,
                app_name: "Safari".to_owned(),
                bundle_id: Some("com.apple.Safari".to_owned()),
                pid: 2004,
                title: "Start Page".to_owned(),
                screen_index: 1,
                frame: Rect::new(50.0, 50.0, 800.0, 600.0),
                z_index: 0,
                minimized: false,
                hidden: false,
                focused: true,
                subrole: Some("AXStandardWindow".to_owned()),
            },
        );

        let mut cfg = Config::default();
        cfg.profiles.insert(
            "auto".to_owned(),
            ProfileConfig {
                on_missing: Some(OnMissing::Launch),
                launch_timeout_ms: Some(1000),
                ..Default::default()
            },
        );

        let engine = Engine::new(
            platform,
            cfg,
            dir.path().join("config.toml"),
            HistoryStore::in_state_dir(dir.path()),
        );

        let layout =
            parse_columns(&["chrome".into(), "ghostty:50%".into(), "safari".into()]).unwrap();
        let cli = OptionOverrides {
            profile: Some("auto".to_owned()),
            ..Default::default()
        };
        let report = engine
            .apply_single("tile", layout, &OptionOverrides::default(), &cli, false)
            .await
            .unwrap();

        assert!(report.ok);
        assert_eq!(report.profile.as_deref(), Some("auto"));
        assert_eq!(report.on_missing, OnMissing::Launch);
        assert_eq!(report.placements.len(), 3);
        assert!(report.skipped.is_empty());
        assert_eq!(report.placements[2].window_id, 204);
    }

    #[tokio::test]
    async fn test_should_capture_and_delete_preset() {
        let dir = tempfile::tempdir().unwrap();
        let platform = MockPlatform::with_single_screen(test_screens(), test_windows());
        let config_path = dir.path().join("config.toml");
        let mut engine = Engine::new(
            platform,
            Config::default(),
            config_path.clone(),
            HistoryStore::in_state_dir(dir.path()),
        );

        let captured = engine
            .capture_preset("captured-desk", None, None, None)
            .await
            .unwrap();
        let cols = captured.columns.unwrap();
        assert_eq!(cols.len(), 3);
        assert!(cols[0].starts_with("chrome:"));
        assert!(cols[1].starts_with("ghostty:"));
        assert!(cols[2].starts_with("axon:"));

        // Reload config from disk to verify persistence
        let reloaded = Config::load(&config_path).await.unwrap();
        assert!(reloaded.presets.contains_key("captured-desk"));

        engine.delete_preset("captured-desk").await.unwrap();
        let reloaded2 = Config::load(&config_path).await.unwrap();
        assert!(!reloaded2.presets.contains_key("captured-desk"));
    }
}
