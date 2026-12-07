//! Window enumeration combining `CGWindowListCopyWindowInfo`, `NSWorkspace`, and `AXUIElement`.

use std::{collections::HashMap, ffi::c_void, ptr::NonNull};

use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};
use objc2_core_foundation::{
    CFDictionary, CFNumber, CFNumberType, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowName, kCGWindowNumber,
    kCGWindowOwnerPID,
};
use rect_rs_core::{
    error::Result,
    model::{Rect, ScreenInfo, WindowInfo},
};

use crate::ax;

#[derive(Debug, Clone)]
struct CgWindowEntry {
    window_id: u32,
    pid: i32,
    title: String,
    frame: Rect,
    z_index: usize,
}

/// Enumerate windows on the current Space, combining `CGWindowList` Z-order with `AXUIElement`
/// metadata.
pub fn list_windows(screens: &[ScreenInfo], include_all: bool) -> Result<Vec<WindowInfo>> {
    let cg_entries = collect_cg_windows();
    let mut cg_by_id: HashMap<u32, &CgWindowEntry> = HashMap::with_capacity(cg_entries.len());
    for entry in &cg_entries {
        cg_by_id.insert(entry.window_id, entry);
    }

    let workspace = NSWorkspace::sharedWorkspace();
    let running_apps = workspace.runningApplications();
    let app_count = running_apps.count();

    let mut windows = Vec::new();
    let mut fallback_wid_counter: u32 = 0x8000_0000;

    for i in 0..app_count {
        let app = running_apps.objectAtIndex(i);
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            continue;
        }

        let pid = app.processIdentifier();
        if pid <= 0 {
            continue;
        }

        let app_name = app
            .localizedName()
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("pid:{pid}"));
        let bundle_id = app.bundleIdentifier().map(|s| s.to_string());
        let hidden = app.isHidden();
        let is_active = app.isActive();

        let ax_app = ax::application_element(pid);
        let focused_wid = if is_active {
            ax::get_element_attr(&ax_app, "AXFocusedWindow")
                .and_then(|el| ax::window_id_for_element(&el))
        } else {
            None
        };

        let ax_windows = ax::get_element_array_attr(&ax_app, "AXWindows");
        for ax_win in ax_windows {
            let role = ax::get_string_attr(&ax_win, "AXRole");
            if role.as_deref() != Some("AXWindow") {
                continue;
            }
            let subrole = ax::get_string_attr(&ax_win, "AXSubrole");
            if !include_all && subrole.as_deref() != Some("AXStandardWindow") {
                continue;
            }

            let Some(frame) = ax::get_frame(&ax_win) else {
                continue;
            };
            if frame.width < 1.0 || frame.height < 1.0 {
                continue;
            }

            let title = ax::get_string_attr(&ax_win, "AXTitle").unwrap_or_default();
            let minimized = ax::get_bool_attr(&ax_win, "AXMinimized").unwrap_or(false);

            // Primary correlation: private read-only `_AXUIElementGetWindow`.
            // Fallback: match against CGWindowList by pid + title + closest frame.
            let (window_id, z_index) = if let Some(wid) = ax::window_id_for_element(&ax_win) {
                let z = cg_by_id.get(&wid).map_or(usize::MAX, |e| e.z_index);
                (wid, z)
            } else if let Some(cg) = match_cg_fallback(&cg_entries, pid, &title, frame) {
                (cg.window_id, cg.z_index)
            } else {
                fallback_wid_counter = fallback_wid_counter.saturating_add(1);
                (fallback_wid_counter, usize::MAX)
            };

            let screen_index = assign_screen_index(frame, screens);
            let focused = is_active && focused_wid == Some(window_id);

            windows.push(WindowInfo {
                window_id,
                app_name: app_name.clone(),
                bundle_id: bundle_id.clone(),
                pid,
                title,
                screen_index,
                frame,
                z_index,
                minimized,
                hidden,
                focused,
                subrole,
            });
        }
    }

    // Sort front-to-back by Z-order, then app name and window_id for stable output.
    windows.sort_by(|a, b| {
        a.z_index
            .cmp(&b.z_index)
            .then_with(|| a.app_name.cmp(&b.app_name))
            .then_with(|| a.window_id.cmp(&b.window_id))
    });

    Ok(windows)
}

/// Assign a window to the 1-based screen index with maximum intersection area,
/// falling back to nearest screen center or main screen.
#[must_use]
pub fn assign_screen_index(frame: Rect, screens: &[ScreenInfo]) -> usize {
    if screens.is_empty() {
        return 1;
    }

    let mut best_idx = screens[0].index;
    let mut best_area = -1.0_f64;

    for s in screens {
        let area = frame.intersection_area(s.frame);
        if area > best_area {
            best_area = area;
            best_idx = s.index;
        }
    }

    if best_area > 0.0 {
        return best_idx;
    }

    // Fallback: closest screen center
    let (wx, wy) = frame.center();
    let mut min_dist = f64::INFINITY;
    for s in screens {
        let (sx, sy) = s.frame.center();
        let dist = (wx - sx).hypot(wy - sy);
        if dist < min_dist {
            min_dist = dist;
            best_idx = s.index;
        }
    }
    best_idx
}

fn match_cg_fallback<'a>(
    entries: &'a [CgWindowEntry],
    pid: i32,
    title: &str,
    frame: Rect,
) -> Option<&'a CgWindowEntry> {
    let mut best: Option<(&CgWindowEntry, f64)> = None;
    for entry in entries {
        if entry.pid != pid {
            continue;
        }
        let geom_diff = (entry.frame.x - frame.x).abs()
            + (entry.frame.y - frame.y).abs()
            + (entry.frame.width - frame.width).abs()
            + (entry.frame.height - frame.height).abs();
        let title_penalty = if !title.is_empty() && entry.title == title {
            0.0
        } else {
            50.0
        };
        let score = geom_diff + title_penalty;
        if best.is_none_or(|(_, s)| score < s) {
            best = Some((entry, score));
        }
    }
    best.and_then(|(entry, score)| (score < 200.0).then_some(entry))
}

fn collect_cg_windows() -> Vec<CgWindowEntry> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(array) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return Vec::new();
    };

    let count = array.count();
    let mut out = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    let mut z_counter = 0usize;

    for i in 0..count {
        // SAFETY: `0 <= i < count`; entries of `CGWindowListCopyWindowInfo` are `CFDictionary`
        // refs.
        let raw_ptr = unsafe { array.value_at_index(i) };
        if raw_ptr.is_null() {
            continue;
        }
        // SAFETY: Retain element as `CFType` and downcast safely to `CFDictionary`.
        let retained = unsafe {
            CFRetained::retain(NonNull::new_unchecked(raw_ptr.cast::<CFType>().cast_mut()))
        };
        let Ok(dict) = retained.downcast::<CFDictionary>() else {
            continue;
        };

        // SAFETY: CoreGraphics window dictionary key statics are valid immutable `CFString` refs.
        let (layer_key, num_key, pid_key, name_key, bounds_key) = unsafe {
            (
                kCGWindowLayer,
                kCGWindowNumber,
                kCGWindowOwnerPID,
                kCGWindowName,
                kCGWindowBounds,
            )
        };

        let layer = dict_get_i64(&dict, layer_key).unwrap_or(-1);
        if layer != 0 {
            continue;
        }

        let Some(wid_i64) = dict_get_i64(&dict, num_key) else {
            continue;
        };
        let Ok(window_id) = u32::try_from(wid_i64) else {
            continue;
        };
        let Some(pid_i64) = dict_get_i64(&dict, pid_key) else {
            continue;
        };
        let Ok(pid) = i32::try_from(pid_i64) else {
            continue;
        };
        let title = dict_get_string(&dict, name_key).unwrap_or_default();
        let frame = dict_get_rect(&dict, bounds_key).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));

        out.push(CgWindowEntry {
            window_id,
            pid,
            title,
            frame,
            z_index: z_counter,
        });
        z_counter += 1;
    }

    out
}

fn dict_get_value(dict: &CFDictionary, key: &CFString) -> Option<CFRetained<CFType>> {
    let key_ptr: *const c_void = (key as *const CFString).cast();
    // SAFETY: `dict` is a valid `CFDictionary` and `key_ptr` is a valid `CFString` pointer.
    let val_ptr = unsafe { dict.value(key_ptr) };
    if val_ptr.is_null() {
        return None;
    }
    // SAFETY: Returned pointer is a valid borrowed `CFType`; retain to obtain an owned reference.
    Some(unsafe { CFRetained::retain(NonNull::new_unchecked(val_ptr.cast::<CFType>().cast_mut())) })
}

fn dict_get_i64(dict: &CFDictionary, key: &CFString) -> Option<i64> {
    let val = dict_get_value(dict, key)?;
    let num = val.downcast::<CFNumber>().ok()?;
    let mut out: i64 = 0;
    let out_ptr: *mut c_void = (&mut out as *mut i64).cast();
    // SAFETY: `out_ptr` points to a valid `i64` matching `CFNumberType::SInt64Type`.
    let ok = unsafe { num.value(CFNumberType::SInt64Type, out_ptr) };
    ok.then_some(out)
}

fn dict_get_string(dict: &CFDictionary, key: &CFString) -> Option<String> {
    let val = dict_get_value(dict, key)?;
    let s = val.downcast::<CFString>().ok()?;
    Some(s.to_string())
}

fn dict_get_rect(dict: &CFDictionary, key: &CFString) -> Option<Rect> {
    let val = dict_get_value(dict, key)?;
    let bounds_dict = val.downcast::<CFDictionary>().ok()?;
    let mut cg_rect = CGRect::ZERO;
    // SAFETY: `bounds_dict` is a valid `CFDictionary` and `cg_rect` is a valid out-pointer.
    let ok = unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds_dict), &mut cg_rect) };
    ok.then_some(Rect::new(
        cg_rect.origin.x,
        cg_rect.origin.y,
        cg_rect.size.width,
        cg_rect.size.height,
    ))
}
