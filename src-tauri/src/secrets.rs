//! API key storage in the OS credential store
//! (macOS Keychain, Windows Credential Manager, Linux Secret Service).
//!
//! If no credential store is available (e.g. a minimal Linux desktop without
//! a keyring daemon), falls back to a file readable only by the current user.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const SERVICE: &str = "app.textflick";
const ACCOUNT: &str = "api-key";
const FALLBACK_FILE: &str = "api-key";

fn entry() -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, ACCOUNT).ok()
}

fn fallback_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join(FALLBACK_FILE))
}

pub fn get(app: &AppHandle) -> Option<String> {
    if let Some(Ok(k)) = entry().map(|e| e.get_password()) {
        return Some(k);
    }
    fallback_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn set(app: &AppHandle, key: &str) -> Result<(), String> {
    match entry().map(|e| e.set_password(key)) {
        Some(Ok(())) => {
            // Stored securely: remove any old plain-file copy.
            if let Some(p) = fallback_path(app) {
                let _ = std::fs::remove_file(p);
            }
            Ok(())
        }
        other => {
            let reason = match other {
                Some(Err(e)) => e.to_string(),
                _ => "no credential store".into(),
            };
            log::warn!("Credential store unavailable ({reason}); using a private file instead");
            write_private(&fallback_path(app).ok_or("No config folder")?, key)
        }
    }
}

pub fn delete(app: &AppHandle) {
    if let Some(e) = entry() {
        let _ = e.delete_credential();
    }
    if let Some(p) = fallback_path(app) {
        let _ = std::fs::remove_file(p);
    }
}

/// Write a file that only the current user can read.
pub fn write_private(path: &Path, content: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| e.to_string())?;
        // `mode` only applies to new files; tighten existing ones too.
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        f.write_all(content.as_bytes()).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        // On Windows the per-user AppData folder is already private to the user.
        std::fs::write(path, content).map_err(|e| e.to_string())
    }
}
