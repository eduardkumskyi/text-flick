# Changelog

All notable changes to this project are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.2.0] - 2026-12-11

### Security
- API key moved to the OS credential store (Keychain / Credential Manager / Secret Service); never written to `settings.json`, never sent to the web UI. Existing keys are migrated automatically.
- `https://` required for providers (plain `http://` only for localhost); redirects refused; connect/total timeouts.
- Strict Content-Security-Policy and frozen JS prototypes in all windows.
- Per-window permissions: each window can call only the commands it needs.
- Settings validated in Rust before saving (URL scheme, lengths, duplicate IDs).
- Selections over 10,000 characters are refused (prevents accidental large, costly requests).
- Temporary clipboard text excluded from clipboard history; clipboard not overwritten if you copied something new meanwhile.
- Logging of errors only, never your text or key.
- SECURITY.md, PRIVACY.md, Dependabot, `cargo audit` / `npm audit` in CI.

### Added
- Open source under the MIT License.
- Check for Updates (Settings → About and tray menu); links to GitHub, issues and privacy policy.
- Launch at login.
- macOS Accessibility permission status and shortcut to System Settings.
- Single running instance (a second launch opens Settings).
- Optional macOS signing and notarization in the release workflow.
- App version in Settings; installer metadata (publisher, category, descriptions).

### Changed
- macOS: no Dock icon from the very first launch (LSUIElement).

## [0.1.0] - 2026-12-11

### Added
- Menu-bar panel (⌃⇧0) with on/off switch, status and shortcuts.
- Four built-in modes with global shortcuts: Fix grammar, Make it natural, Professional, Translate to English.
- Preview card with word-level diff: Replace, Try again, Cancel.
- Settings window: AI provider presets, custom shortcuts with icons, "Always keep in mind" preferences.
- Any OpenAI-compatible provider (OpenAI, Anthropic, OpenRouter, Groq, Ollama, LM Studio, custom).
- Automatic retry on 429/503; OpenRouter requests skip hidden "thinking" and use the fastest host.
- Native glass effect on macOS and Windows; light and dark mode.
- Settings migration from the earlier "Amend" prototype.
