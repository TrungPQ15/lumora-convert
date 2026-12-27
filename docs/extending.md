# Extending Lumora Convert

| You want to…                | Files                                                                                       |
| --------------------------- | ------------------------------------------------------------------------------------------- |
| Read a new format           | `convert-types/src/format.rs`, `convert-core/src/read/`, `docs/formats.md`                  |
| Write a new format          | the same, `convert-core/src/write/`, `convert-core/src/convert.rs`, `ui/src/format.rs`      |
| Add an option               | `convert-types/src/lib.rs`, `convert-core`, `ui/src/state.rs`, `ui/src/views/`, `ui/locales` |
| Add or change visible text  | `ui/locales/{en,vi,zh,ja,ko}.json`                                                          |
| Add a language              | `ui/src/i18n.rs`, `ui/locales/<code>.json`                                                  |
| Add a command               | `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `ui/src/api.rs`                        |
| Change colours or spacing   | the tokens at the top of `ui/styles.css`                                                    |

## Read a new format

1. Add a variant to `Format` with its extensions, label and family. The family
   decides the colour and which targets are offered; adjust `converts_to` if the
   format is special.
2. Write `read/<format>.rs` that returns a `Document`, or a `Workbook` for tables
   of typed cells, and call it from `read/mod.rs`. Every document target works
   from then on.
3. Test it with a file built in the test, including a damaged one.
4. Describe what is kept in [formats.md](formats.md).

## Write a new format

1. Add the variant as above and list it in `Format::TARGETS`, in the order of the
   tabs.
2. Write `write/<format>.rs` from a `Document` or a `Workbook`, and call it in
   `built_in` in `convert.rs`.
3. In `ui/src/format.rs`, add the width at which the name fills the page. A test
   fails when it is missing. The bundled font contains A–Z only.

The window shows ten tabs. More than twelve need another layout.

## Add a command

Keep commands thin and name arguments in `snake_case` on both sides:

```rust
#[tauri::command(rename_all = "snake_case")]
pub async fn page_count(path: PathBuf) -> CommandResult<u32> { … }
```

Register it in `generate_handler!` in `lib.rs` and add the call to
`ui/src/api.rs`. Errors arrive as `{ code, message }`; a new code needs an
`error.<code>` text in all five locale files.

## Text and languages

Strings are keys in `ui/locales/*.json`; `{name}` placeholders are filled with
`i18n.tf`. Tests fail when a locale misses a key or a placeholder. To add a
language, add a variant to `Locale` in `ui/src/i18n.rs` and a complete catalogue.
Error texts are one line in a narrow row: keep them under about 40 characters.
