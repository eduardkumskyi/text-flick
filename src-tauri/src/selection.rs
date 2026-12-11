//! Where is the selected text on screen? Used to draw the "working" shimmer and
//! the result badge right on top of the selection.
//!
//! macOS: asks the Accessibility API for the focused element's selected-text bounds.
//! Other systems (or apps that don't expose it): returns None and the caller falls
//! back to the mouse position.

/// Screen rectangle in points, top-left origin: (x, y, width, height).
pub type Rect = (f64, f64, f64, f64);

#[cfg(target_os = "macos")]
pub fn bounds() -> Option<Rect> {
    mac::selection_bounds()
}

#[cfg(not(target_os = "macos"))]
pub fn bounds() -> Option<Rect> {
    None
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Rect;
    use core_foundation::base::{CFRelease, CFTypeRef, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::string::{CFString, CFStringRef};
    use std::ffi::c_void;

    type AXUIElementRef = *const c_void;
    type AXError = i32;
    const AX_SUCCESS: AXError = 0;
    const AX_VALUE_CGRECT: u32 = 3; // kAXValueTypeCGRect

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct CGRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            el: AXUIElementRef,
            attr: CFStringRef,
            value: *mut CFTypeRef,
        ) -> AXError;
        fn AXUIElementCopyParameterizedAttributeValue(
            el: AXUIElementRef,
            attr: CFStringRef,
            param: CFTypeRef,
            value: *mut CFTypeRef,
        ) -> AXError;
        fn AXUIElementSetAttributeValue(
            el: AXUIElementRef,
            attr: CFStringRef,
            value: CFTypeRef,
        ) -> AXError;
        fn AXUIElementSetMessagingTimeout(el: AXUIElementRef, seconds: f32) -> AXError;
        fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> bool;
    }

    /// A CF object we own and must release.
    struct Owned(CFTypeRef);
    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    unsafe fn copy_attr(el: CFTypeRef, name: &str) -> Option<Owned> {
        let mut out: CFTypeRef = std::ptr::null();
        let key = CFString::new(name);
        let err = AXUIElementCopyAttributeValue(el, key.as_concrete_TypeRef(), &mut out);
        (err == AX_SUCCESS && !out.is_null()).then_some(Owned(out))
    }

    /// Ask `el` for a rectangle-valued parameterized attribute.
    unsafe fn param_rect(el: CFTypeRef, name: &str, param: CFTypeRef) -> Option<CGRect> {
        let mut out: CFTypeRef = std::ptr::null();
        let key = CFString::new(name);
        let err = AXUIElementCopyParameterizedAttributeValue(
            el,
            key.as_concrete_TypeRef(),
            param,
            &mut out,
        );
        if err != AX_SUCCESS || out.is_null() {
            return None;
        }
        let value = Owned(out);
        let mut r = CGRect::default();
        AXValueGetValue(
            value.0,
            AX_VALUE_CGRECT,
            &mut r as *mut CGRect as *mut c_void,
        )
        .then_some(r)
    }

    /// Returns None for empty selections, carets and nonsense rectangles
    /// (some apps report 0×0 or the whole window).
    pub fn selection_bounds() -> Option<Rect> {
        unsafe {
            let system = Owned(AXUIElementCreateSystemWide());
            // Never let a slow app freeze us.
            AXUIElementSetMessagingTimeout(system.0, 0.25);
            let app = copy_attr(system.0, "AXFocusedApplication")?;

            // Chromium/Electron apps (Slack, Discord, VS Code, Chrome…) only build their
            // accessibility tree when asked. This is the documented switch for that.
            let key = CFString::new("AXManualAccessibility");
            AXUIElementSetAttributeValue(
                app.0,
                key.as_concrete_TypeRef(),
                CFBoolean::true_value().as_CFTypeRef(),
            );

            let valid = |r: &CGRect| r.w > 2.0 && r.h > 4.0 && r.h < 600.0;
            let read = || -> Option<CGRect> {
                let el = copy_attr(app.0, "AXFocusedUIElement")?;
                // 1. Standard: bounds of the selected character range (native Cocoa apps).
                if let Some(range) = copy_attr(el.0, "AXSelectedTextRange") {
                    if let Some(r) = param_rect(el.0, "AXBoundsForRange", range.0) {
                        if valid(&r) {
                            return Some(r);
                        }
                    }
                }
                // 2. Chromium/Electron (Slack, Chrome, VS Code…) return junk for (1) but
                //    answer correctly through "text markers".
                let marker = copy_attr(el.0, "AXSelectedTextMarkerRange")?;
                param_rect(el.0, "AXBoundsForTextMarkerRange", marker.0).filter(valid)
            };

            // The first query after enabling accessibility can fail; retry once.
            let r = read().or_else(|| {
                std::thread::sleep(std::time::Duration::from_millis(60));
                read()
            })?;
            Some((r.x, r.y, r.w, r.h))
        }
    }
}
