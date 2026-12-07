//! Domain error types for `rect-rs-core`.

use thiserror::Error;

/// Convenience `Result` alias using [`RectError`].
pub type Result<T> = std::result::Result<T, RectError>;

/// Errors returned by `rect-rs-core` operations.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RectError {
    /// Accessibility permission has not been granted to the host process.
    #[error("accessibility permission not granted: {0}")]
    PermissionDenied(String),

    /// Target display could not be resolved.
    #[error("screen not found: {0}")]
    ScreenNotFound(String),

    /// Required window could not be matched under the active `on_missing` policy.
    #[error("window not found for selector `{selector}`: {reason}")]
    WindowNotFound {
        /// Original selector text.
        selector: String,
        /// Reason the selector could not be matched.
        reason: String,
    },

    /// Layout specification, CLI argument, or DSL expression is invalid.
    #[error("invalid layout specification: {0}")]
    InvalidSpec(String),

    /// Layout geometry constraints cannot be satisfied (e.g., percent sum > 100%).
    #[error("invalid layout constraints: {0}")]
    InvalidLayout(String),

    /// Invalid regular expression in a window title selector.
    #[error("invalid title regex `{pattern}`: {message}")]
    InvalidRegex {
        /// User-provided regex pattern.
        pattern: String,
        /// Underlying regex error description.
        message: String,
    },

    /// Configuration file could not be read, parsed, or validated.
    #[error("configuration error: {0}")]
    Config(String),

    /// Named preset does not exist in configuration.
    #[error("preset not found: `{0}`")]
    PresetNotFound(String),

    /// Named profile does not exist in configuration.
    #[error("profile not found: `{0}`")]
    ProfileNotFound(String),

    /// Undo history is empty or has fewer entries than requested.
    #[error("undo history error: {0}")]
    History(String),

    /// Launching a missing application timed out before a window appeared.
    #[error("timed out after {timeout_ms}ms waiting for window of `{app}`")]
    LaunchTimeout {
        /// Application selector or name that was launched.
        app: String,
        /// Timeout in milliseconds.
        timeout_ms: u64,
    },

    /// Platform-layer failure (Accessibility, CoreGraphics, AppKit, etc.).
    #[error("platform error: {0}")]
    Platform(String),

    /// Underlying filesystem or serialization I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
