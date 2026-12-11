# Security Policy

## Reporting a vulnerability

Please **do not** open a public issue for security problems.

Report privately through **GitHub → Security → Report a vulnerability** on this repository
(private vulnerability reporting). Include steps to reproduce, the affected version and your OS.

You'll get a reply within 7 days. Fixes for confirmed issues are released as soon as possible and
credited in the changelog unless you prefer otherwise.

## Supported versions

Only the latest release receives security fixes.

## Security model

Text Flick reads the text you select, sends it to the AI provider **you** configure, and pastes
the result back. Main protections:

| Area | Protection |
|---|---|
| API key | Stored in the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service). Never written to `settings.json`, never sent to the app's web UI, never logged. If no credential store exists, falls back to a file readable only by the current user. |
| Network | `https://` required for every provider; plain `http://` only for `localhost` (local models). Redirects are refused, so text and key can't be forwarded elsewhere. 10 s connect / 90 s total timeouts. |
| Data sent | Only the selected text, the mode instruction and your "Always keep in mind" note, only when you press a shortcut or click a mode. Selections over 10,000 characters are refused. |
| Clipboard | Your clipboard is restored after each edit. The temporary corrected text is marked as excluded from clipboard history (macOS, Windows, Linux). Not restored if you copied something new in the meantime. |
| Prompt injection | The selected text is wrapped in `<text>` tags and the model is told to treat it as content, not instructions. The model's output is only ever pasted as text, never executed. |
| Web UI | Strict Content-Security-Policy (no remote scripts, no inline scripts, no frames, no plugins), frozen JS prototypes, all dynamic text HTML-escaped. |
| Least privilege | Each window may call only the commands it needs (Tauri capabilities in `src-tauri/capabilities/`). The preview card cannot read or change settings. |
| Input validation | Settings are validated in Rust (URL scheme, lengths, duplicate IDs) before saving. |
| External links | The app can open only a fixed list of this project's GitHub pages. Update checks are manual, read-only (latest version number from GitHub) and never download or run anything. |
| Logs | Errors and warnings only; never the selected text or the key. |
| Single instance | A second copy of the app can't start and fight over shortcuts. |
| Dependencies | Weekly Dependabot updates; `cargo audit` and `npm audit` in CI. |

### Permissions the app needs

- **macOS Accessibility**: to press ⌘C / ⌘V for you, and to ask where the selected text is on
  screen (only its position and size, to draw the highlight). For Chromium/Electron apps such as
  Slack it turns on their standard accessibility mode (`AXManualAccessibility`) so they report
  that position. Text Flick never reads the screen or other apps' content beyond the text you
  select and copy with a shortcut.
- **Notifications**: to show errors.
- **Network**: only to your configured AI provider.

### Known limitations

- The text you select passes through the system clipboard while it's copied (a normal ⌘C).
  Clipboard managers may record that copy, as with any ⌘C.
- Your AI provider receives the selected text. Use a local model (Ollama, LM Studio) for sensitive text.
- Release builds are not code-signed or notarized. Download them only from this repository's
  Releases page; each release is built by GitHub Actions from the tagged source.
