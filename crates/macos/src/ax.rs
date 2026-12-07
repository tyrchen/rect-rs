//! Safe wrappers around macOS Accessibility (`AXUIElement`, `AXValue`, trust checks)
//! and the RAII [`EnhancedUiGuard`] that prevents Chrome/Electron/Firefox window-move glitches.

use std::{
    ffi::c_void,
    ptr::{self, NonNull},
};

use objc2_application_services::{
    AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGSize,
};
use rect_rs_core::{
    error::{RectError, Result},
    model::Rect,
};
use tracing::debug;

/// Default per-IPC AX messaging timeout in seconds so a hung app cannot freeze `rect-rs`.
const AX_MESSAGING_TIMEOUT_SECS: f32 = 1.0;

// Private read-only symbol in ApplicationServices used by Rectangle, AeroSpace, and AltTab
// to correlate an `AXUIElement` window with its `CGWindowID` without requiring SIP disabled.
unsafe extern "C" {
    fn _AXUIElementGetWindow(element: &AXUIElement, window_id: *mut u32) -> i32;
}

/// Check whether the current process has macOS Accessibility trust.
///
/// When `prompt` is `true`, macOS displays the system Accessibility authorization prompt if
/// untrusted.
#[must_use]
pub fn is_process_trusted(prompt: bool) -> bool {
    if !prompt {
        // SAFETY: `AXIsProcessTrusted` takes no pointers and is thread-safe to query.
        return unsafe { AXIsProcessTrusted() };
    }

    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let val = CFBoolean::new(true);
    let keys = [(&*key as *const CFString).cast::<c_void>()];
    let vals = [(val as *const CFBoolean).cast::<c_void>()];

    // SAFETY: `keys` and `vals` are valid parallel arrays of retained CFType pointers of length 1,
    // and standard CoreFoundation type callbacks are used.
    let dict = unsafe {
        CFDictionary::new(
            None,
            keys.as_ptr().cast_mut(),
            vals.as_ptr().cast_mut(),
            1,
            &objc2_core_foundation::kCFTypeDictionaryKeyCallBacks,
            &objc2_core_foundation::kCFTypeDictionaryValueCallBacks,
        )
    };

    // SAFETY: `dict` is either a valid `CFDictionary` reference or `None`.
    unsafe { AXIsProcessTrustedWithOptions(dict.as_deref()) }
}

/// Create an `AXUIElement` representing an application by `pid`, with a bounded IPC timeout.
#[must_use]
pub fn application_element(pid: i32) -> CFRetained<AXUIElement> {
    // SAFETY: `AXUIElementCreateApplication` accepts any `pid_t` and returns a newly retained
    // element.
    let app = unsafe { AXUIElement::new_application(pid) };
    // SAFETY: Setting a positive messaging timeout on a valid `AXUIElement` is memory-safe.
    unsafe {
        let _ = app.set_messaging_timeout(AX_MESSAGING_TIMEOUT_SECS);
    }
    app
}

/// Query the `CGWindowID` of an `AXUIElement` window via `_AXUIElementGetWindow`.
/// Returns `None` if the private symbol returns an error or zero ID.
#[must_use]
pub fn window_id_for_element(element: &AXUIElement) -> Option<u32> {
    let mut wid: u32 = 0;
    // SAFETY: `element` is a valid `AXUIElement` reference and `wid` is a valid aligned `u32`
    // out-pointer.
    let err = unsafe { _AXUIElementGetWindow(element, &mut wid) };
    if err == 0 && wid != 0 {
        Some(wid)
    } else {
        None
    }
}

/// Copy an arbitrary Accessibility attribute value as an owned [`CFRetained<CFType>`].
#[must_use]
pub fn copy_attribute(element: &AXUIElement, attr: &str) -> Option<CFRetained<CFType>> {
    let cf_attr = CFString::from_str(attr);
    let mut raw: *const CFType = ptr::null();
    let raw_ptr = NonNull::from(&mut raw);
    // SAFETY: `element` and `cf_attr` are valid references; `raw_ptr` points to a stack slot.
    let err = unsafe { element.copy_attribute_value(&cf_attr, raw_ptr) };
    if err != AXError::Success {
        return None;
    }
    let non_null = NonNull::new(raw.cast_mut())?;
    // SAFETY: `AXUIElementCopyAttributeValue` follows the Create/Copy Rule and returns an owned +1
    // CFType.
    Some(unsafe { CFRetained::from_raw(non_null) })
}

/// Read a `String` attribute from an `AXUIElement`.
#[must_use]
pub fn get_string_attr(element: &AXUIElement, attr: &str) -> Option<String> {
    let val = copy_attribute(element, attr)?;
    let cf_str = val.downcast::<CFString>().ok()?;
    Some(cf_str.to_string())
}

/// Read a `bool` attribute from an `AXUIElement`.
#[must_use]
pub fn get_bool_attr(element: &AXUIElement, attr: &str) -> Option<bool> {
    let val = copy_attribute(element, attr)?;
    let cf_bool = val.downcast::<CFBoolean>().ok()?;
    Some(cf_bool.value())
}

/// Read an `AXUIElement` array attribute (such as `AXWindows`).
#[must_use]
pub fn get_element_array_attr(element: &AXUIElement, attr: &str) -> Vec<CFRetained<AXUIElement>> {
    let Some(val) = copy_attribute(element, attr) else {
        return Vec::new();
    };
    let Ok(array) = val.downcast::<CFArray>() else {
        return Vec::new();
    };

    let count = array.count();
    let mut out = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    for i in 0..count {
        // SAFETY: `0 <= i < count`; `value_at_index` returns a borrowed element pointer inside
        // `array`.
        let ptr = unsafe { array.value_at_index(i) };
        if ptr.is_null() {
            continue;
        }
        let cf_type_ptr = ptr.cast::<CFType>();
        // SAFETY: Every element in a `CFArray` is a valid `CFType`; we retain it via
        // `CFRetained::retain` before downcasting to `AXUIElement`.
        let retained =
            unsafe { CFRetained::retain(NonNull::new_unchecked(cf_type_ptr.cast_mut())) };
        if let Ok(elem) = retained.downcast::<AXUIElement>() {
            out.push(elem);
        }
    }
    out
}

/// Read a single `AXUIElement` attribute (such as `AXFocusedWindow`).
#[must_use]
pub fn get_element_attr(element: &AXUIElement, attr: &str) -> Option<CFRetained<AXUIElement>> {
    let val = copy_attribute(element, attr)?;
    val.downcast::<AXUIElement>().ok()
}

/// Read a `CGPoint` (`AXPosition`) from an `AXUIElement`.
#[must_use]
pub fn get_position(element: &AXUIElement) -> Option<CGPoint> {
    let val = copy_attribute(element, "AXPosition")?;
    let ax_val = val.downcast::<AXValue>().ok()?;
    let mut pt = CGPoint::ZERO;
    let pt_ptr = NonNull::from(&mut pt).cast::<c_void>();
    // SAFETY: `pt_ptr` points to a valid `CGPoint` matching `AXValueType::CGPoint`.
    let ok = unsafe { ax_val.value(AXValueType::CGPoint, pt_ptr) };
    ok.then_some(pt)
}

/// Read a `CGSize` (`AXSize`) from an `AXUIElement`.
#[must_use]
pub fn get_size(element: &AXUIElement) -> Option<CGSize> {
    let val = copy_attribute(element, "AXSize")?;
    let ax_val = val.downcast::<AXValue>().ok()?;
    let mut sz = CGSize::ZERO;
    let sz_ptr = NonNull::from(&mut sz).cast::<c_void>();
    // SAFETY: `sz_ptr` points to a valid `CGSize` matching `AXValueType::CGSize`.
    let ok = unsafe { ax_val.value(AXValueType::CGSize, sz_ptr) };
    ok.then_some(sz)
}

/// Read both `AXPosition` and `AXSize` as a unified AX-coordinate [`Rect`].
#[must_use]
pub fn get_frame(element: &AXUIElement) -> Option<Rect> {
    let pos = get_position(element)?;
    let size = get_size(element)?;
    Some(Rect::new(pos.x, pos.y, size.width, size.height))
}

/// Write `AXPosition` to an `AXUIElement`.
pub fn set_position(element: &AXUIElement, x: f64, y: f64) -> Result<()> {
    let mut pt = CGPoint::new(x, y);
    let pt_ptr = NonNull::from(&mut pt).cast::<c_void>();
    // SAFETY: `pt_ptr` points to a valid `CGPoint` for `AXValueType::CGPoint`.
    let ax_val = unsafe { AXValue::new(AXValueType::CGPoint, pt_ptr) }
        .ok_or_else(|| RectError::Platform("failed to allocate AXValue for CGPoint".to_owned()))?;
    let attr = CFString::from_static_str("AXPosition");
    // SAFETY: `ax_val` is a valid `AXValue` (`CFType` subtype) matching `AXPosition`.
    let err = unsafe { element.set_attribute_value(&attr, ax_val.as_ref()) };
    if err == AXError::Success {
        Ok(())
    } else {
        Err(RectError::Platform(format!(
            "AXUIElementSetAttributeValue(AXPosition) failed with AXError({:?})",
            err.0
        )))
    }
}

/// Write `AXSize` to an `AXUIElement`.
pub fn set_size(element: &AXUIElement, width: f64, height: f64) -> Result<()> {
    let mut sz = CGSize::new(width, height);
    let sz_ptr = NonNull::from(&mut sz).cast::<c_void>();
    // SAFETY: `sz_ptr` points to a valid `CGSize` for `AXValueType::CGSize`.
    let ax_val = unsafe { AXValue::new(AXValueType::CGSize, sz_ptr) }
        .ok_or_else(|| RectError::Platform("failed to allocate AXValue for CGSize".to_owned()))?;
    let attr = CFString::from_static_str("AXSize");
    // SAFETY: `ax_val` is a valid `AXValue` (`CFType` subtype) matching `AXSize`.
    let err = unsafe { element.set_attribute_value(&attr, ax_val.as_ref()) };
    if err == AXError::Success {
        Ok(())
    } else {
        Err(RectError::Platform(format!(
            "AXUIElementSetAttributeValue(AXSize) failed with AXError({:?})",
            err.0
        )))
    }
}

/// Write a boolean Accessibility attribute (such as `AXMinimized` or `AXEnhancedUserInterface`).
pub fn set_bool_attr(element: &AXUIElement, attr: &str, value: bool) -> Result<()> {
    let cf_attr = CFString::from_str(attr);
    let cf_val = CFBoolean::new(value);
    // SAFETY: `cf_val` is a valid `CFBoolean` (`CFType` subtype).
    let err = unsafe { element.set_attribute_value(&cf_attr, cf_val.as_ref()) };
    if err == AXError::Success {
        Ok(())
    } else {
        Err(RectError::Platform(format!(
            "AXUIElementSetAttributeValue({attr}) failed with AXError({:?})",
            err.0
        )))
    }
}

/// Perform an Accessibility action (such as `AXRaise`) on an `AXUIElement`.
pub fn perform_action(element: &AXUIElement, action: &str) -> Result<()> {
    let cf_action = CFString::from_str(action);
    // SAFETY: `element` and `cf_action` are valid references.
    let err = unsafe { element.perform_action(&cf_action) };
    if err == AXError::Success {
        Ok(())
    } else {
        Err(RectError::Platform(format!(
            "AXUIElementPerformAction({action}) failed with AXError({:?})",
            err.0
        )))
    }
}

/// RAII guard temporarily disabling `AXEnhancedUserInterface` on an application during window
/// moves.
///
/// Chrome, Electron, and Firefox animate or snap back window frames when `AXEnhancedUserInterface`
/// is enabled. This guard disables it before moving and unconditionally restores it on [`Drop`],
/// while respecting VoiceOver and Switch Control (never toggling when assistive tech is active).
#[derive(Debug)]
pub struct EnhancedUiGuard {
    app: CFRetained<AXUIElement>,
    restore: bool,
}

impl EnhancedUiGuard {
    /// Acquire the guard for `app`. Skips toggling when `skip_for_assistive_tech` is `true`
    /// or when `AXEnhancedUserInterface` is not currently enabled on the application.
    #[must_use]
    pub fn acquire(app: CFRetained<AXUIElement>, skip_for_assistive_tech: bool) -> Self {
        if skip_for_assistive_tech {
            return Self {
                app,
                restore: false,
            };
        }

        let was_enabled = get_bool_attr(&app, "AXEnhancedUserInterface").unwrap_or(false);
        if was_enabled {
            match set_bool_attr(&app, "AXEnhancedUserInterface", false) {
                Ok(()) => {
                    debug!("temporarily disabled AXEnhancedUserInterface for window move");
                    return Self { app, restore: true };
                }
                Err(err) => {
                    debug!(error = %err, "could not disable AXEnhancedUserInterface; continuing");
                }
            }
        }

        Self {
            app,
            restore: false,
        }
    }
}

impl Drop for EnhancedUiGuard {
    fn drop(&mut self) {
        if self.restore {
            if let Err(err) = set_bool_attr(&self.app, "AXEnhancedUserInterface", true) {
                debug!(error = %err, "failed to restore AXEnhancedUserInterface on drop");
            } else {
                debug!("restored AXEnhancedUserInterface");
            }
        }
    }
}
