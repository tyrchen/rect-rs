//! Isolated macOS Accessibility, CoreGraphics, and AppKit platform adapter for `rect-rs`.
//!
//! All `unsafe` FFI calls are confined to this crate behind safe, RAII-managed abstractions.
//! Non-macOS targets compile with a stub implementation returning [`RectError::Platform`]
//! so workspace checks and pure-Rust tests run on Linux CI as well as macOS.

#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
mod mover;
#[cfg(target_os = "macos")]
mod screen;
#[cfg(target_os = "macos")]
mod window;

use std::future::Future;

use rect_rs_core::{
    error::Result,
    model::{MoveResult, Rect, ScreenInfo, WindowInfo},
    platform::{Platform, PlatformStatus},
};

/// Concrete macOS [`Platform`] implementation backed by AppKit, CoreGraphics, and Accessibility.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacosPlatform;

impl MacosPlatform {
    /// Construct a new [`MacosPlatform`] adapter.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[cfg(target_os = "macos")]
impl Platform for MacosPlatform {
    fn check_accessibility(&self, prompt: bool) -> Result<PlatformStatus> {
        let trusted = ax::is_process_trusted(prompt);
        let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
        let voice_over_enabled = workspace.isVoiceOverEnabled();
        let switch_control_enabled = workspace.isSwitchControlEnabled();

        let host_app = std::env::var("TERM_PROGRAM")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                workspace
                    .frontmostApplication()
                    .and_then(|a| a.localizedName())
                    .map(|s| s.to_string())
            });

        let mut hints = Vec::new();
        if !trusted {
            let target = host_app.as_deref().unwrap_or("your terminal application");
            hints.push(format!(
                "Open System Settings -> Privacy & Security -> Accessibility and enable \
                 `{target}`."
            ));
            hints.push(
                "Tip: re-run `rect-rs doctor --prompt` to trigger the macOS authorization dialog."
                    .to_owned(),
            );
        }
        if voice_over_enabled || switch_control_enabled {
            hints.push(
                "VoiceOver or Switch Control is enabled; AXEnhancedUserInterface toggle is \
                 automatically skipped."
                    .to_owned(),
            );
        }

        Ok(PlatformStatus {
            accessibility_trusted: trusted,
            host_app,
            voice_over_enabled,
            switch_control_enabled,
            hints,
        })
    }

    fn list_screens(&self) -> Result<Vec<ScreenInfo>> {
        screen::list_screens()
    }

    fn cursor_position(&self) -> Result<Option<(f64, f64)>> {
        screen::cursor_position()
    }

    fn list_windows(&self, include_all: bool) -> Result<Vec<WindowInfo>> {
        if !ax::is_process_trusted(false) {
            return Err(rect_rs_core::error::RectError::PermissionDenied(
                "grant Accessibility permission to your terminal app (run `rect-rs doctor \
                 --prompt`)"
                    .to_owned(),
            ));
        }
        let screens = screen::list_screens()?;
        window::list_windows(&screens, include_all)
    }

    fn apply_window_frame(
        &self,
        window_info: &WindowInfo,
        target: Rect,
        visible_frame: Rect,
        raise: bool,
    ) -> Result<MoveResult> {
        if !ax::is_process_trusted(false) {
            return Err(rect_rs_core::error::RectError::PermissionDenied(
                "grant Accessibility permission to your terminal app (run `rect-rs doctor \
                 --prompt`)"
                    .to_owned(),
            ));
        }
        let screens = screen::list_screens()?;
        mover::move_window(window_info, target, visible_frame, &screens, raise)
    }

    fn launch_app(&self, candidates: &[String]) -> impl Future<Output = Result<()>> + Send {
        let owned: Vec<String> = candidates.to_vec();
        async move {
            use std::time::Duration;

            use tokio::{process::Command, time::timeout};

            for cand in &owned {
                let flag = if cand.contains('.') { "-b" } else { "-a" };
                let output = timeout(
                    Duration::from_secs(5),
                    Command::new("/usr/bin/open")
                        .arg("-g")
                        .arg(flag)
                        .arg(cand)
                        .output(),
                )
                .await;

                if let Ok(Ok(res)) = output
                    && res.status.success()
                {
                    return Ok(());
                }
            }

            Err(rect_rs_core::error::RectError::Platform(format!(
                "could not launch any candidate application: {}",
                owned.join(", ")
            )))
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl Platform for MacosPlatform {
    fn check_accessibility(&self, _prompt: bool) -> Result<PlatformStatus> {
        Err(rect_rs_core::error::RectError::Platform(
            "rect-rs macOS platform adapter is only supported on macOS".to_owned(),
        ))
    }

    fn list_screens(&self) -> Result<Vec<ScreenInfo>> {
        Err(rect_rs_core::error::RectError::Platform(
            "rect-rs macOS platform adapter is only supported on macOS".to_owned(),
        ))
    }

    fn cursor_position(&self) -> Result<Option<(f64, f64)>> {
        Err(rect_rs_core::error::RectError::Platform(
            "rect-rs macOS platform adapter is only supported on macOS".to_owned(),
        ))
    }

    fn list_windows(&self, _include_all: bool) -> Result<Vec<WindowInfo>> {
        Err(rect_rs_core::error::RectError::Platform(
            "rect-rs macOS platform adapter is only supported on macOS".to_owned(),
        ))
    }

    fn apply_window_frame(
        &self,
        _window: &WindowInfo,
        _target: Rect,
        _visible_frame: Rect,
        _raise: bool,
    ) -> Result<MoveResult> {
        Err(rect_rs_core::error::RectError::Platform(
            "rect-rs macOS platform adapter is only supported on macOS".to_owned(),
        ))
    }

    fn launch_app(&self, _candidates: &[String]) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Err(rect_rs_core::error::RectError::Platform(
            "rect-rs macOS platform adapter is only supported on macOS".to_owned(),
        )))
    }
}
