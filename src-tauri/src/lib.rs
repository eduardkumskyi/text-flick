mod keys;
mod llm;
mod panels;
mod secrets;
mod selection;
mod settings;
mod update;

use serde::Serialize;
use settings::{Mode, Settings};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewWindow, WindowEvent, Wry,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_positioner::{Position, WindowExt};
use tokio::sync::oneshot;
use tokio::time::sleep;

const TRAY_ID: &str = "main";
/// Opens the popover without the menu-bar icon (it can hide behind the notch).
pub const OPEN_HOTKEY: &str = "Control+Shift+0";
const OPEN_ID: &str = "__open__";

struct AppState {
    /// Bumped on every highlight change, so an old "fade out" timer can't hide a newer one.
    highlight_gen: AtomicU64,
    /// Current highlight geometry: (mode, width, height).
    highlight_mode: Mutex<(String, f64, f64)>,
    settings: Mutex<Settings>,
    /// Registered hotkey → mode id.
    shortcuts: Mutex<Vec<(Shortcut, String)>>,
    busy: AtomicBool,
    /// Waiting for the user's choice in the preview card.
    decision: Mutex<Option<oneshot::Sender<String>>>,
    /// When the popover was last hidden by losing focus (see toggle_popover).
    popover_hidden_at: Mutex<Option<Instant>>,
    /// When the popover was last opened.
    popover_shown_at: Mutex<Option<Instant>>,
    /// When the preview card was last opened.
    preview_shown_at: Mutex<Option<Instant>>,
}

struct PauseItem(CheckMenuItem<Wry>);

#[derive(Serialize, Clone)]
struct PreviewPayload {
    mode_name: String,
    icon: String,
    original: String,
    fixed: Option<String>,
    error: Option<String>,
    loading: bool,
}

// ---------- main flow: copy → AI → (preview) → paste ----------

async fn run_mode(app: AppHandle, mode_id: String) {
    let state = app.state::<AppState>();
    if state.busy.swap(true, Ordering::SeqCst) {
        return; // one edit at a time
    }
    set_busy_ui(&app, true);
    let result = amend_selection(&app, &mode_id).await;
    set_busy_ui(&app, false);
    state.busy.store(false, Ordering::SeqCst);
    if let Err(e) = result {
        log::warn!("[{mode_id}] {e}");
        highlight_finish(&app, "error", "", "", &e);
    }
}

async fn amend_selection(app: &AppHandle, mode_id: &str) -> Result<(), String> {
    let (settings, mode) = {
        let s = app.state::<AppState>().settings.lock().unwrap().clone();
        let m = s
            .modes
            .iter()
            .find(|m| m.id == mode_id)
            .cloned()
            .ok_or("Unknown mode")?;
        (s, m)
    };
    if !settings.is_configured() {
        open_settings(app.clone());
        return Err("Set up the AI provider in Settings first.".into());
    }
    if !accessibility_granted() {
        open_settings(app.clone());
        return Err(
            "Text Flick needs the Accessibility permission to copy and paste. See Settings → Permissions."
                .into(),
        );
    }

    // 1. Remember the clipboard, then copy the selection.
    // Where the selected text is (for the shimmer); None → badge next to the mouse.
    let rect = selection::bounds();
    let saved = keys::clip_get();
    keys::clip_clear();
    let waited = keys::wait_modifiers_released().await;
    log::info!("[{mode_id}] keys released after {} ms", waited.as_millis());

    // Copy. Electron apps (Slack, Discord…) can be slow to fill the clipboard, so wait
    // up to ~1.5 s and press ⌘C / Ctrl+C a second time if nothing arrived.
    let started = std::time::Instant::now();
    let mut selected = None;
    for attempt in 1..=2 {
        keys::send(app, keys::Action::Copy).await?;
        for _ in 0..15 {
            sleep(Duration::from_millis(50)).await;
            if let Some(t) = keys::clip_get().filter(|t| !t.trim().is_empty()) {
                selected = Some(t);
                break;
            }
        }
        if selected.is_some() {
            break;
        }
        log::info!("[{mode_id}] copy attempt {attempt}: clipboard still empty");
    }
    let Some(selected) = selected else {
        restore(saved);
        return Err("No text selected (the app didn't copy anything).".into());
    };
    log::info!(
        "[{mode_id}] copied {} chars in {} ms (selection position {})",
        selected.chars().count(),
        started.elapsed().as_millis(),
        if rect.is_some() { "known" } else { "unknown" }
    );
    if !settings.preview {
        highlight_start(app, rect);
    }

    // 2. Ask the model (with or without the preview card).
    let (lead, core, trail) = split_whitespace(&selected);
    if core.chars().count() > llm::MAX_INPUT_CHARS {
        restore(saved);
        return Err(format!(
            "The selection is too long. Select up to {} characters.",
            llm::MAX_INPUT_CHARS
        ));
    }
    let result = if settings.preview {
        preview_flow(app, &settings, &mode, core).await
    } else {
        llm::amend(&settings, &mode, core, None).await.map(Some)
    };

    // 3. Paste the result over the selection, then restore the clipboard.
    match result {
        Ok(Some(fixed)) if fixed != core => {
            let replacement = format!("{lead}{fixed}{trail}");
            keys::clip_set_transient(&replacement)?;
            keys::wait_modifiers_released().await;
            let pasted = keys::send(app, keys::Action::Paste).await;
            log::info!("[{mode_id}] pasted {} chars", replacement.chars().count());
            highlight_finish(app, "fixed", core, &fixed, "");
            // Electron apps (Slack…) read the clipboard asynchronously, sometimes well
            // after ⌘V — especially with rich content like link cards. Restoring too early
            // makes them paste the old (or empty) clipboard and wipe the selection.
            sleep(Duration::from_millis(1500)).await;
            // Don't overwrite something the user copied in the meantime, and if the
            // clipboard was empty before, leave the result there instead of clearing it.
            if saved.is_some() && keys::clip_get().as_deref() == Some(replacement.as_str()) {
                restore(saved);
            }
            pasted
        }
        Ok(Some(_)) => {
            restore(saved);
            log::info!("[{mode_id}] no changes needed");
            highlight_finish(app, "same", core, core, "");
            Ok(())
        }
        Ok(None) => {
            restore(saved);
            highlight_hide(app);
            Ok(())
        }
        Err(e) => {
            restore(saved);
            Err(e)
        }
    }
}

/// Show the preview card near the mouse and wait for Replace / Try again / Cancel.
/// Returns the text to paste, or None if cancelled.
async fn preview_flow(
    app: &AppHandle,
    s: &Settings,
    mode: &Mode,
    text: &str,
) -> Result<Option<String>, String> {
    let payload = |fixed: Option<String>, error: Option<String>, loading: bool| PreviewPayload {
        mode_name: mode.name.clone(),
        icon: mode.icon.clone(),
        original: text.to_string(),
        fixed,
        error,
        loading,
    };
    show_preview(app);
    let mut avoid: Option<String> = None;
    loop {
        let _ = app.emit_to("preview", "preview", payload(None, None, true));
        let mut rx = new_decision(app);

        // Any choice while loading (Esc, click away) cancels.
        let res = tokio::select! {
            r = llm::amend(s, mode, text, avoid.as_deref()) => r,
            _ = &mut rx => {
                return_focus(app).await;
                return Ok(None);
            }
        };
        let _ = match &res {
            Ok(f) => app.emit_to("preview", "preview", payload(Some(f.clone()), None, false)),
            Err(e) => app.emit_to("preview", "preview", payload(None, Some(e.clone()), false)),
        };

        match rx.await.unwrap_or_default().as_str() {
            "replace" if res.is_ok() => {
                return_focus(app).await;
                return Ok(res.ok());
            }
            "retry" => avoid = res.ok().or(avoid),
            _ => {
                return_focus(app).await;
                return Ok(None);
            }
        }
    }
}

fn new_decision(app: &AppHandle) -> oneshot::Receiver<String> {
    let (tx, rx) = oneshot::channel();
    *app.state::<AppState>().decision.lock().unwrap() = Some(tx);
    rx
}

fn decide(app: &AppHandle, action: &str) {
    if let Some(tx) = app.state::<AppState>().decision.lock().unwrap().take() {
        let _ = tx.send(action.to_string());
    }
}

/// Hide our windows so the original app gets focus back before pasting.
async fn return_focus(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("preview") {
        let _ = w.hide();
    }
    // With macOS panels the original app never lost activation; otherwise hand it back.
    #[cfg(target_os = "macos")]
    if !panels::active() {
        let _ = app.hide();
    }
    sleep(Duration::from_millis(180)).await;
}

fn restore(saved: Option<String>) {
    match saved {
        Some(t) => {
            let _ = keys::clip_set(&t);
        }
        None => keys::clip_clear(),
    }
}

fn split_whitespace(s: &str) -> (&str, &str, &str) {
    let start = s.len() - s.trim_start().len();
    let end = s.trim_end().len();
    if start >= end {
        return ("", s, "");
    }
    (&s[..start], &s[start..end], &s[end..])
}

// ---------- windows ----------

fn bring_app_forward(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Put the preview card just below the mouse pointer, kept on screen.
fn show_preview(app: &AppHandle) {
    let Some(w) = app.get_webview_window("preview") else {
        return;
    };
    if let Ok(cur) = app.cursor_position() {
        if let Ok(Some(mon)) = app.monitor_from_point(cur.x, cur.y) {
            let scale = mon.scale_factor();
            let (mx, my) = (mon.position().x as f64, mon.position().y as f64);
            let (mw, mh) = (mon.size().width as f64, mon.size().height as f64);
            let (w_px, h_px) = (400.0 * scale, 220.0 * scale);
            let mut x = cur.x - 24.0 * scale;
            let mut y = cur.y + 22.0 * scale;
            x = x.clamp(mx + 8.0 * scale, mx + mw - w_px - 8.0 * scale);
            if y + h_px > my + mh {
                y = cur.y - h_px - 12.0 * scale;
            }
            let _ = w.set_position(PhysicalPosition::new(x, y));
        }
    }
    *app.state::<AppState>().preview_shown_at.lock().unwrap() = Some(Instant::now());
    panels::show(app, &w);
    close_on_outside_click(app, "preview", |app| cancel_preview_on_blur(app, false));
}

fn toggle_popover(app: &AppHandle) {
    let Some(w) = app.get_webview_window("popover") else {
        return;
    };
    let visible = w.is_visible().unwrap_or(false);
    if visible {
        let _ = w.hide();
        return;
    }
    // Clicking the tray icon while open first blurs (hides) the popover;
    // don't immediately re-open it.
    let recently_hidden = app
        .state::<AppState>()
        .popover_hidden_at
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_millis(300));
    if recently_hidden {
        return;
    }
    let pos = if cfg!(target_os = "windows") {
        Position::TrayBottomCenter
    } else if cfg!(target_os = "linux") {
        Position::TopRight // Linux trays don't report their position
    } else {
        Position::TrayCenter
    };
    // Opened by shortcut before the tray icon was ever clicked: no tray position yet.
    if w.as_ref().window().move_window(pos).is_err() {
        let fallback = if cfg!(target_os = "windows") {
            Position::BottomRight
        } else {
            Position::TopRight
        };
        let _ = w.as_ref().window().move_window(fallback);
    }
    keep_on_screen(app, &w);
    let _ = w.emit("popover-opened", ());
    *app.state::<AppState>().popover_shown_at.lock().unwrap() = Some(Instant::now());
    panels::show(app, &w);
    close_on_outside_click(app, "popover", |app| hide_popover_on_blur(app, false));
}

/// Keep a floating window fully on its screen and below the menu bar / notch
/// (in full-screen apps the menu bar is hidden and the tray position is unreliable).
fn keep_on_screen(app: &AppHandle, w: &WebviewWindow) {
    let (Ok(pos), Ok(size)) = (w.outer_position(), w.outer_size()) else {
        log::warn!("keep_on_screen: window has no position yet");
        return;
    };
    let cur = app.cursor_position().ok();
    let (px, py) = cur
        .map(|c| (c.x, c.y))
        .unwrap_or((pos.x as f64, pos.y as f64));
    // The screen under the mouse; fall back to the window's own screen, then the main one.
    let mon = app
        .monitor_from_point(px, py)
        .ok()
        .flatten()
        .or_else(|| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(mon) = mon else {
        log::warn!("keep_on_screen: no monitor found");
        return;
    };
    let scale = mon.scale_factor();
    let (mx, my) = (mon.position().x, mon.position().y);
    let (mw, mh) = (mon.size().width as i32, mon.size().height as i32);
    let margin = (8.0 * scale) as i32;
    let top = my + (40.0 * scale) as i32; // menu bar + notch height
    let x = pos
        .x
        .clamp(mx + margin, mx + mw - size.width as i32 - margin);
    let y = pos.y.clamp(top, my + mh - size.height as i32 - margin);
    log::info!("keep_on_screen: pos=({},{}) size={}x{} mon=({mx},{my} {mw}x{mh}) scale={scale} -> ({x},{y})", pos.x, pos.y, size.width, size.height);
    if (x, y) != (pos.x, pos.y) {
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
}

/// While a floating window is open, close it when the user clicks outside it.
/// Needed because over full-screen apps macOS doesn't always report the focus change.
fn close_on_outside_click(app: &AppHandle, label: &'static str, on_outside: fn(&AppHandle)) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Ignore the click/keys that opened it.
        sleep(Duration::from_millis(300)).await;
        loop {
            sleep(Duration::from_millis(60)).await;
            let Some(w) = app.get_webview_window(label) else {
                return;
            };
            if !w.is_visible().unwrap_or(false) {
                return;
            }
            if !keys::mouse_down() {
                continue;
            }
            let (Ok(pos), Ok(size), Ok(cur)) =
                (w.outer_position(), w.outer_size(), app.cursor_position())
            else {
                continue;
            };
            let inside = cur.x >= pos.x as f64
                && cur.y >= pos.y as f64
                && cur.x <= (pos.x + size.width as i32) as f64
                && cur.y <= (pos.y + size.height as i32) as f64;
            if !inside {
                on_outside(&app);
                return;
            }
        }
    });
}

#[tauri::command]
fn open_settings(app: AppHandle) {
    if let Some(p) = app.get_webview_window("popover") {
        let _ = p.hide();
    }
    if let Some(w) = app.get_webview_window("settings") {
        bring_app_forward(&app);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The popover lost keyboard focus. `guard_early`: without macOS panels, macOS may
/// move focus back to the previous app right after a shortcut opened the window;
/// that isn't the user clicking away, so ignore it for a moment.
fn hide_popover_on_blur(app: &AppHandle, guard_early: bool) {
    let state = app.state::<AppState>();
    let just_opened = state
        .popover_shown_at
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
    // Only a real click elsewhere closes it; other focus changes (the active app
    // re-taking keyboard focus, ⌘Tab…) keep it open. Esc or the shortcut close it too.
    if !keys::lost_focus_by_click() || (guard_early && just_opened) {
        return;
    }
    if let Some(w) = app.get_webview_window("popover") {
        let _ = w.hide();
    }
    *state.popover_hidden_at.lock().unwrap() = Some(Instant::now());
}

/// The preview card lost keyboard focus: treat as Cancel (see hide_popover_on_blur).
fn cancel_preview_on_blur(app: &AppHandle, guard_early: bool) {
    let just_opened = app
        .state::<AppState>()
        .preview_shown_at
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
    if !keys::lost_focus_by_click() || (guard_early && just_opened) {
        return;
    }
    decide(app, "cancel");
}

/// Native glass look: vibrancy on macOS, acrylic on Windows. Linux uses CSS only.
fn apply_glass(w: &WebviewWindow) {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        use tauri::window::{Effect, EffectState, EffectsBuilder};
        #[cfg(target_os = "macos")]
        let fx = EffectsBuilder::new()
            .effect(Effect::Popover)
            .state(EffectState::Active)
            .radius(12.0)
            .build();
        #[cfg(target_os = "windows")]
        let fx = EffectsBuilder::new()
            .effect(Effect::Acrylic)
            .state(EffectState::Active)
            .build();
        let _ = w.set_effects(fx);
        // On Windows 11 a shadow on an undecorated window also gives rounded corners.
        let _ = w.set_shadow(true);
    }
    #[cfg(target_os = "linux")]
    let _ = w;
}

// ---------- misc helpers ----------

// ---------- highlight overlay (shimmer over the selection + result badge) ----------

#[derive(Serialize, Clone)]
struct HighlightPayload {
    state: String,
    /// "text": drawn over the selection; "cursor": badge next to the mouse.
    mode: String,
    w: f64,
    h: f64,
    original: String,
    fixed: String,
    message: String,
}

const BADGE_WIDTH: f64 = 270.0;

/// Show the "working" shimmer over the selection (or a "Fixing…" badge at the mouse).
fn highlight_start(app: &AppHandle, rect: Option<selection::Rect>) {
    let Some(w) = app.get_webview_window("highlight") else {
        return;
    };
    app.state::<AppState>()
        .highlight_gen
        .fetch_add(1, Ordering::SeqCst);
    let pad = 3.0;
    let (mode, x, y, rw, rh) = match rect {
        Some((x, y, rw, rh)) => ("text", x - pad, y - pad, rw + 2.0 * pad, rh + 2.0 * pad),
        None => {
            let (cx, cy) = cursor_logical(app);
            ("cursor", cx + 14.0, cy + 18.0, 0.0, 0.0)
        }
    };
    let (ww, wh) = if mode == "text" {
        (rw + BADGE_WIDTH + 12.0, rh.max(30.0))
    } else {
        (BADGE_WIDTH, 60.0)
    };
    let _ = w.set_size(tauri::LogicalSize::new(ww, wh));
    let _ = w.set_position(tauri::LogicalPosition::new(x, y));
    let _ = app.emit_to(
        "highlight",
        "highlight",
        HighlightPayload {
            state: "working".into(),
            mode: mode.into(),
            w: rw,
            h: rh,
            original: String::new(),
            fixed: String::new(),
            message: String::new(),
        },
    );
    *app.state::<AppState>().highlight_mode.lock().unwrap() = (mode.to_string(), rw, rh);
    panels::show_passive(app, &w);
}

/// Show the result ("fixed" / "same" / "error"), then fade out.
fn highlight_finish(app: &AppHandle, state: &str, original: &str, fixed: &str, message: &str) {
    let Some(w) = app.get_webview_window("highlight") else {
        return;
    };
    if !w.is_visible().unwrap_or(false) {
        highlight_start(app, None); // e.g. an error before anything was copied
    }
    let (mode, rw, rh) = app
        .state::<AppState>()
        .highlight_mode
        .lock()
        .unwrap()
        .clone();
    let _ = app.emit_to(
        "highlight",
        "highlight",
        HighlightPayload {
            state: state.into(),
            mode,
            w: rw,
            h: rh,
            original: original.into(),
            fixed: fixed.into(),
            message: message.into(),
        },
    );
    let gen = app
        .state::<AppState>()
        .highlight_gen
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    let app = app.clone();
    let linger = if state == "error" { 4000 } else { 1600 };
    tauri::async_runtime::spawn(async move {
        sleep(Duration::from_millis(linger)).await;
        let current = || app.state::<AppState>().highlight_gen.load(Ordering::SeqCst) == gen;
        if !current() {
            return;
        }
        let _ = app.emit_to("highlight", "highlight", fade_payload());
        sleep(Duration::from_millis(280)).await;
        if current() {
            if let Some(w) = app.get_webview_window("highlight") {
                let _ = w.hide();
            }
        }
    });
}

fn fade_payload() -> HighlightPayload {
    HighlightPayload {
        state: "fade".into(),
        mode: String::new(),
        w: 0.0,
        h: 0.0,
        original: String::new(),
        fixed: String::new(),
        message: String::new(),
    }
}

fn highlight_hide(app: &AppHandle) {
    app.state::<AppState>()
        .highlight_gen
        .fetch_add(1, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("highlight") {
        let _ = w.hide();
    }
}

/// Mouse position in logical points (what window positions use).
fn cursor_logical(app: &AppHandle) -> (f64, f64) {
    let Ok(c) = app.cursor_position() else {
        return (200.0, 200.0);
    };
    let scale = app
        .monitor_from_point(c.x, c.y)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);
    (c.x / scale, c.y / scale)
}

/// macOS: may we simulate key presses? (Other systems don't need a permission.)
fn accessibility_granted() -> bool {
    #[cfg(target_os = "macos")]
    return macos_accessibility_client::accessibility::application_is_trusted();
    #[cfg(not(target_os = "macos"))]
    return true;
}

fn notify(app: &AppHandle, msg: &str) {
    // Log the error only — never the user's text or the API key.
    log::warn!("{msg}");
    let _ = app
        .notification()
        .builder()
        .title("Text Flick")
        .body(msg)
        .show();
}

fn set_busy_ui(app: &AppHandle, busy: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(if busy {
            "Text Flick — working…"
        } else {
            "Text Flick"
        }));
        #[cfg(target_os = "macos")]
        let _ = tray.set_title(if busy { Some("…") } else { None });
    }
}

/// Register one global hotkey per mode. Returns a message for hotkeys that failed.
fn apply_shortcuts(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut map = Vec::new();
    let mut errors = Vec::new();
    if let Ok(sc) = OPEN_HOTKEY.parse::<Shortcut>() {
        if gs.register(sc).is_ok() {
            map.push((sc, OPEN_ID.to_string()));
        }
    }
    for m in &s.modes {
        let hk = m.hotkey.trim();
        if hk.is_empty() {
            continue;
        }
        match hk.parse::<Shortcut>() {
            Ok(sc) => match gs.register(sc) {
                Ok(()) => map.push((sc, m.id.clone())),
                Err(e) => errors.push(format!("{hk} ({}): {e}", m.name)),
            },
            Err(e) => errors.push(format!("{hk} ({}): {e}", m.name)),
        }
    }
    *app.state::<AppState>().shortcuts.lock().unwrap() = map;
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Some shortcuts didn't work:\n{}",
            errors.join("\n")
        ))
    }
}

fn store_settings(app: &AppHandle, new: Settings) -> Result<(), String> {
    settings::save(app, &new)?;
    let _ = app.state::<PauseItem>().0.set_checked(new.paused);
    *app.state::<AppState>().settings.lock().unwrap() = new.clone();
    let _ = app.emit("settings-changed", ());
    apply_shortcuts(app, &new)
}

// ---------- commands ----------

#[derive(Serialize)]
struct Info {
    os: &'static str,
    version: String,
    configured: bool,
    /// macOS only: Accessibility permission granted? (None elsewhere.)
    accessibility: Option<bool>,
}

#[tauri::command]
fn get_info(app: AppHandle, state: State<AppState>) -> Info {
    Info {
        os: std::env::consts::OS,
        version: app.package_info().version.to_string(),
        configured: state.settings.lock().unwrap().is_configured(),
        accessibility: cfg!(target_os = "macos").then(accessibility_granted),
    }
}

/// Settings for the UI. The API key itself is never sent to the webview.
#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    let mut s = state.settings.lock().unwrap().clone();
    s.has_api_key = !s.api_key.is_empty();
    s.api_key.clear();
    s
}

#[tauri::command]
fn get_default_modes() -> Vec<Mode> {
    settings::default_modes()
}

/// Save settings from the UI. An empty `api_key` means "keep the saved key";
/// a non-empty one replaces it in the OS keychain.
#[tauri::command]
fn save_settings(app: AppHandle, new: Settings) -> Result<(), String> {
    let mut new = new;
    new.validate()?;
    let current_key = app
        .state::<AppState>()
        .settings
        .lock()
        .unwrap()
        .api_key
        .clone();
    if new.api_key.is_empty() {
        new.api_key = current_key;
    } else if new.api_key != current_key {
        secrets::set(&app, &new.api_key)?;
    }
    store_settings(&app, new)
}

#[tauri::command]
fn clear_api_key(app: AppHandle) -> Result<(), String> {
    secrets::delete(&app);
    let mut s = app.state::<AppState>().settings.lock().unwrap().clone();
    s.api_key.clear();
    store_settings(&app, s)
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    if enabled { al.enable() } else { al.disable() }.map_err(|e| e.to_string())
}

/// macOS: show the system permission prompt and open Privacy & Security → Accessibility.
#[tauri::command]
fn open_accessibility_settings() {
    #[cfg(target_os = "macos")]
    {
        macos_accessibility_client::accessibility::application_is_trusted_with_prompt();
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn();
    }
}

/// Ask GitHub whether a newer release exists (only when the user asks).
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<update::UpdateInfo, String> {
    update::check(&app.package_info().version.to_string()).await
}

/// Open the project's GitHub pages (fixed allow-list, see update::open_page).
#[tauri::command]
fn open_page(app: AppHandle, page: String) -> Result<(), String> {
    update::open_page(&app, &page)
}

#[tauri::command]
fn set_paused(app: AppHandle, paused: bool) -> Result<(), String> {
    let mut s = app.state::<AppState>().settings.lock().unwrap().clone();
    s.paused = paused;
    store_settings(&app, s)
}

/// Clicked a mode in the popover: hide it, give focus back, then run.
#[tauri::command]
async fn run_mode_now(app: AppHandle, mode_id: String) {
    if let Some(w) = app.get_webview_window("popover") {
        let _ = w.hide();
    }
    return_focus(&app).await;
    run_mode(app, mode_id).await;
}

#[tauri::command]
fn preview_decide(app: AppHandle, action: String) {
    decide(&app, &action);
}

/// "Test" button in Settings: run a mode on given text, no clipboard involved.
#[tauri::command]
async fn amend_text(
    state: State<'_, AppState>,
    mode_id: String,
    text: String,
) -> Result<String, String> {
    let s = state.settings.lock().unwrap().clone();
    let mode = s
        .modes
        .iter()
        .find(|m| m.id == mode_id)
        .cloned()
        .or_else(|| s.modes.first().cloned());
    let mode = mode.ok_or("No modes")?;
    llm::amend(&s, &mode, &text, None).await
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

// ---------- app setup ----------

pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch just opens Settings in the running app
        // (two copies would fight over the same shortcuts).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_settings(app.clone());
        }))
        .plugin(
            // Errors and warnings only; the user's text and API key are never logged.
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(1_000_000)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_positioner::init())
        .plugin(panels::plugin())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    // Fire on key release so the user's fingers are off the keys.
                    if event.state() != ShortcutState::Released {
                        return;
                    }
                    let state = app.state::<AppState>();
                    let mode_id = state
                        .shortcuts
                        .lock()
                        .unwrap()
                        .iter()
                        .find(|(sc, _)| sc == shortcut)
                        .map(|(_, id)| id.clone());
                    match mode_id {
                        Some(id) if id == OPEN_ID => toggle_popover(app),
                        Some(_) if state.settings.lock().unwrap().paused => {}
                        Some(id) => {
                            tauri::async_runtime::spawn(run_mode(app.clone(), id));
                        }
                        None => {}
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_info,
            get_settings,
            get_default_modes,
            save_settings,
            set_paused,
            run_mode_now,
            preview_decide,
            amend_text,
            open_settings,
            quit_app,
            clear_api_key,
            get_autostart,
            set_autostart,
            open_accessibility_settings,
            check_update,
            open_page
        ])
        .setup(|app| {
            // Menu-bar app: no Dock icon on macOS.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle().clone();
            let s = settings::load(&handle);
            app.manage(AppState {
                settings: Mutex::new(s.clone()),
                shortcuts: Mutex::new(Vec::new()),
                busy: AtomicBool::new(false),
                decision: Mutex::new(None),
                popover_hidden_at: Mutex::new(None),
                popover_shown_at: Mutex::new(None),
                preview_shown_at: Mutex::new(None),
                highlight_gen: AtomicU64::new(0),
                highlight_mode: Mutex::new(("cursor".into(), 0.0, 0.0)),
            });

            // Right-click menu (on Linux the only menu, since trays there have no click events).
            let open = MenuItem::with_id(app, "open", "Open Text Flick", true, None::<&str>)?;
            let settings_item =
                MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
            let pause =
                CheckMenuItem::with_id(app, "pause", "Pause", true, s.paused, None::<&str>)?;
            let updates =
                MenuItem::with_id(app, "updates", "Check for Updates…", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Text Flick", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(
                app,
                &[&open, &settings_item, &pause, &sep, &updates, &sep2, &quit],
            )?;
            app.manage(PauseItem(pause));

            // macOS: monochrome "template" icon that adapts to light/dark menu bars.
            #[cfg(target_os = "macos")]
            let tray_builder = TrayIconBuilder::with_id(TRAY_ID).icon_templated(
                tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?,
            );
            #[cfg(not(target_os = "macos"))]
            let tray_builder = TrayIconBuilder::with_id(TRAY_ID)
                .icon(app.default_window_icon().cloned().expect("app icon"));

            tray_builder
                .tooltip("Text Flick")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    tauri_plugin_positioner::on_tray_event(tray.app_handle(), &event);
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_popover(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => toggle_popover(app),
                    "settings" => open_settings(app.clone()),
                    "updates" => {
                        open_settings(app.clone());
                        let _ = app.emit_to("settings", "check-update", ());
                    }
                    "pause" => {
                        let paused = !app.state::<AppState>().settings.lock().unwrap().paused;
                        let _ = set_paused(app.clone(), paused);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            if let Err(e) = apply_shortcuts(&handle, &s) {
                notify(&handle, &e);
            }

            // Popover and preview: glass look; on macOS they become panels that also
            // show over full-screen apps. Clicking elsewhere closes / cancels them.
            if let Some(w) = app.get_webview_window("popover") {
                apply_glass(&w);
                let h2 = handle.clone();
                if !panels::setup(&w, move || hide_popover_on_blur(&h2, false)) {
                    let h3 = handle.clone();
                    w.on_window_event(move |e| {
                        if let WindowEvent::Focused(false) = e {
                            hide_popover_on_blur(&h3, true);
                        }
                    });
                }
            }
            if let Some(w) = app.get_webview_window("preview") {
                apply_glass(&w);
                let h2 = handle.clone();
                if !panels::setup(&w, move || cancel_preview_on_blur(&h2, false)) {
                    let h3 = handle.clone();
                    w.on_window_event(move |e| {
                        if let WindowEvent::Focused(false) = e {
                            cancel_preview_on_blur(&h3, true);
                        }
                    });
                }
            }

            // Highlight overlay: click-through, never focused, shows over full-screen apps.
            if let Some(w) = app.get_webview_window("highlight") {
                let _ = w.set_ignore_cursor_events(true);
                panels::setup(&w, || {});
            }

            // Settings: closing just hides it.
            if let Some(w) = app.get_webview_window("settings") {
                let w2 = w.clone();
                w.on_window_event(move |e| {
                    if let WindowEvent::CloseRequested { api, .. } = e {
                        api.prevent_close();
                        let _ = w2.hide();
                    }
                });
            }

            // First run: open settings so the user can set up the AI.
            if !s.is_configured() {
                open_settings(handle.clone());
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Text Flick");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkeys_parse() {
        for m in settings::default_modes() {
            assert!(
                m.hotkey.parse::<Shortcut>().is_ok(),
                "bad hotkey {}",
                m.hotkey
            );
        }
    }

    #[test]
    fn keeps_surrounding_whitespace() {
        assert_eq!(split_whitespace("  hi there\n"), ("  ", "hi there", "\n"));
        assert_eq!(split_whitespace("x"), ("", "x", ""));
    }
}
