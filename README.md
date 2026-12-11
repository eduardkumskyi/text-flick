<p align="center">
  <img src="docs/icon.png" width="112" height="112" alt="Text Flick" />
</p>

<h1 align="center">Text Flick</h1>

<p align="center">
  <b>Select text in any app, press a shortcut, get better wording.</b><br/>
  A tiny menu-bar app for anyone who writes in a second language.
</p>

<p align="center">
  <a href="https://github.com/eduardkumskyi/text-flick/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/eduardkumskyi/text-flick?label=download"></a>
  <a href="https://github.com/eduardkumskyi/text-flick/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/eduardkumskyi/text-flick/actions/workflows/ci.yml/badge.svg?branch=main&event=push"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/github/license/eduardkumskyi/text-flick"></a>
</p>

<p align="center">
  <img src="docs/screenshots/popover.png" width="300" alt="Menu-bar panel with shortcuts" />
  &nbsp;&nbsp;
  <img src="docs/screenshots/preview.png" width="420" alt="Preview card showing the corrections" />
</p>

You write a Slack message, select it, press **⌃⇧1** — a card shows what changed, **↩** replaces the
text in place. Works in every app, with any OpenAI-compatible AI, including local models.

## Contents

- [Features](#features)
- [Download](#download)
- [Quick start](#quick-start)
- [Shortcuts](#shortcuts)
- [Choosing an AI provider](#choosing-an-ai-provider)
- [Privacy and security](#privacy-and-security)
- [FAQ and troubleshooting](#faq-and-troubleshooting)
- [Build from source](#build-from-source)
- [Contributing](#contributing)
- [License](#license)

## Features

- **Works everywhere**: Slack, Mail, browsers, editors — anywhere you can select text.
- **See it happen**: a light sweeps across your selected text while it's rewritten, then a small badge
  says "✓ Fixed 3 words" or "✓ Looks good".
- **Or preview first**: corrections highlighted word by word. ↩ Replace · ⇥ Try again · esc Cancel.
- **Four modes built in**: fix grammar, make it natural, professional tone, translate to English.
  Add your own (e.g. "Translate to Spanish", "Make it shorter") with their own shortcuts and icons.
- **Any AI**: OpenAI, Anthropic, OpenRouter, Groq, or **fully local** with Ollama / LM Studio.
- **Your preferences, always**: e.g. "Use British English. Never change: Kubernetes."
- **Private by design**: no account, no tracking, no servers. API key in the system keychain.
- **Native and small**: menu-bar app with glass effect, light and dark mode, ~10 MB. Works over
  full-screen apps. Launch at login.

<p align="center">
  <img src="docs/screenshots/settings.png" width="460" alt="Settings window" />
</p>

## Download

Get the latest version from **[Releases](https://github.com/eduardkumskyi/text-flick/releases/latest)**:

| System | File |
|---|---|
| macOS — Apple Silicon (M1–M4) | `Text.Flick_*_aarch64.dmg` |
| macOS — Intel | `Text.Flick_*_x64.dmg` |
| Windows 10/11 | `Text.Flick_*_x64-setup.exe` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

> [!NOTE]
> Text Flick is free and isn't signed by Apple or Microsoft, so your system warns you on first launch.
> On macOS, permissions you grant are kept across updates.
> - **macOS:** right-click the app → **Open** → **Open**. If it says the app is "damaged", run
>   `xattr -dr com.apple.quarantine "/Applications/Text Flick.app"` in Terminal.
> - **Windows:** on the SmartScreen dialog click **More info → Run anyway**.

**Updates:** Settings → About → **Check for Updates** (or the tray menu). Nothing is ever
downloaded or installed automatically.

## Quick start

1. Launch Text Flick. Settings opens the first time.
2. **AI provider:** pick a preset, paste your API key, choose a model, press **Test**.
3. **macOS only:** under *Permissions*, click **Open Settings** and switch Text Flick on in
   *Accessibility* — it needs this to press Copy and Paste for you.
4. Select some text anywhere and press **⌃⇧1**.

The app lives in the menu bar (macOS) or system tray (Windows/Linux). Press **⌃⇧0** to open its
panel at any time.

## Shortcuts

| Shortcut | Action |
|---|---|
| ⌃⇧1 | Fix grammar — minimal changes, keeps your tone |
| ⌃⇧2 | Make it natural — sounds like a native speaker |
| ⌃⇧3 | Professional — polite tone for work email and chat |
| ⌃⇧4 | Translate to English — from any language |
| ⌃⇧0 | Open the Text Flick panel |

⌃ is **Ctrl** on Windows and Linux. Change any shortcut in Settings → Shortcuts.

## Choosing an AI provider

Edits are short, so a **fast, small model** feels best. Avoid "thinking"/reasoning models — they
add seconds of delay.

| Provider | Good model choice | Notes |
|---|---|---|
| [OpenRouter](https://openrouter.ai) | `anthropic/claude-haiku-5.5` | One key for many models. Avoid `:free` models (often rate-limited). |
| [Anthropic](https://console.anthropic.com) | `claude-haiku-5-5` | |
| [OpenAI](https://platform.openai.com) | a small/fast model | |
| [Groq](https://groq.com) | any fast model | |
| [Ollama](https://ollama.com) | `llama3.1`, `qwen2.5` | Free, offline, no key. Run `ollama pull llama3.1`. |
| [LM Studio](https://lmstudio.ai) | any local model | Free, offline, no key. |

Any other server with an OpenAI-compatible `/chat/completions` endpoint works via **Custom**.
A typical edit is ~300 input + 100 output tokens — with Claude Haiku 5.5 that's about 15,000 edits per $1.

## Privacy and security

- Your text goes **only** to the AI provider you choose, and **only** when you press a shortcut.
  For sensitive text, use a local model.
- No accounts, analytics or servers. The only other connection is to GitHub, when you click
  **Check for Updates**.
- The API key is stored in the **system keychain**, never in a plain file.
- `https://` is required for cloud providers; plain `http://` is allowed only for `localhost`.
- Your clipboard is restored after each edit; the temporary text is hidden from clipboard history.

Read more: [PRIVACY.md](PRIVACY.md) · [SECURITY.md](SECURITY.md) (security model and how to report
a vulnerability).

## FAQ and troubleshooting

<details>
<summary><b>I can't see the menu-bar icon (macOS)</b></summary>

On MacBooks with a notch, icons are hidden when the menu bar is full. Press **⌃⇧0** to open the
panel, close a few other menu-bar apps, or use a menu-bar manager like
[Ice](https://github.com/jordanbaird/Ice).
</details>

<details>
<summary><b>"No text selected" / nothing happens</b></summary>

On macOS, check Settings → Permissions → Accessibility. Make sure the text is actually selected
and the app you're in allows copying. Another app may use the same shortcut — change it in Settings.
</details>

<details>
<summary><b>It's slow</b></summary>

You're probably using a "thinking" model. Switch to a small, fast one (see the table above).
</details>

<details>
<summary><b>Error 429</b></summary>

The provider is rate-limiting you — common with free models. Text Flick retries twice; if it keeps
happening, pick a paid model or wait a minute.
</details>

<details>
<summary><b>↩ / esc don't work in the preview card</b></summary>

macOS sometimes keeps keyboard focus in your app after a shortcut. Click the buttons instead.
</details>

<details>
<summary><b>Slack: replacing the whole message leaves only the link</b></summary>

A Slack quirk: when the selection includes a link card, Slack's paste drops the text. Select
just the text (not the link card) and press the shortcut again.
</details>

<details>
<summary><b>Does it work on Wayland?</b></summary>

Not yet: most Wayland compositors block global shortcuts and simulated key presses for all apps.
X11 sessions work.
</details>

<details>
<summary><b>How do I uninstall completely?</b></summary>

Remove the app, then (optionally) Settings → API key → **Remove**, and delete the `app.textflick`
folder from your config directory (macOS: `~/Library/Application Support/`, Windows: `%APPDATA%`,
Linux: `~/.config/`).
</details>

## Platform support

| | macOS 11+ | Windows 10/11 | Linux X11 | Linux Wayland |
|---|---|---|---|---|
| Shortcuts and replace | ✅ | ✅ | ✅ | ❌ |
| Menu-bar / tray panel | ✅ | ✅ | ⚠️ via tray menu | ⚠️ |
| Glass effect | ✅ | ✅ Win 11 | solid | solid |

## Build from source

Requirements: [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 18+. Linux also
needs the [Tauri system packages](https://v2.tauri.app/start/prerequisites/#linux) plus
`libxdo-dev libdbus-1-dev`.

```bash
git clone https://github.com/eduardkumskyi/text-flick.git
cd text-flick
npm install
npm run dev      # run with auto-rebuild
npm run build    # installers → src-tauri/target/release/bundle/
```

<details>
<summary>How it works</summary>

```
shortcut ─► save clipboard ─► press ⌘/Ctrl+C ─► read selection
        ─► POST {base_url}/chat/completions ─► preview card (optional)
        ─► put result on clipboard ─► press ⌘/Ctrl+V ─► restore clipboard
```

| Path | What's there |
|---|---|
| `src/` | The three windows — panel, preview card, settings (plain HTML/CSS/JS) |
| `src-tauri/src/lib.rs` | Tray, shortcuts, windows, copy → AI → paste flow, commands |
| `src-tauri/src/llm.rs` | OpenAI-compatible requests and the editing prompt |
| `src-tauri/src/keys.rs` | Simulated key presses and clipboard |
| `src-tauri/src/settings.rs` | Settings file, defaults, validation |
| `src-tauri/src/secrets.rs` | API key in the system keychain |
| `src-tauri/src/update.rs` | Check for Updates (GitHub Releases) |
| `src-tauri/src/selection.rs` | Where the selected text is on screen (macOS Accessibility) |
| `src-tauri/src/panels.rs` | macOS floating panels (work over full-screen apps) |
| `src-tauri/capabilities/` | Which commands each window may call |
</details>

## Contributing

Issues and pull requests are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md). For security
problems, please follow [SECURITY.md](SECURITY.md) instead of opening an issue.

## License

[MIT](LICENSE) © 2026 Eduard Kumskyi

Built with [Tauri](https://tauri.app).
