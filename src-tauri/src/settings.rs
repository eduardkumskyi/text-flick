use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// One editing style, bound to its own hotkey.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mode {
    pub id: String,
    pub name: String,
    /// Tauri shortcut string, e.g. "Control+Shift+1".
    pub hotkey: String,
    /// What the model should do with the selected text.
    pub prompt: String,
    /// Icon name used by the UI: check, spark, brief, globe, pen, smile.
    #[serde(default = "default_icon")]
    pub icon: String,
}

fn default_icon() -> String {
    "pen".into()
}

/// Any server that speaks the OpenAI Chat Completions API.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// e.g. https://api.openai.com/v1 or http://localhost:11434/v1
    pub base_url: String,
    /// Kept in memory only. Stored in the OS keychain (see secrets.rs), never written
    /// to settings.json and never sent to the UI.
    #[serde(skip_serializing)]
    pub api_key: String,
    /// For the UI: whether a key is saved (the key itself is never sent).
    #[serde(skip_deserializing)]
    pub has_api_key: bool,
    pub model: String,
    /// Added to every request: glossary, words to keep, personal style.
    pub extra_instructions: String,
    /// Show a preview card before replacing the text.
    pub preview: bool,
    pub paused: bool,
    pub modes: Vec<Mode>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            base_url: "https://api.openai.com/v1".into(),
            api_key: String::new(),
            has_api_key: false,
            model: String::new(),
            extra_instructions: String::new(),
            preview: true,
            paused: false,
            modes: default_modes(),
        }
    }
}

pub fn default_modes() -> Vec<Mode> {
    let m = |id: &str, name: &str, hotkey: &str, icon: &str, prompt: &str| Mode {
        id: id.into(),
        name: name.into(),
        hotkey: hotkey.into(),
        icon: icon.into(),
        prompt: prompt.into(),
    };
    vec![
        m(
            "fix",
            "Fix grammar",
            "Control+Shift+1",
            "check",
            "Fix grammar, spelling and punctuation, and make the wording sound natural \
             to a native speaker. Keep changes minimal. Keep the original language and tone.",
        ),
        m(
            "natural",
            "Make it natural",
            "Control+Shift+2",
            "spark",
            "Rewrite so it reads like fluent, natural English written by a native speaker. \
             Improve awkward phrasing and word choice. Keep the meaning, tone and length roughly the same.",
        ),
        m(
            "formal",
            "Professional",
            "Control+Shift+3",
            "brief",
            "Rewrite in a polite, clear, professional tone suitable for a work email or Slack message.",
        ),
        m(
            "translate",
            "Translate to English",
            "Control+Shift+4",
            "globe",
            "Translate the text into natural, fluent English. If it is already English, just fix and polish it.",
        ),
    ]
}

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}

/// The app was called "Amend" before; its settings lived under this app id.
const LEGACY_ID: &str = "ai.amend.app";

pub fn load(app: &AppHandle) -> Settings {
    let Ok(p) = path(app) else {
        return Settings::default();
    };
    let legacy = p
        .parent()
        .and_then(|d| d.parent())
        .map(|d| d.join(LEGACY_ID).join("settings.json"));
    let text = std::fs::read_to_string(&p)
        .ok()
        .or_else(|| legacy.and_then(|l| std::fs::read_to_string(l).ok()));
    let mut s: Settings = text
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    // Shortcuts saved before icons existed: give the built-in ones their own icons.
    let defaults = default_modes();
    for m in &mut s.modes {
        if m.icon.is_empty() || m.icon == "pen" {
            if let Some(d) = defaults.iter().find(|d| d.id == m.id) {
                m.icon = d.icon.clone();
            }
        }
    }
    // Older versions kept the key in settings.json: move it to the keychain.
    let file_key = std::mem::take(&mut s.api_key);
    let mut key_safe = true;
    if !file_key.trim().is_empty() {
        // Only drop the key from the file once it's confirmed stored elsewhere.
        key_safe = crate::secrets::set(app, file_key.trim()).is_ok()
            && crate::secrets::get(app).as_deref() == Some(file_key.trim());
        if !key_safe {
            log::warn!("Could not move the API key out of settings.json; leaving the file as is");
        }
    }
    s.api_key = crate::secrets::get(app).unwrap_or(file_key);
    if s.validate().is_err() {
        s = Settings {
            api_key: s.api_key,
            ..Settings::default()
        };
    }
    if key_safe {
        let _ = save(app, &s); // rewrites the file without the key; copies legacy settings
    }
    s
}

/// Write settings.json (the API key is skipped by serde).
pub fn save(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    crate::secrets::write_private(&path(app)?, &json)
}

// ---------- validation ----------

const MAX_MODES: usize = 20;
const MAX_NAME: usize = 60;
const MAX_PROMPT: usize = 2_000;
const MAX_EXTRA: usize = 2_000;
const MAX_MODEL: usize = 200;
const MAX_URL: usize = 500;
const MAX_KEY: usize = 500;

/// localhost / 127.0.0.1 / ::1 — a server on this computer.
pub fn is_local_host(url: &url::Url) -> bool {
    matches!(
        url.host_str(),
        Some("localhost") | Some("127.0.0.1") | Some("[::1]") | Some("::1")
    )
}

impl Settings {
    /// Ready to send requests? Local servers don't need a key.
    pub fn is_configured(&self) -> bool {
        let Ok(url) = url::Url::parse(self.base_url.trim()) else {
            return false;
        };
        !self.model.trim().is_empty() && (is_local_host(&url) || !self.api_key.trim().is_empty())
    }

    /// Normalise and check everything that comes from the UI or the settings file.
    pub fn validate(&mut self) -> Result<(), String> {
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        self.model = self.model.trim().to_string();
        self.api_key = self.api_key.trim().to_string();

        if !self.base_url.is_empty() {
            if self.base_url.len() > MAX_URL {
                return Err("Base URL is too long.".into());
            }
            let url =
                url::Url::parse(&self.base_url).map_err(|_| "Base URL is not a valid URL.")?;
            match url.scheme() {
                "https" => {}
                // Plain http would send your API key unencrypted, so only allow it locally.
                "http" if is_local_host(&url) => {}
                "http" => {
                    return Err("Use https:// (plain http is allowed only for localhost).".into())
                }
                _ => return Err("Base URL must start with https://".into()),
            }
            if !url.username().is_empty() || url.password().is_some() {
                return Err("Don't put credentials in the Base URL; use the API key field.".into());
            }
        }
        if self.model.len() > MAX_MODEL {
            return Err("Model name is too long.".into());
        }
        if self.api_key.len() > MAX_KEY || self.api_key.chars().any(char::is_control) {
            return Err("API key looks invalid.".into());
        }
        if self.extra_instructions.chars().count() > MAX_EXTRA {
            return Err(format!(
                "“Always keep in mind” is limited to {MAX_EXTRA} characters."
            ));
        }
        if self.modes.len() > MAX_MODES {
            return Err(format!("Up to {MAX_MODES} shortcuts are supported."));
        }
        let mut ids = std::collections::HashSet::new();
        for m in &mut self.modes {
            m.name = m.name.trim().to_string();
            if m.id.is_empty() || m.id.len() > 64 || !ids.insert(m.id.clone()) {
                return Err("Shortcut list is corrupted; use “Reset to defaults”.".into());
            }
            if m.name.chars().count() > MAX_NAME {
                return Err(format!(
                    "Shortcut names are limited to {MAX_NAME} characters."
                ));
            }
            if m.prompt.chars().count() > MAX_PROMPT {
                return Err(format!(
                    "Shortcut instructions are limited to {MAX_PROMPT} characters."
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_url(u: &str) -> Settings {
        Settings {
            base_url: u.into(),
            ..Settings::default()
        }
    }

    #[test]
    fn https_required_except_localhost() {
        assert!(with_url("https://api.openai.com/v1").validate().is_ok());
        assert!(with_url("http://localhost:11434/v1").validate().is_ok());
        assert!(with_url("http://127.0.0.1:1234/v1").validate().is_ok());
        assert!(with_url("http://example.com/v1").validate().is_err());
        assert!(with_url("file:///etc/passwd").validate().is_err());
        assert!(with_url("https://user:pass@example.com")
            .validate()
            .is_err());
    }

    #[test]
    fn api_key_never_serialized() {
        let s = Settings {
            api_key: "sk-secret".into(),
            ..Settings::default()
        };
        assert!(!serde_json::to_string(&s).unwrap().contains("sk-secret"));
    }

    #[test]
    fn rejects_duplicate_mode_ids() {
        let mut s = Settings::default();
        let first = s.modes[0].clone();
        s.modes.push(first);
        assert!(s.validate().is_err());
    }
}
