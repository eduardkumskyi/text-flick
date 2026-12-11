fn main() {
    // Declaring the app's commands makes Tauri generate an `allow-<command>`
    // permission for each one. Windows can then call only the commands granted
    // to them in `capabilities/*.json` (least privilege).
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_info",
            "get_settings",
            "get_default_modes",
            "save_settings",
            "set_paused",
            "run_mode_now",
            "preview_decide",
            "amend_text",
            "open_settings",
            "quit_app",
            "clear_api_key",
            "get_autostart",
            "set_autostart",
            "open_accessibility_settings",
            "check_update",
            "open_page",
        ]),
    ))
    .expect("failed to run tauri-build");
}
