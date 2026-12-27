# Third-party licences

Lumora Convert is under the [MIT licence](../LICENSE). It includes work by
others:

| Part                                      | Used for                         | Licence                                              |
| ----------------------------------------- | -------------------------------- | ---------------------------------------------------- |
| [Anybody][anybody] (reduced to A–Z)       | Format names in the window       | [SIL Open Font License 1.1](Anybody-OFL.txt)         |
| [Lucide](https://lucide.dev) icon paths   | Icons                            | ISC                                                  |
| [Typst](https://github.com/typst/typst)   | Laying out PDF pages             | Apache 2.0                                           |
| [Typst assets][assets]                    | Fonts embedded in generated PDFs | Listed in that repository's `NOTICE`                 |
| [Tauri](https://github.com/tauri-apps)    | Desktop window                   | Apache 2.0 or MIT                                    |
| [Leptos](https://github.com/leptos-rs)    | Interface                        | MIT                                                  |

The other Rust crates are under MIT, Apache 2.0, BSD, ISC, Zlib, Unicode or
similar permissive licences. `cssparser`, `cssparser-macros`, `selectors`,
`dtoa-short` and `option-ext` are under the Mozilla Public License 2.0 and used
unchanged; their source is on [crates.io](https://crates.io).

LibreOffice is not part of the app. When it is installed on the computer, the
app starts it as a separate program.

To list every crate with its licence:

```sh
cargo metadata --format-version 1 | jq -r '.packages[] | "\(.name) \(.version) \(.license)"' | sort
```

[anybody]: https://github.com/Etcetera-Type-Co/Anybody
[assets]: https://github.com/typst/typst-assets
