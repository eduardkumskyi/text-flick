# Changelog

All notable changes to this project are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.3.0] - 2026-12-11

### Added
- Shimmer over the selected text while it's being rewritten, then a badge next to it:
  "✓ Fixed N words", "✓ Looks good" or the error. Falls back to a badge at the mouse
  when an app doesn't report where the selection is. Replaces system notifications.

### Fixed
- macOS: the panel and preview card now appear over full-screen apps, open below the
  menu bar/notch, and close when you click outside them.
- macOS: the panel and preview no longer take focus away from the app you're typing in,
  so the result is always pasted back into the right app.
- Copying in Slack and other Electron apps: waits until the shortcut keys are released
  (⌃⇧ + ⌘C was ignored), retries ⌘C once, and waits longer before restoring the clipboard.
- Crash when showing the preview/highlight from a background thread.

### Changed
- macOS releases are signed with a stable certificate, so Accessibility and Keychain
  permissions survive updates (first launch still shows "unidentified developer").

### Known issues
- Slack: replacing a whole message that contains a link card can leave only the link
  (Slack's own paste behaviour). Select just the text, not the link card.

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
