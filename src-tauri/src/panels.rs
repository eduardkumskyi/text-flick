//! Floating windows (menu-bar popover, preview card).
//!
//! On macOS they become non-activating panels (NSPanel), like Spotlight or Raycast:
//! - they appear on every Space, including over full-screen apps;
//! - they take keyboard focus without activating Text Flick, so the app you were
//!   typing in (Slack, a full-screen editor…) stays active and gets the paste.
//!
//! Elsewhere they are normal always-on-top windows.

// The tauri_nspanel event macro requires an explicit `-> ()`.
#![allow(clippy::unused_unit)]

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Runtime, WebviewWindow};

/// True once the windows were converted to panels (macOS).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
static ACTIVE: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
tauri_nspanel::tauri_panel! {
    panel!(FlickPanel {
        config: {
            can_become_key_window: true,
            is_floating_panel: true
        }
    })

    panel_event!(FlickPanelEvents {
        window_did_resign_key(notification: &NSNotification) -> ()
    })
}

/// The panel plugin on macOS; a no-op plugin elsewhere.
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    #[cfg(target_os = "macos")]
    return tauri_nspanel::init();
    #[cfg(not(target_os = "macos"))]
    return tauri::plugin::Builder::new("text-flick-panels").build();
}

/// Are the floating windows macOS panels? (Then Text Flick never becomes the
/// active app when they show, and there is no focus to hand back.)
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Convert `w` into a panel. `on_blur` runs when the panel loses keyboard focus.
/// Returns false if panels aren't available (non-macOS or conversion failed);
/// the caller should then handle blur through normal window events.
pub fn setup(w: &WebviewWindow, on_blur: impl Fn() + Send + Sync + 'static) -> bool {
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::{CollectionBehavior, PanelLevel, WebviewWindowExt};
        let panel = match w.to_panel::<FlickPanel>() {
            Ok(p) => p,
            Err(e) => {
                log::warn!("Could not create panel '{}': {e}", w.label());
                return false;
            }
        };
        panel.set_level(PanelLevel::Status.value());
        panel.set_collection_behavior(
            CollectionBehavior::new()
                .can_join_all_spaces()
                .full_screen_auxiliary()
                .ignores_cycle()
                .into(),
        );
        if let Err(e) = panel.add_style_mask(objc2_app_kit::NSWindowStyleMask::NonactivatingPanel) {
            log::warn!("Could not make panel '{}' non-activating: {e:?}", w.label());
        }
        let handler = FlickPanelEvents::new();
        handler.window_did_resign_key(move |_| on_blur());
        panel.set_event_handler(Some(handler.as_ref()));
        // AppKit keeps only a weak reference to a window delegate: keep it alive
        // for the lifetime of the app (two small objects).
        std::mem::forget(handler);
        ACTIVE.store(true, Ordering::SeqCst);
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (w, on_blur);
        false
    }
}

/// Show a floating window WITHOUT taking keyboard focus (the highlight overlay).
pub fn show_passive<R: Runtime>(app: &AppHandle<R>, w: &WebviewWindow<R>) {
    #[cfg(target_os = "macos")]
    if active() {
        // AppKit window calls must run on the main thread (we may be on a worker).
        let (handle, label) = (app.clone(), w.label().to_string());
        let _ = app.run_on_main_thread(move || {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = handle.get_webview_panel(&label) {
                panel.order_front_regardless();
            }
        });
        return;
    }
    let _ = app;
    let _ = w.show();
}

/// Show a floating window and give it keyboard focus.
pub fn show<R: Runtime>(app: &AppHandle<R>, w: &WebviewWindow<R>) {
    #[cfg(target_os = "macos")]
    if active() {
        // AppKit window calls must run on the main thread (we may be on a worker).
        let (handle, label) = (app.clone(), w.label().to_string());
        let _ = app.run_on_main_thread(move || {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = handle.get_webview_panel(&label) {
                panel.show_and_make_key();
            }
        });
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = app.show();
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    let _ = w.show();
    let _ = w.set_focus();
}
