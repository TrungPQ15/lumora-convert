# Lumora Convert

[![develop-ci](https://github.com/TrungPQ15/lumora-convert/actions/workflows/develop-ci.yml/badge.svg?branch=develop)](https://github.com/TrungPQ15/lumora-convert/actions/workflows/develop-ci.yml)
[![Release](https://img.shields.io/github/v/release/TrungPQ15/lumora-convert?sort=semver)](https://github.com/TrungPQ15/lumora-convert/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust 2024](https://img.shields.io/badge/rust-2024_edition-orange.svg)
![Tauri 2](https://img.shields.io/badge/tauri-2-24c8db.svg)

**Turn a pile of different files into one format, without uploading any of
them.** Drop in Word, Excel, PowerPoint, PDF, Markdown, web pages and pictures
together, pick a target such as PDF, and convert them all in one go. Or merge
them into a single PDF.

It is a desktop app for macOS, Windows and Linux, made for documents that must
not be sent to a website: contracts, payslips, medical letters, drafts.

![Six different files being merged into one PDF](docs/screenshots/merging-light.png)

<details>
<summary>More screenshots</summary>

![Converting to DOCX, in the dark theme](docs/screenshots/docx-dark.png)
![The finished batch, in Vietnamese](docs/screenshots/done-vi.png)
![The empty window, in Vietnamese](docs/screenshots/empty-vi.png)

</details>

## What it does

- **Many types in, one type out.** Mix file types freely, or drop a whole
  folder. A file that cannot become the target is marked with the reason; the
  others go ahead.
- **Merge into one PDF.** PDF files in the list are joined in as they are.
- **No networking code.** The app has no update check, no telemetry and no
  account. A check in continuous integration fails if a networking library ever
  enters the build. See [docs/privacy.md](docs/privacy.md).
- **Your originals are safe.** Results never replace a file: a number is added
  when the name is taken. A failed conversion leaves nothing half done.
- **Five languages**: English, Tiếng Việt, 中文, 日本語 and 한국어, in light
  and dark themes.

## Formats

| From                                | PDF, DOCX | MD, HTML, TXT | XLSX, CSV | PNG, JPG, WEBP |
| ----------------------------------- | :-------: | :-----------: | :-------: | :------------: |
| DOCX, PPTX, MD, HTML, TXT           |     ✓     |       ✓       |           |                |
| PDF                                 |     ✓     |       ✓       |           |       ✓        |
| XLSX, XLS, ODS, CSV                 |     ✓     |       ✓       |     ✓     |                |
| PNG, JPG, WEBP, BMP, GIF, TIFF      |     ✓     |               |           |       ✓        |
| DOC, ODT, RTF, PPT, ODP<sup>1</sup> |     ✓     |       ✓       |           |                |

<sup>1</sup> With [LibreOffice](https://www.libreoffice.org) installed.

LibreOffice is optional. With it, PDF files made from Word, Excel and PowerPoint
keep the original layout. Without it, the app lays them out itself: text,
headings, lists, tables and pictures are kept, while charts, headers, footers
and exact positions are not, and those results are marked "Simplified layout".

[docs/formats.md](docs/formats.md) lists what each conversion keeps and loses.

## Install

No source code or build tools are needed. Download the file for your system from
the [releases page](https://github.com/TrungPQ15/lumora-convert/releases) and open it:

| Your system                          | File to download                                        |
| ------------------------------------ | ------------------------------------------------------- |
| Mac with Apple silicon (M1 or newer) | `Lumora.Convert_<version>_aarch64.dmg`                  |
| Mac with an Intel processor          | `Lumora.Convert_<version>_x64.dmg`                      |
| Windows                              | `Lumora.Convert_<version>_x64-setup.exe`, or the `.msi` |
| Ubuntu 24.04, Debian 13 or newer     | `Lumora.Convert_<version>_amd64.deb`                    |
| Fedora, openSUSE                     | `Lumora.Convert-<version>-1.x86_64.rpm`                 |
| Other Linux                          | `Lumora.Convert_<version>_amd64.AppImage`               |

The installers are not signed with a paid developer certificate yet, so the system
asks once before it opens the app:

- **macOS:** drag the app to **Applications** and open it. Close the message, go to
  **System Settings → Privacy & Security** and choose **Open Anyway**.
- **Windows:** choose **More info → Run anyway**.

## Build from source

You need Rust 1.100 or newer, the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system,
the WebAssembly target, Trunk and the Tauri CLI:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk tauri-cli --locked
cargo tauri dev      # run with hot reload
cargo tauri build    # build an installer into target/release/bundle
```

The engine also runs from the command line, which is handy for trying it out:

```sh
cargo run -p convert-core --example convert -- pdf out/ report.docx orders.xlsx
```

## Project layout

```text
crates/convert-types/  Types shared by the engine, the shell and the interface
crates/convert-core/   The engine: readers, document model, writers, LibreOffice
src-tauri/             Tauri shell: window, commands, file dialogs, bundling
ui/                    Leptos interface (WebAssembly), styles, locales
scripts/               Checks that the app is offline and that it starts
docs/                  Architecture, formats, privacy, rules, extending
```

| Read                                         | To                                       |
| -------------------------------------------- | ---------------------------------------- |
| [docs/architecture.md](docs/architecture.md) | see how the pieces fit                   |
| [docs/formats.md](docs/formats.md)           | know what a conversion keeps             |
| [docs/privacy.md](docs/privacy.md)           | check the offline claim yourself         |
| [docs/extending.md](docs/extending.md)       | add a format, a language or an option    |
| [CONTRIBUTING.md](CONTRIBUTING.md)           | send a change, and see how releases work |

## Help and ideas

- Questions and ideas: [Discussions](https://github.com/TrungPQ15/lumora-convert/discussions)
- Bugs: [Issues](https://github.com/TrungPQ15/lumora-convert/issues). Please
  attach a made-up file, never a private one.
- Security: see [SECURITY.md](SECURITY.md)

## Support the project

[![Buy me a coffee](docs/buy-me-a-coffee.svg)](https://github.com/sponsors/TrungPQ15?frequency=one-time)

Lumora Convert is free and open source. If it saves you from uploading a private
document, you can buy me a coffee once,
[sponsor its development](https://github.com/sponsors/TrungPQ15) every month,
star the repository or tell someone who needs it.

## Related

- [lumora-vault-app](https://github.com/TrungPQ15/lumora-vault-app): a private
  AI workspace that answers questions about your own documents.

## License

[MIT](LICENSE). Bundled fonts and libraries keep their own licences, listed in
[licenses](licenses/README.md).
