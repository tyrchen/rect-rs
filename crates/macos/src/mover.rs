//! Rectangle-style macOS window mover implementing:
//! 1. App unhide & window unminimize
//! 2. `AXEnhancedUserInterface` RAII guard (skipped if VoiceOver or Switch Control is active)
//! 3. Dynamic `sizeFirst` vs `positionFirst` ordering (with cross-screen re-size check)
//! 4. `BestEffort` screen-boundary clamping for min-width / character-grid apps
//! 5. Optional `AXRaise` action

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::AXUIElement;
use objc2_core_foundation::CFRetained;
use rect_rs_core::{
    error::{RectError, Result},
    model::{MoveResult, Rect, ScreenInfo, WindowInfo},
};
use tracing::debug;

use crate::{
    ax::{self, EnhancedUiGuard},
    window::assign_screen_index,
};

/// Move and resize `window` to `target` within `visible_frame`.
pub fn move_window(
    window: &WindowInfo,
    target: Rect,
    visible_frame: Rect,
    screens: &[ScreenInfo],
    raise: bool,
) -> Result<MoveResult> {
    let mut warnings = Vec::new();

    // 1. Unhide owning application if hidden.
    if window.hidden
        && let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(window.pid)
    {
        let _ = app.unhide();
    }

    let ax_app = ax::application_element(window.pid);
    let ax_win = locate_ax_window(&ax_app, window)?;

    // 2. Unminimize window if minimized.
    if ax::get_bool_attr(&ax_win, "AXMinimized").unwrap_or(false)
        && let Err(err) = ax::set_bool_attr(&ax_win, "AXMinimized", false)
    {
        warnings.push(format!("failed to unminimize window: {err}"));
    }

    // 3. Acquire `AXEnhancedUserInterface` RAII guard (respecting VoiceOver & Switch Control).
    let workspace = NSWorkspace::sharedWorkspace();
    let skip_guard = workspace.isVoiceOverEnabled() || workspace.isSwitchControlEnabled();
    let _guard = EnhancedUiGuard::acquire(ax_app, skip_guard);

    // 4. Dynamic `sizeFirst` vs `positionFirst` ordering (Rectangle StandardWindowMover strategy).
    let current = ax::get_frame(&ax_win).unwrap_or(window.frame);
    let current_screen = assign_screen_index(current, screens);
    let target_screen = assign_screen_index(target, screens);
    let cross_screen = current_screen != target_screen;

    let size_first =
        cross_screen || current.width > target.width + 1.0 || current.height > target.height + 1.0;

    debug!(
        window_id = window.window_id,
        app = %window.app_name,
        cross_screen,
        size_first,
        "moving macOS window"
    );

    if size_first {
        if let Err(err) = ax::set_size(&ax_win, target.width, target.height) {
            warnings.push(format!("initial set_size warning: {err}"));
        }
        ax::set_position(&ax_win, target.x, target.y)?;

        // Re-check size after moving (essential for cross-screen moves where the source display
        // may have clamped the initial size before the window reached the destination display).
        let mid = ax::get_frame(&ax_win).unwrap_or(target);
        if ((mid.width - target.width).abs() > 2.0 || (mid.height - target.height).abs() > 2.0)
            && let Err(err) = ax::set_size(&ax_win, target.width, target.height)
        {
            warnings.push(format!("secondary set_size warning: {err}"));
        }
    } else {
        ax::set_position(&ax_win, target.x, target.y)?;
        if let Err(err) = ax::set_size(&ax_win, target.width, target.height) {
            warnings.push(format!("set_size warning: {err}"));
        }
        // Verify position did not get pushed by edge clamp during expansion.
        let mid = ax::get_frame(&ax_win).unwrap_or(target);
        if (mid.x - target.x).abs() > 2.0 || (mid.y - target.y).abs() > 2.0 {
            let _ = ax::set_position(&ax_win, target.x, target.y);
        }
    }

    // 5. BestEffort boundary check: if app min-width or character-cell rounding pushed the window
    // outside `visible_frame`, shift its origin so the window stays on-screen.
    let mut actual = ax::get_frame(&ax_win).unwrap_or(target);
    let clamped = actual.clamp_origin_within(visible_frame);
    let mut adjusted_for_bounds = false;

    if ((clamped.x - actual.x).abs() > 1.0 || (clamped.y - actual.y).abs() > 1.0)
        && ax::set_position(&ax_win, clamped.x, clamped.y).is_ok()
    {
        adjusted_for_bounds = true;
        actual = ax::get_frame(&ax_win).unwrap_or(clamped);
        warnings.push(
            "adjusted window origin to keep it within display visible frame (BestEffort)"
                .to_owned(),
        );
    }

    // 6. Raise window if requested (fallback to `AXMain` / app activation for SwiftUI windows
    // that do not implement `AXRaise`).
    if raise && let Err(err) = ax::perform_action(&ax_win, "AXRaise") {
        let fallback_ok = ax::set_bool_attr(&ax_win, "AXMain", true).is_ok()
            || NSRunningApplication::runningApplicationWithProcessIdentifier(window.pid)
                .is_some_and(|app| {
                    #[allow(deprecated)]
                    app.activateWithOptions(
                        objc2_app_kit::NSApplicationActivationOptions::ActivateIgnoringOtherApps,
                    )
                });
        if !fallback_ok {
            warnings.push(format!("AXRaise warning: {err}"));
        }
    }

    Ok(MoveResult {
        actual,
        adjusted_for_bounds,
        warnings,
    })
}

fn locate_ax_window(ax_app: &AXUIElement, target: &WindowInfo) -> Result<CFRetained<AXUIElement>> {
    let candidates = ax::get_element_array_attr(ax_app, "AXWindows");
    if candidates.is_empty() {
        return Err(RectError::WindowNotFound {
            selector: format!("{} (id:{})", target.app_name, target.window_id),
            reason: "application reported no AXWindows on current Space".to_owned(),
        });
    }

    // 1. Exact CGWindowID match via `_AXUIElementGetWindow`.
    for win in &candidates {
        if ax::window_id_for_element(win) == Some(target.window_id) {
            return Ok(win.clone());
        }
    }

    // 2. Fallback: closest match by title and frame geometry.
    let mut best: Option<(CFRetained<AXUIElement>, f64)> = None;
    for win in candidates {
        let title = ax::get_string_attr(&win, "AXTitle").unwrap_or_default();
        let frame = ax::get_frame(&win).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        let geom_diff = (frame.x - target.frame.x).abs()
            + (frame.y - target.frame.y).abs()
            + (frame.width - target.frame.width).abs()
            + (frame.height - target.frame.height).abs();
        let title_penalty = if title == target.title { 0.0 } else { 100.0 };
        let score = geom_diff + title_penalty;
        if best.as_ref().is_none_or(|(_, s)| score < *s) {
            best = Some((win, score));
        }
    }

    best.map(|(w, _)| w)
        .ok_or_else(|| RectError::WindowNotFound {
            selector: format!("{} (id:{})", target.app_name, target.window_id),
            reason: "could not re-locate AXUIElement window handle".to_owned(),
        })
}
