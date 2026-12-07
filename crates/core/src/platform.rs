//! Platform abstraction boundary and deterministic [`MockPlatform`] for pure-Rust testing.

use std::{collections::HashMap, future::Future, sync::Mutex};

use crate::{
    error::{RectError, Result},
    model::{MoveResult, Rect, ScreenInfo, WindowInfo},
};

/// Accessibility and environment status reported by the OS platform layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformStatus {
    /// Whether the current process has Accessibility trust.
    pub accessibility_trusted: bool,
    /// Detected host terminal or application name, if known.
    pub host_app: Option<String>,
    /// Whether VoiceOver is currently enabled.
    pub voice_over_enabled: bool,
    /// Whether Switch Control is currently enabled.
    pub switch_control_enabled: bool,
    /// Platform-specific actionable permission hints.
    pub hints: Vec<String>,
}

/// Abstract OS window-management boundary isolating macOS Accessibility & CoreGraphics APIs
/// from the pure-Rust layout solver, matcher, and orchestration engine.
pub trait Platform: Send + Sync {
    /// Check Accessibility permissions and accessibility assistive-tech state.
    fn check_accessibility(&self, prompt: bool) -> Result<PlatformStatus>;

    /// List all connected displays in unified AX visual coordinates.
    fn list_screens(&self) -> Result<Vec<ScreenInfo>>;

    /// Query the current mouse pointer position in unified AX visual coordinates.
    fn cursor_position(&self) -> Result<Option<(f64, f64)>>;

    /// Enumerate windows on the current Space.
    ///
    /// When `include_all` is `false`, returns standard application windows (`AXStandardWindow`).
    /// When `include_all` is `true`, includes dialogs, sheets, and non-standard subroles.
    fn list_windows(&self, include_all: bool) -> Result<Vec<WindowInfo>>;

    /// Move and resize a window to `target` within `visible_frame`, applying Rectangle-style
    /// `AXEnhancedUserInterface` guard, dynamic size/position order, and best-effort clamping.
    fn apply_window_frame(
        &self,
        window: &WindowInfo,
        target: Rect,
        visible_frame: Rect,
        raise: bool,
    ) -> Result<MoveResult>;

    /// Launch an application by candidate bundle IDs or app names (used for `--on-missing launch`).
    fn launch_app(&self, candidates: &[String]) -> impl Future<Output = Result<()>> + Send;
}

/// Recorded window move in [`MockPlatform`].
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedMove {
    /// Target window ID.
    pub window_id: u32,
    /// Requested frame.
    pub requested: Rect,
    /// Actual frame after mock constraints and clamping.
    pub actual: Rect,
    /// Whether `raise` was requested.
    pub raised: bool,
}

#[derive(Debug, Default)]
struct MockState {
    trusted: bool,
    screens: Vec<ScreenInfo>,
    cursor: Option<(f64, f64)>,
    windows: Vec<WindowInfo>,
    min_sizes: HashMap<u32, (f64, f64)>,
    launchable_windows: HashMap<String, WindowInfo>,
    moves: Vec<RecordedMove>,
    launched: Vec<Vec<String>>,
}

/// Deterministic in-memory [`Platform`] implementation for unit and integration testing.
#[derive(Debug)]
pub struct MockPlatform {
    state: Mutex<MockState>,
}

impl MockPlatform {
    /// Create a mock platform with a single 1600x900 main display (25pt menu bar) and trusted
    /// access.
    #[must_use]
    pub fn with_single_screen(screens: Vec<ScreenInfo>, windows: Vec<WindowInfo>) -> Self {
        Self {
            state: Mutex::new(MockState {
                trusted: true,
                screens,
                cursor: Some((500.0, 500.0)),
                windows,
                ..Default::default()
            }),
        }
    }

    /// Set whether Accessibility trust is enabled.
    pub fn set_trusted(&self, trusted: bool) {
        if let Ok(mut guard) = self.state.lock() {
            guard.trusted = trusted;
        }
    }

    /// Set mock cursor position in AX coordinates.
    pub fn set_cursor(&self, pos: (f64, f64)) {
        if let Ok(mut guard) = self.state.lock() {
            guard.cursor = Some(pos);
        }
    }

    /// Configure a simulated minimum `(width, height)` constraint for `window_id`
    /// (to verify BestEffort clamping and `delta` reporting).
    pub fn set_min_size(&self, window_id: u32, min_w: f64, min_h: f64) {
        if let Ok(mut guard) = self.state.lock() {
            guard.min_sizes.insert(window_id, (min_w, min_h));
        }
    }

    /// Register a window that appears immediately when `launch_app` is invoked for `key`.
    pub fn register_launchable(&self, key: impl Into<String>, window: WindowInfo) {
        if let Ok(mut guard) = self.state.lock() {
            guard
                .launchable_windows
                .insert(key.into().to_ascii_lowercase(), window);
        }
    }

    /// Return a snapshot of all recorded moves.
    #[must_use]
    pub fn recorded_moves(&self) -> Vec<RecordedMove> {
        self.state
            .lock()
            .map(|g| g.moves.clone())
            .unwrap_or_default()
    }

    /// Return a snapshot of current mock windows.
    #[must_use]
    pub fn current_windows(&self) -> Vec<WindowInfo> {
        self.state
            .lock()
            .map(|g| g.windows.clone())
            .unwrap_or_default()
    }
}

impl Platform for MockPlatform {
    fn check_accessibility(&self, _prompt: bool) -> Result<PlatformStatus> {
        let guard = self
            .state
            .lock()
            .map_err(|_| RectError::Platform("mock mutex poisoned".to_owned()))?;
        Ok(PlatformStatus {
            accessibility_trusted: guard.trusted,
            host_app: Some("MockTerminal".to_owned()),
            voice_over_enabled: false,
            switch_control_enabled: false,
            hints: if guard.trusted {
                Vec::new()
            } else {
                vec!["Grant Accessibility permission to MockTerminal".to_owned()]
            },
        })
    }

    fn list_screens(&self) -> Result<Vec<ScreenInfo>> {
        let guard = self
            .state
            .lock()
            .map_err(|_| RectError::Platform("mock mutex poisoned".to_owned()))?;
        Ok(guard.screens.clone())
    }

    fn cursor_position(&self) -> Result<Option<(f64, f64)>> {
        let guard = self
            .state
            .lock()
            .map_err(|_| RectError::Platform("mock mutex poisoned".to_owned()))?;
        Ok(guard.cursor)
    }

    fn list_windows(&self, _include_all: bool) -> Result<Vec<WindowInfo>> {
        let guard = self
            .state
            .lock()
            .map_err(|_| RectError::Platform("mock mutex poisoned".to_owned()))?;
        Ok(guard.windows.clone())
    }

    fn apply_window_frame(
        &self,
        window: &WindowInfo,
        target: Rect,
        visible_frame: Rect,
        raise: bool,
    ) -> Result<MoveResult> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| RectError::Platform("mock mutex poisoned".to_owned()))?;
        if !guard.trusted {
            return Err(RectError::PermissionDenied(
                "mock accessibility not trusted".to_owned(),
            ));
        }

        let (min_w, min_h) = guard
            .min_sizes
            .get(&window.window_id)
            .copied()
            .unwrap_or((1.0, 1.0));
        let applied_size = Rect::new(
            target.x,
            target.y,
            target.width.max(min_w),
            target.height.max(min_h),
        );
        let clamped = applied_size.clamp_origin_within(visible_frame);
        let adjusted_for_bounds = !clamped.approx_eq(applied_size, 0.5);

        if let Some(w) = guard
            .windows
            .iter_mut()
            .find(|w| w.window_id == window.window_id)
        {
            w.frame = clamped;
            w.minimized = false;
            w.hidden = false;
        } else {
            return Err(RectError::WindowNotFound {
                selector: format!("id:{}", window.window_id),
                reason: "mock window disappeared before move".to_owned(),
            });
        }

        guard.moves.push(RecordedMove {
            window_id: window.window_id,
            requested: target,
            actual: clamped,
            raised: raise,
        });

        let mut warnings = Vec::new();
        if adjusted_for_bounds {
            warnings.push(
                "adjusted window origin to keep it within screen visible frame (BestEffort)"
                    .to_owned(),
            );
        }

        Ok(MoveResult {
            actual: clamped,
            adjusted_for_bounds,
            warnings,
        })
    }

    fn launch_app(&self, candidates: &[String]) -> impl Future<Output = Result<()>> + Send {
        let res = (|| {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| RectError::Platform("mock mutex poisoned".to_owned()))?;
            guard.launched.push(candidates.to_vec());
            for cand in candidates {
                let key = cand.to_ascii_lowercase();
                if let Some(win) = guard.launchable_windows.remove(&key) {
                    guard.windows.push(win);
                    return Ok(());
                }
            }
            Ok(())
        })();
        std::future::ready(res)
    }
}
