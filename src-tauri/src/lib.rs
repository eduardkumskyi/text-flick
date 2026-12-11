mod keys;
mod llm;
mod secrets;
mod settings;
mod update;

use serde::Serialize;
use settings::{Mode, Settings};
use std::sync::atomic::{AtomicBool, Ordering};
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
        notify(&app, &e);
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
    let saved = keys::clip_get();
    keys::clip_clear();
    sleep(Duration::from_millis(150)).await; // let the user release the hotkey
    keys::send(app, keys::Action::Copy).await?;

    let mut selected = None;
    for _ in 0..20 {
        sleep(Duration::from_millis(40)).await;
        if let Some(t) = keys::clip_get().filter(|t| !t.trim().is_empty()) {
            selected = Some(t);
            break;
        }
    }
    let Some(selected) = selected else {
        restore(saved);
        return Err("No text selected.".into());
    };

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
            sleep(Duration::from_millis(50)).await;
            let pasted = keys::send(app, keys::Action::Paste).await;
            sleep(Duration::from_millis(400)).await; // let the target app read it
                                                     // Don't overwrite something the user copied in the meantime.
            if keys::clip_get().as_deref() == Some(replacement.as_str()) {
                restore(saved);
            }
            pasted
        }
        Ok(_) => {
            restore(saved);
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
    #[cfg(target_os = "macos")]
    let _ = app.hide();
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
    bring_app_forward(app);
    let _ = w.show();
    let _ = w.set_focus();
}

fn toggle_popover(app: &AppHandle) {
    let Some(w) = app.get_webview_window("popover") else {
        return;
    };
    if w.is_visible().unwrap_or(false) {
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
    let _ = w.emit("popover-opened", ());
    *app.state::<AppState>().popover_shown_at.lock().unwrap() = Some(Instant::now());
    bring_app_forward(app);
    let _ = w.show();
    let _ = w.set_focus();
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

            // Popover: glass look, hides when it loses focus.
            if let Some(w) = app.get_webview_window("popover") {
                apply_glass(&w);
                let (w2, h2) = (w.clone(), handle.clone());
                // Close when the user clicks elsewhere. macOS 14+ hands focus back to the
                // previous app shortly after a shortcut opens the panel; that early loss of
                // focus is not the user clicking away, so ignore it.
                w.on_window_event(move |e| {
                    if let WindowEvent::Focused(false) = e {
                        let state = h2.state::<AppState>();
                        let just_opened = state
                            .popover_shown_at
                            .lock()
                            .unwrap()
                            .is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
                        if !just_opened {
                            let _ = w2.hide();
                            *state.popover_hidden_at.lock().unwrap() = Some(Instant::now());
                        }
                    }
                });
            }

            // Preview card: glass look, clicking elsewhere cancels.
            if let Some(w) = app.get_webview_window("preview") {
                apply_glass(&w);
                let h2 = handle.clone();
                w.on_window_event(move |e| {
                    if let WindowEvent::Focused(false) = e {
                        // Same early focus hand-back as the popover: don't treat it as "cancel".
                        let just_opened = h2
                            .state::<AppState>()
                            .preview_shown_at
                            .lock()
                            .unwrap()
                            .is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
                        if !just_opened {
                            decide(&h2, "cancel");
                        }
                    }
                });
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
