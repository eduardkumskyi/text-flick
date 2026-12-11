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
