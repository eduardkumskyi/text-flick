//! Simulated Copy / Paste key presses and clipboard helpers.

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use tauri::AppHandle;

#[derive(Clone, Copy)]
pub enum Action {
    Copy,
    Paste,
}

/// The C / V key, by physical position, so it also works with
/// non-Latin keyboard layouts (e.g. Ukrainian, Russian).
fn letter(action: Action) -> Key {
    #[cfg(target_os = "macos")]
    return Key::Other(match action {
        Action::Copy => 8,  // kVK_ANSI_C
        Action::Paste => 9, // kVK_ANSI_V
    });
    #[cfg(target_os = "windows")]
    return Key::Other(match action {
        Action::Copy => 0x43,  // VK_C
        Action::Paste => 0x56, // VK_V
    });
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return Key::Unicode(match action {
        Action::Copy => 'c',
        Action::Paste => 'v',
    });
}

fn press(action: Action) -> Result<(), String> {
    let mut e = Enigo::new(&Settings::default()).map_err(|e| {
        format!("Can't simulate keys (on macOS allow Text Flick in Privacy & Security → Accessibility): {e}")
    })?;
    // The user may still be holding the hotkey modifiers. Release them,
    // otherwise Ctrl+C turns into Ctrl+Shift+C.
    for k in [Key::Shift, Key::Control, Key::Alt, Key::Meta] {
        let _ = e.key(k, Direction::Release);
    }
    let modifier = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    e.key(modifier, Direction::Press)
        .map_err(|e| e.to_string())?;
    let r = e
        .key(letter(action), Direction::Click)
        .map_err(|e| e.to_string());
    let _ = e.key(modifier, Direction::Release);
    r
}

#[cfg(target_os = "macos")]
mod mac_flags {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        /// Modifier keys currently held down on the physical keyboard.
        pub fn CGEventSourceFlagsState(state_id: i32) -> u64;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        /// Is this mouse button (0 = left, 1 = right) currently pressed?
        pub fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
    }
    pub const HID_SYSTEM_STATE: i32 = 1;
    // Shift | Control | Option | Command
    pub const MODIFIERS: u64 = 0x0002_0000 | 0x0004_0000 | 0x0008_0000 | 0x0010_0000;
}

/// Did a window lose focus because the user clicked somewhere else?
/// On macOS we check the mouse button, because macOS also moves focus on its own
/// (e.g. back to a full-screen app after a shortcut), which must not close our panels.
/// Elsewhere, assume yes.
pub fn lost_focus_by_click() -> bool {
    mouse_down()
}

/// Is a mouse button pressed right now? (macOS only; elsewhere always true so
/// normal focus events keep working.)
pub fn mouse_down() -> bool {
    #[cfg(target_os = "macos")]
    unsafe {
        mac_flags::CGEventSourceButtonState(mac_flags::HID_SYSTEM_STATE, 0)
            || mac_flags::CGEventSourceButtonState(mac_flags::HID_SYSTEM_STATE, 1)
    }
    #[cfg(not(target_os = "macos"))]
    true
}

/// Wait until the user has let go of the shortcut's modifier keys. Otherwise the
/// simulated ⌘C is merged with the held keys (e.g. ⌃⇧⌘C) and apps like Slack ignore it.
/// Returns how long it waited.
pub async fn wait_modifiers_released() -> std::time::Duration {
    let start = std::time::Instant::now();
    #[cfg(target_os = "macos")]
    {
        while start.elapsed() < std::time::Duration::from_millis(1500) {
            let held = unsafe { mac_flags::CGEventSourceFlagsState(mac_flags::HID_SYSTEM_STATE) }
                & mac_flags::MODIFIERS;
            if held == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        // Small settle time so the key-up reaches the focused app first.
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    #[cfg(not(target_os = "macos"))]
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    start.elapsed()
}

/// Send Cmd/Ctrl+C or Cmd/Ctrl+V. On macOS key events must be posted from
/// the main thread, so hop there and wait for the result.
pub async fn send(app: &AppHandle, action: Action) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(press(action));
    })
    .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())?
}

pub fn clip_get() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

pub fn clip_set(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text.to_string()))
        .map_err(|e| format!("Clipboard error: {e}"))
}

/// Put temporary text on the clipboard, marked so clipboard managers / history
/// (Windows clipboard history, macOS clipboard apps, KDE Klipper…) don't keep it.
pub fn clip_set_transient(text: &str) -> Result<(), String> {
    let mut c = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    let set = c.set();
    #[cfg(target_os = "macos")]
    let set = {
        use arboard::SetExtApple;
        set.exclude_from_history()
    };
    #[cfg(target_os = "windows")]
    let set = {
        use arboard::SetExtWindows;
        set.exclude_from_history()
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let set = {
        use arboard::SetExtLinux;
        set.exclude_from_history()
    };
    set.text(text.to_string())
        .map_err(|e| format!("Clipboard error: {e}"))
}

pub fn clip_clear() {
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.clear();
    }
}
