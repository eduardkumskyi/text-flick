# Contributing to Text Flick

Thanks for helping! Bug reports, ideas and pull requests are all welcome.

## Reporting bugs and ideas

- **Bugs:** open an issue with the *Bug report* template. Include your OS, app version
  (Settings → About) and the AI provider/model you use.
- **Ideas:** use the *Feature request* template.
- **Security problems:** please don't open an issue; see [SECURITY.md](SECURITY.md).

Never paste your API key, and avoid pasting private text, into issues.

## Development setup

Requirements: [Rust](https://rustup.rs) (stable), [Node.js](https://nodejs.org) 18+.
Linux also needs the [Tauri system packages](https://v2.tauri.app/start/prerequisites/#linux)
plus `libxdo-dev libdbus-1-dev`.

```bash
npm install
npm run dev            # run the app with auto-rebuild
cd src-tauri
cargo test             # unit tests
cargo clippy --all-targets -- -D warnings
cargo fmt
```

On macOS, grant Accessibility permission to your terminal app while developing.

## Project layout

- `src/` — the three windows (plain HTML/CSS/JS, no build step, no frameworks)
- `src-tauri/src/` — Rust: shortcuts, clipboard, AI requests, settings, keychain
- `src-tauri/capabilities/` — which commands each window may call

## Pull requests

1. Fork and create a branch from `main`.
2. Keep changes focused; one topic per PR.
3. Run `cargo fmt`, `cargo clippy` and `cargo test` before pushing. CI runs them too.
4. Use [Conventional Commits](https://www.conventionalcommits.org) for messages,
   e.g. `fix(preview): keep focus after retry`.
5. Update `CHANGELOG.md` (Unreleased section) and the README if behaviour changes.

### Guidelines

- **Privacy first:** never log or persist the user's text; never send data anywhere except the
  provider the user configured.
- **New commands** must be added to `src-tauri/build.rs` and granted only to the windows that
  need them in `src-tauri/capabilities/`.
- **Escape everything** you put into `innerHTML` (`esc()` in `src/common.js`).
- Keep the UI native-looking and the app small; avoid new dependencies unless they pull their weight.

## Releasing (maintainers)

1. Bump the version in `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` and `package.json`.
2. Move the *Unreleased* changelog entries under the new version.
3. `git tag vX.Y.Z && git push origin vX.Y.Z` — the Release workflow builds all platforms
   into a draft GitHub Release. Review it and publish.

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
