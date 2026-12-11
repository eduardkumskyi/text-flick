# Privacy Policy

_Last updated: 11 December 2026_

Text Flick is a desktop app. It has **no servers, no accounts, no analytics and no tracking**.
The developer never receives your text, your settings or your API key.

## What leaves your computer

When you press a Text Flick shortcut (or click a mode in the menu-bar panel), the app sends to
**the AI provider you chose in Settings**:

- the text you selected,
- the instruction for that mode,
- your "Always keep in mind" note, if any,
- your API key, for authentication with that provider.

Nothing else is sent, with one exception: when you click **Check for Updates**, the app asks
GitHub's public API for the latest version number (a standard web request; GitHub sees your IP
address, nothing else is sent).

What your AI provider does with the data is governed by **their** privacy policy (e.g. OpenAI, Anthropic, OpenRouter). To keep everything on your computer, use a
local provider such as Ollama or LM Studio.

## What is stored on your computer

| Data | Where |
|---|---|
| API key | System keychain / credential manager |
| Settings (provider URL, model, shortcuts, preferences) | `settings.json` in the app's config folder |
| Error log (no text content) | The app's log folder |

The selected text and the AI's answers are **not** stored. To draw the highlight, the app asks macOS
only for the on-screen position of your selection, never its contents.

Delete everything by removing the app, its config folder (`app.textflick`) and the
"app.textflick" keychain entry, or press **Remove** next to the API key in Settings.

## Changes

Changes to this policy are listed in the repository's commit history and the changelog.
