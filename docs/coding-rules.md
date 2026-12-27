# Coding rules

Read [`../AGENTS.md`](../AGENTS.md) first. These rules apply to every change.

## Offline, always

- No networking crate, no request, no update check, no analytics. Keep
  `scripts/check-offline.sh` passing; do not add exceptions to it.
- The content security policy in `src-tauri/tauri.conf.json` allows the app's own
  files and Tauri IPC only. `connect-src` needs `'self'`: without it the
  interface cannot load its own WebAssembly and the window stays white.
- Do not log file names, paths or document text.

## Care with people's files

- Write results only through `output::Saver`, which never replaces a file and
  removes what a failed conversion wrote.
- Never change, move or delete a source file.
- Treat every file as hostile: limit nesting and unpacked size, return an error
  instead of panicking, and pass document text to Typst only as a quoted string.
- When something is lost, say so: in [formats.md](formats.md), and in the
  interface when the user would not expect it.

## Boundaries

- `convert-core` decides, `src-tauri` connects, `ui` presents. Conversion rules
  live in `convert-types` (`Format::converts_to`) and `convert-core`.
- Types that cross a boundary live in `convert-types`, which must compile to
  WebAssembly.
- `ui/src/api.rs` is the only module that calls the shell.

## Interface

- Every visible text comes from `ui/locales`, in all five languages.
- Use the tokens at the top of `ui/styles.css`. A format's colour is its family's
  tint; do not add colours for decoration.
- Controls have a visible label or an `aria-label`, work with the keyboard and
  show focus. Motion stops with `prefers-reduced-motion`.
- The threads and the page are one idea. New features should fit into it before
  they get a panel of their own.

## Rust

- Edition 2024, the latest stable Rust, `cargo fmt`, no clippy warnings.
- No `unwrap` or `expect` outside tests and start-up code.
- Use the latest version of a dependency, with only the features it needs.
- Comments say why, not what.

## Tests

- A reader or writer has unit tests with small files built in the test. No binary
  or private samples in the repository.
- A conversion that crosses modules has an end-to-end test in
  `crates/convert-core/tests`.
- A bug fix comes with a test that fails without it.
- Check interface changes in light and dark themes and in at least two languages,
  in the real app: a browser does not apply the content security policy.
