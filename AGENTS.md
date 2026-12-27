# Lumora Convert: agent guidance

Read [`docs/coding-rules.md`](docs/coding-rules.md) before changing code.

- Rust workspace: `crates/convert-types` (shared types), `crates/convert-core`
  (engine), `ui` (Leptos 0.8, compiled to WebAssembly by Trunk) and `src-tauri`
  (Tauri 2 shell). How they fit: [`docs/architecture.md`](docs/architecture.md).
- The app is offline by design. Never add a networking crate, a request, an
  update check or analytics. `scripts/check-offline.sh` must pass.
- Never replace, change or delete a user's file. Results go through
  `output::Saver`.
- All visible text goes through `ui/src/i18n.rs`; every key must exist in all five
  files in `ui/locales` (en, vi, zh, ja, ko).
- Tauri commands use `#[tauri::command(rename_all = "snake_case")]`, and the
  argument names in `ui/src/api.rs` match them.
- How to add a format, a command, a language or an option is in
  [`docs/extending.md`](docs/extending.md). When a conversion keeps or loses
  something new, update [`docs/formats.md`](docs/formats.md).
- Do not claim that other tools upload files unless their source shows it.
- Code, comments and docs are in English. Commits follow Conventional Commits.
- Branch flow: work branch → `develop` → `staging` → `main`, always by pull
  request. Never push to `develop`, `staging` or `main` directly.
- Before finishing a change run the commands in
  [CONTRIBUTING.md](CONTRIBUTING.md#development).
