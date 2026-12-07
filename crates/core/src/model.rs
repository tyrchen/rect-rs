//! Core domain models shared across layout solving, matching, platform adapters, and CLI reports.

use std::{fmt, str::FromStr};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{RectError, Result};

/// Rectangle in unified AX/CG global visual coordinates:
/// origin `(0, 0)` is the top-left corner of the primary display, with `+Y` pointing downward.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    /// Horizontal origin in points.
    pub x: f64,
    /// Vertical origin in points (top-down from primary display top edge).
    pub y: f64,
    /// Width in points.
    pub width: f64,
    /// Height in points.
    pub height: f64,
}

impl Rect {
    /// Create a new rectangle from origin and dimensions (normalizing `-0.0` to `0.0`).
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x: if x == 0.0 { 0.0 } else { x },
            y: if y == 0.0 { 0.0 } else { y },
            width: if width == 0.0 { 0.0 } else { width },
            height: if height == 0.0 { 0.0 } else { height },
        }
    }

    /// Right edge (`x + width`).
    #[must_use]
    pub fn right(self) -> f64 {
        self.x + self.width
    }

    /// Bottom edge (`y + height`).
    #[must_use]
    pub fn bottom(self) -> f64 {
        self.y + self.height
    }

    /// Center point `(cx, cy)`.
    #[must_use]
    pub fn center(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Area in square points (clamped at 0).
    #[must_use]
    pub fn area(self) -> f64 {
        self.width.max(0.0) * self.height.max(0.0)
    }

    /// Whether a point `(px, py)` lies within this rectangle.
    #[must_use]
    pub fn contains_point(self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }

    /// Area of intersection between `self` and `other`.
    #[must_use]
    pub fn intersection_area(self, other: Self) -> f64 {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = self.right().min(other.right());
        let y2 = self.bottom().min(other.bottom());
        (x2 - x1).max(0.0) * (y2 - y1).max(0.0)
    }

    /// Inset the rectangle uniformly by `padding` on all four edges.
    #[must_use]
    pub fn inset(self, padding: f64) -> Self {
        let pad = padding.max(0.0);
        let width = (self.width - 2.0 * pad).max(0.0);
        let height = (self.height - 2.0 * pad).max(0.0);
        Self::new(self.x + pad, self.y + pad, width, height)
    }

    /// Compute signed delta (`actual - requested`) component-by-component.
    #[must_use]
    pub fn delta_from(self, requested: Self) -> RectDelta {
        RectDelta {
            dx: self.x - requested.x,
            dy: self.y - requested.y,
            dw: self.width - requested.width,
            dh: self.height - requested.height,
        }
    }

    /// Returns true if all four components are within `tolerance` points of `other`.
    #[must_use]
    pub fn approx_eq(self, other: Self, tolerance: f64) -> bool {
        (self.x - other.x).abs() <= tolerance
            && (self.y - other.y).abs() <= tolerance
            && (self.width - other.width).abs() <= tolerance
            && (self.height - other.height).abs() <= tolerance
    }

    /// Clamp a window rectangle's origin so that it stays within `bounds` on a best-effort basis,
    /// mirroring Rectangle's `BestEffortWindowMover`.
    #[must_use]
    pub fn clamp_origin_within(self, bounds: Self) -> Self {
        let mut x = self.x;
        let mut y = self.y;

        if x + self.width > bounds.right() {
            x = (bounds.right() - self.width).max(bounds.x);
        }
        if x < bounds.x {
            x = bounds.x;
        }
        if y + self.height > bounds.bottom() {
            y = (bounds.bottom() - self.height).max(bounds.y);
        }
        if y < bounds.y {
            y = bounds.y;
        }

        Self::new(x, y, self.width, self.height)
    }
}

/// Difference between an actual window frame and its requested frame (`actual - requested`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RectDelta {
    /// Horizontal position delta (`actual.x - requested.x`).
    pub dx: f64,
    /// Vertical position delta (`actual.y - requested.y`).
    pub dy: f64,
    /// Width delta (`actual.width - requested.width`).
    pub dw: f64,
    /// Height delta (`actual.height - requested.height`).
    pub dh: f64,
}

impl RectDelta {
    /// Zero delta.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            dx: 0.0,
            dy: 0.0,
            dw: 0.0,
            dh: 0.0,
        }
    }

    /// Maximum absolute deviation across all four components.
    #[must_use]
    pub fn max_abs(self) -> f64 {
        self.dx
            .abs()
            .max(self.dy.abs())
            .max(self.dw.abs())
            .max(self.dh.abs())
    }
}

/// Display geometry and metadata in unified AX visual coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenInfo {
    /// 1-based display index as reported to users (`1`, `2`, ...).
    pub index: usize,
    /// CoreGraphics display identifier (`CGDirectDisplayID`).
    pub display_id: u32,
    /// Localized display name (e.g., `Studio Display`, `Built-in Retina Display`).
    pub name: String,
    /// Whether this is the primary macOS display (origin `(0, 0)`).
    pub is_main: bool,
    /// Full display bounds in AX coordinates.
    pub frame: Rect,
    /// Usable display bounds excluding menu bar and dock, in AX coordinates.
    pub visible_frame: Rect,
}

/// Metadata and geometry of an application window on the current Space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    /// `CGWindowID` associated with this window (or synthetic fallback ID if unavailable).
    pub window_id: u32,
    /// Localized application name (e.g., `Google Chrome`, `Ghostty`).
    pub app_name: String,
    /// Application bundle identifier (e.g., `com.google.Chrome`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    /// Application process ID.
    pub pid: i32,
    /// Window title text.
    pub title: String,
    /// 1-based index of the screen containing the majority of this window.
    pub screen_index: usize,
    /// Current window frame in AX coordinates.
    pub frame: Rect,
    /// Front-to-back stacking order (`0` is frontmost on screen).
    pub z_index: usize,
    /// Whether the window is currently minimized to the Dock.
    pub minimized: bool,
    /// Whether the owning application is currently hidden (`Cmd+H`).
    pub hidden: bool,
    /// Whether this window is currently focused.
    pub focused: bool,
    /// AX subrole (e.g., `AXStandardWindow`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subrole: Option<String>,
}

/// How to select a target display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ScreenSelector {
    /// Primary display (`is_main == true`).
    #[default]
    Main,
    /// Display currently containing the mouse pointer.
    Cursor,
    /// Display containing the currently focused window.
    Focused,
    /// 1-based display index (`1`, `2`, ...).
    Index(usize),
    /// Case-insensitive substring match against display `name`.
    Name(String),
}

impl fmt::Display for ScreenSelector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Main => f.write_str("main"),
            Self::Cursor => f.write_str("cursor"),
            Self::Focused => f.write_str("focused"),
            Self::Index(idx) => write!(f, "{idx}"),
            Self::Name(name) => f.write_str(name),
        }
    }
}

impl FromStr for ScreenSelector {
    type Err = RectError;

    fn from_str(s: &str) -> Result<Self> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(RectError::InvalidSpec(
                "screen selector must not be empty".to_owned(),
            ));
        }
        if trimmed.len() > 256 {
            return Err(RectError::InvalidSpec(
                "screen selector exceeds 256 bytes".to_owned(),
            ));
        }

        match trimmed.to_ascii_lowercase().as_str() {
            "main" | "primary" => Ok(Self::Main),
            "cursor" | "mouse" => Ok(Self::Cursor),
            "focused" | "active" => Ok(Self::Focused),
            _ => {
                if let Ok(index) = trimmed.parse::<usize>() {
                    if index == 0 {
                        return Err(RectError::InvalidSpec(
                            "screen index is 1-based and must be >= 1".to_owned(),
                        ));
                    }
                    Ok(Self::Index(index))
                } else {
                    Ok(Self::Name(trimmed.to_owned()))
                }
            }
        }
    }
}

impl Serialize for ScreenSelector {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for ScreenSelector {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Self::from_str(&raw).map_err(serde::de::Error::custom)
    }
}

/// Strategy when a referenced application or window is not present on the current Space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OnMissing {
    /// Keep the missing window's slot as empty whitespace.
    #[default]
    KeepSlot,
    /// Remove missing windows from the layout tree and redistribute space among remaining windows.
    Reflow,
    /// Launch the missing application and wait up to `launch_timeout_ms` for a standard window.
    Launch,
    /// Fail immediately with an error before moving any windows.
    Error,
}

impl fmt::Display for OnMissing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeepSlot => f.write_str("keep-slot"),
            Self::Reflow => f.write_str("reflow"),
            Self::Launch => f.write_str("launch"),
            Self::Error => f.write_str("error"),
        }
    }
}

impl FromStr for OnMissing {
    type Err = RectError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "keep-slot" | "keep_slot" | "keepslot" => Ok(Self::KeepSlot),
            "reflow" => Ok(Self::Reflow),
            "launch" => Ok(Self::Launch),
            "error" | "strict" => Ok(Self::Error),
            other => Err(RectError::InvalidSpec(format!(
                "unknown on_missing mode `{other}`; expected one of: keep-slot, reflow, launch, \
                 error"
            ))),
        }
    }
}

/// Result of `rect-rs doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    /// Whether the current process has macOS Accessibility trust.
    pub accessibility_trusted: bool,
    /// Detected host terminal or application name, if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_app: Option<String>,
    /// Number of connected screens discovered.
    pub screen_count: usize,
    /// Number of standard windows visible on the current Space.
    pub window_count: usize,
    /// Whether macOS VoiceOver is currently active (affects `AXEnhancedUserInterface` guard).
    pub voice_over_enabled: bool,
    /// Whether macOS Switch Control is currently active.
    pub switch_control_enabled: bool,
    /// Path to the active configuration file.
    pub config_path: String,
    /// Whether the configuration file currently exists on disk.
    pub config_exists: bool,
    /// Actionable hints when permissions or configuration need attention.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
}

/// Result of `rect-rs inspect`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectReport {
    /// Coordinate system description (`ax-top-left`).
    pub coordinate_system: String,
    /// Current cursor position in AX coordinates, if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<(f64, f64)>,
    /// Discovered displays.
    pub screens: Vec<ScreenInfo>,
    /// Discovered windows on the current Space.
    pub windows: Vec<WindowInfo>,
}

/// Outcome returned by `Platform::apply_window_frame`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveResult {
    /// Actual window frame read back after moving and best-effort clamping.
    pub actual: Rect,
    /// Whether best-effort screen boundary clamping adjusted the window origin.
    pub adjusted_for_bounds: bool,
    /// Non-fatal warnings generated during window manipulation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Status of an individual window placement in an [`ApplyReport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlacementStatus {
    /// Dry-run plan entry (no window was moved).
    Planned,
    /// Window was moved to the requested frame within tolerance.
    Applied,
    /// Window was moved, but actual frame deviates from requested (e.g., min-width or cell grid).
    AppliedWithDelta,
    /// Moving the window failed.
    Failed,
}

/// Per-window result entry in an [`ApplyReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowPlacementResult {
    /// Original selector that matched this window.
    pub selector: String,
    /// Matched window ID.
    pub window_id: u32,
    /// Application name.
    pub app_name: String,
    /// Window title.
    pub title: String,
    /// Target display index (1-based).
    pub screen_index: usize,
    /// Frame before the move.
    pub previous: Rect,
    /// Frame requested by the layout solver.
    pub requested: Rect,
    /// Actual frame read back after the move (`None` in dry-run or on hard failure).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<Rect>,
    /// Signed difference `actual - requested` (`None` in dry-run or on hard failure).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<RectDelta>,
    /// Placement outcome status.
    pub status: PlacementStatus,
    /// Non-fatal warnings or failure reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Details of a slot that could not be matched to a window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedSlot {
    /// Original selector text.
    pub selector: String,
    /// Human-readable reason (e.g. app not running or window on another Space).
    pub reason: String,
    /// Active `on_missing` policy that governed how this slot was handled.
    pub policy: OnMissing,
}

/// Structured report returned by `tile`, `center`, `apply`, and `preset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    /// Whether this was a `--dry-run` preview.
    pub dry_run: bool,
    /// Effective profile name used, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Effective `on_missing` mode used.
    pub on_missing: OnMissing,
    /// Whether all planned window operations succeeded without failures.
    pub ok: bool,
    /// Per-window placement results.
    pub placements: Vec<WindowPlacementResult>,
    /// Selectors that had no matching window on the current Space.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<SkippedSlot>,
    /// General non-fatal warnings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Saved state of a single window in the undo history stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSnapshot {
    /// `CGWindowID` when the snapshot was captured.
    pub window_id: u32,
    /// Application name.
    pub app_name: String,
    /// Optional bundle ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    /// Application PID.
    pub pid: i32,
    /// Window title when captured.
    pub title: String,
    /// Window frame in AX coordinates when captured.
    pub frame: Rect,
    /// Target screen index when captured.
    pub screen_index: usize,
}

/// Single step in the undo history stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// UTC timestamp when the layout was applied.
    pub timestamp: Timestamp,
    /// Description of the command that triggered this snapshot.
    pub label: String,
    /// Pre-apply window frames captured before moving.
    pub windows: Vec<WindowSnapshot>,
}

/// Structured report returned by `rect-rs undo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoReport {
    /// Whether this was a `--dry-run` preview.
    pub dry_run: bool,
    /// Number of history steps undone.
    pub steps_undone: usize,
    /// Label of the restored history snapshot.
    pub restored_label: String,
    /// Timestamp of the restored history snapshot.
    pub restored_timestamp: Timestamp,
    /// Per-window restore results.
    pub placements: Vec<WindowPlacementResult>,
    /// Snapshots that could not be matched to a currently open window.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<SkippedSlot>,
    /// Remaining history depth after this undo.
    pub remaining_history: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_clamp_origin_within_bounds_best_effort() {
        let bounds = Rect::new(0.0, 25.0, 1440.0, 875.0);
        // Window overflows right & bottom due to minimum width/height
        let actual = Rect::new(1000.0, 500.0, 600.0, 500.0);
        let clamped = actual.clamp_origin_within(bounds);
        assert_eq!(clamped, Rect::new(840.0, 400.0, 600.0, 500.0));

        // Window larger than screen stays anchored at top-left of visible bounds
        let huge = Rect::new(100.0, 100.0, 2000.0, 1200.0);
        let clamped_huge = huge.clamp_origin_within(bounds);
        assert_eq!(clamped_huge, Rect::new(0.0, 25.0, 2000.0, 1200.0));
    }

    #[test]
    fn test_should_parse_screen_selector_variants() {
        assert_eq!(
            ScreenSelector::from_str("main").unwrap(),
            ScreenSelector::Main
        );
        assert_eq!(
            ScreenSelector::from_str("cursor").unwrap(),
            ScreenSelector::Cursor
        );
        assert_eq!(
            ScreenSelector::from_str("focused").unwrap(),
            ScreenSelector::Focused
        );
        assert_eq!(
            ScreenSelector::from_str("2").unwrap(),
            ScreenSelector::Index(2)
        );
        assert_eq!(
            ScreenSelector::from_str("Studio Display").unwrap(),
            ScreenSelector::Name("Studio Display".to_owned())
        );
        assert!(ScreenSelector::from_str("0").is_err());
        assert!(ScreenSelector::from_str("").is_err());
    }

    #[test]
    fn test_should_parse_on_missing_modes() {
        assert_eq!(
            OnMissing::from_str("keep-slot").unwrap(),
            OnMissing::KeepSlot
        );
        assert_eq!(OnMissing::from_str("reflow").unwrap(), OnMissing::Reflow);
        assert_eq!(OnMissing::from_str("launch").unwrap(), OnMissing::Launch);
        assert_eq!(OnMissing::from_str("error").unwrap(), OnMissing::Error);
        assert!(OnMissing::from_str("unknown").is_err());
    }
}
