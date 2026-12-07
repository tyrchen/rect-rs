//! Display enumeration via `NSScreen` and AppKit-to-AX coordinate flipping.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_foundation::{NSNumber, NSString};
use rect_rs_core::{
    error::{RectError, Result},
    model::{Rect, ScreenInfo},
};

/// Convert an AppKit rectangle (origin at primary screen bottom-left, `+Y` upward)
/// into unified AX/CG global coordinates (origin at primary screen top-left, `+Y` downward).
#[must_use]
pub fn appkit_rect_to_ax(x: f64, y: f64, width: f64, height: f64, primary_height: f64) -> Rect {
    let ax_y = primary_height - (y + height);
    Rect::new(x, ax_y, width, height)
}

/// Convert an AppKit point `(x, y)` to AX top-left coordinates.
#[must_use]
pub fn appkit_point_to_ax(x: f64, y: f64, primary_height: f64) -> (f64, f64) {
    (x, primary_height - y)
}

/// Enumerate all connected macOS displays in unified AX coordinates.
pub fn list_screens() -> Result<Vec<ScreenInfo>> {
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        RectError::Platform("NSScreen enumeration must run on the macOS main thread".to_owned())
    })?;

    let ns_screens = NSScreen::screens(mtm);
    let count = ns_screens.count();
    if count == 0 {
        return Ok(Vec::new());
    }

    // Per AppKit docs, `NSScreen.screens[0]` is always the primary screen whose origin is `(0, 0)`.
    let primary_height = ns_screens.objectAtIndex(0).frame().size.height;
    let screen_number_key = NSString::from_str("NSScreenNumber");

    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let screen = ns_screens.objectAtIndex(idx);
        let raw_frame = screen.frame();
        let raw_visible = screen.visibleFrame();
        let frame = appkit_rect_to_ax(
            raw_frame.origin.x,
            raw_frame.origin.y,
            raw_frame.size.width,
            raw_frame.size.height,
            primary_height,
        );
        let visible_frame = appkit_rect_to_ax(
            raw_visible.origin.x,
            raw_visible.origin.y,
            raw_visible.size.width,
            raw_visible.size.height,
            primary_height,
        );

        let name = screen.localizedName().to_string();

        let desc = screen.deviceDescription();
        let display_id = desc
            .objectForKey(&*screen_number_key)
            .and_then(|obj| obj.downcast::<NSNumber>().ok())
            .map_or(idx as u32 + 1, |num| num.unsignedIntValue());

        out.push(ScreenInfo {
            index: idx + 1,
            display_id,
            name,
            is_main: idx == 0,
            frame,
            visible_frame,
        });
    }

    Ok(out)
}

/// Query current mouse cursor coordinates in unified AX top-left coordinates.
pub fn cursor_position() -> Result<Option<(f64, f64)>> {
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        RectError::Platform("cursor query must run on the macOS main thread".to_owned())
    })?;
    let ns_screens = NSScreen::screens(mtm);
    if ns_screens.count() == 0 {
        return Ok(None);
    }
    let primary_height = ns_screens.objectAtIndex(0).frame().size.height;
    let loc = NSEvent::mouseLocation();
    Ok(Some(appkit_point_to_ax(loc.x, loc.y, primary_height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_flip_appkit_rects_for_main_and_stacked_secondary_displays() {
        // Primary display 1920x1080 with 25pt menu bar at top and 70pt dock at bottom
        // AppKit visibleFrame = (0, 70, 1920, 985)
        let vis = appkit_rect_to_ax(0.0, 70.0, 1920.0, 985.0, 1080.0);
        assert_eq!(vis, Rect::new(0.0, 25.0, 1920.0, 985.0));

        // Secondary display stacked directly above primary: AppKit frame = (0, 1080, 2560, 1440)
        // AX frame should be (0, -1440, 2560, 1440)
        let above = appkit_rect_to_ax(0.0, 1080.0, 2560.0, 1440.0, 1080.0);
        assert_eq!(above, Rect::new(0.0, -1440.0, 2560.0, 1440.0));
    }
}
