# Contributing

Thank you for helping improve Lumora Convert. Ideas and questions are welcome in
[Discussions](https://github.com/TrungPQ15/lumora-convert/discussions); for a
larger change, start there before writing code.

## Development

You need Rust 1.100 or newer, the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system,
and:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk tauri-cli --locked
cargo tauri dev
```

LibreOffice is optional; its tests are skipped when it is not installed.

Before opening a pull request, run:

```sh
cargo fmt --all
cargo clippy -p lumora-convert-ui --target wasm32-unknown-unknown -- -D warnings
(cd ui && trunk build)
cargo clippy -p convert-types -p convert-core -p lumora-convert-app --all-targets -- -D warnings
cargo test --workspace
scripts/check-offline.sh
```

On Linux, `scripts/smoke-test.sh target/debug/lumora-convert-app` also checks
that the app built with `cargo tauri build --debug --no-bundle` shows its window.

## Branch flow

| Branch    | Holds                      | Receives pull requests from           |
| --------- | -------------------------- | ------------------------------------- |
| `develop` | the next changes           | work branches, and `main` merged back |
| `staging` | the release candidate      | `develop` only                        |
| `main`    | released versions          | `staging` only                        |

1. Branch from `develop`: `feature/<topic>`, `fix/<topic>`, `docs/<topic>`,
   `chore/<topic>`.
2. Open a pull request into `develop`. Squash-merge it once the checks pass.
3. To release, open a pull request from `develop` into `staging`, install and try
   the release candidate built by `staging-cd` on each system, then open one from
   `staging` into `main`. Use merge commits for these two, so the branches share
   history.
4. A new version stays a draft until the installers for every system are attached.
   If one fails, rerun the failed jobs of `main-release`; the last job publishes it.
5. After a release, merge `main` back into `develop` if they differ.

| Workflow           | Runs on                                    | Does                                                             |
| ------------------ | ------------------------------------------ | ---------------------------------------------------------------- |
| `branch-flow.yml`  | pull requests into the three branches      | Fails a pull request that skips a step                           |
| `develop-ci.yml`   | pull requests into and pushes to `develop` | `checks.yml`: format, clippy, offline check, start-up test, secret scan, tests |
| `main-pr-ci.yml`   | pull requests into `staging` and `main`    | The same checks, as the release gate                             |
| `staging-cd.yml`   | pushes to `staging`                        | Builds release-candidate installers for every system, then installs and uses the Windows ones |
| `windows-check.yml` | `staging-cd.yml`, by hand                 | Installs the app on a clean Windows machine, opens it and converts files with it |
| `main-release.yml` | pushes to `main`                           | Prepares `vX.Y.Z` as a draft with semantic-release, attaches the installers, then publishes it to `production` |

## Pull requests

- Keep each pull request to one change. Add a screenshot for interface changes.
- Write titles as [Conventional Commits](https://www.conventionalcommits.org):
  `feat: …`, `fix: …`, `docs: …`, `refactor: …`, `test: …`, `ci: …`, `chore: …`.
  Releases are created from them automatically.
- Code, comments and documentation are written in English.
- Never add a private or copyrighted document as a sample. Build small files in
  the test instead.
- Read [docs/coding-rules.md](docs/coding-rules.md) and
  [docs/extending.md](docs/extending.md).

## Branch rules

[`.github/rulesets`](.github/rulesets) holds one ruleset per long-lived branch. A
maintainer imports each file once under **Settings → Rules → Rulesets → New
ruleset → Import a ruleset**. Each one blocks deleting the branch and force
pushes, and requires a pull request with resolved conversations and the checks
`Branch flow`, `checks / Build` and `checks / Tests`. `develop` accepts squash
and merge commits; `staging` and `main` accept merge commits only.
