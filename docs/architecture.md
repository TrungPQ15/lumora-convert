# Architecture

Lumora Convert is one process. The window, the shell and the engine run inside
the desktop app. LibreOffice, when installed, is started as a separate program
for the files that need it.

```text
┌─────────────────────── Lumora Convert (one process) ───────────────────────┐
│  WebView                                                                   │
│  ┌───────────────────────────┐   invoke / Channel   ┌────────────────────┐ │
│  │ ui (Leptos → WebAssembly) │ ───────────────────▶ │ src-tauri commands │ │
│  └─────────────┬─────────────┘ ◀─── progress events └─────────┬──────────┘ │
│                │                                              │            │
│                └──────────── convert-types ───────────────────┤            │
│                                                       convert-core         │
│                                        readers → document model → writers  │
└───────────────────────────────────────────────────────────────┼────────────┘
                                                                │ child process
                                                     LibreOffice (optional)
```

## Engine (`crates/convert-core`)

Every source is read into one model and every target is written from it, so a new
format needs one reader or one writer instead of a converter for each pair.

```text
docx pptx html md txt pdf ──▶ Document (blocks, inlines, tables, pictures) ──▶ pdf docx html md txt
xlsx xls ods csv          ──▶ Workbook (sheets of typed cells)             ──▶ xlsx csv, or Document
png jpg webp bmp gif tiff ──▶ pixels                                       ──▶ png jpg webp, or Document
```

| Module       | Does                                                                              |
| ------------ | --------------------------------------------------------------------------------- |
| `convert.rs` | Runs a batch: chooses the steps for each file, up to four files at once, progress |
| `model.rs`   | `Document` and `Workbook`                                                         |
| `read/`      | One reader per format family                                                      |
| `write/`     | One writer per target; PDF pages are laid out by [Typst](https://typst.app)       |
| `pdf.rs`     | Merges PDF files and draws pages as pictures                                      |
| `office.rs`  | Starts LibreOffice with a private profile                                         |
| `output.rs`  | Saves results without replacing files, and cleans up after a failure              |

Decisions worth knowing:

- **LibreOffice first for Office files to PDF, then the built-in engine.** If
  LibreOffice fails, the built-in engine tries too. For every other pair the
  built-in readers and writers are used, so results do not depend on what is
  installed. Old formats (DOC, ODT, RTF, PPT, ODP) are first turned into DOCX or
  PPTX by LibreOffice.
- **A document cannot inject markup.** Text reaches Typst as quoted strings, and
  the Typst world contains only the generated source and its pictures: no disk,
  no packages.
- **One bad file fails alone.** Each conversion runs behind `catch_unwind` in a
  thread with a large stack, readers limit nesting and unpacked size, and
  LibreOffice is stopped after three minutes.
- **A merge is all or nothing.** When a file fails, nothing is merged: a merged
  document with a page missing is worse than none.

## Shell (`src-tauri`)

`commands.rs` exposes the engine: `capabilities`, `inspect`, `pick_files`,
`pick_folder`, `convert`, `cancel`, `open_result`, `reveal_result` and
`open_sponsor_page`. Only one batch runs at a time. The app opens only files that
it made since it started, and one fixed web page, so the interface cannot be used
to open anything else. Closing the window stops the batch first, so no
half-written file or LibreOffice process stays behind.

## Interface (`ui`)

- `state.rs` holds the `Desk`: the files with their status, the options and the
  running batch. It also decides which files are left out and why.
- `api.rs` is the only module that talks to the shell.
- `flow.rs` computes the threads between the files and the page. Rows have a
  fixed height, so the threads follow from the scroll position and the size of
  the window; only visible rows are drawn, and a list of thousands stays smooth.
- `views/` holds the parts of the window. The threads are decoration: the list
  says the same in words, for people who use a screen reader.
- `i18n.rs` loads the five catalogues in `ui/locales` at compile time. Tests
  check that they have the same keys and placeholders.

The format names are set in Anybody, a font of variable width: each name is
stretched to fill the page. The widths are in `format.rs`.
