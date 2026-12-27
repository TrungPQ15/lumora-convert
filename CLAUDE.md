# Claude Code guide: lumora-convert

@AGENTS.md

## Validation

Run the smallest relevant subset of the commands in
[CONTRIBUTING.md](CONTRIBUTING.md#development) and report the results.
Documentation-only changes need no build.

For interface changes, check the real app (`cargo tauri dev`, or
`scripts/smoke-test.sh` on Linux) in light and dark themes and at least two
languages. A browser with a mocked `window.__TAURI__` is fine for a first look,
but it does not apply the content security policy.

## Never without an explicit request

- `git commit`, `git push`, or opening and merging pull requests. Leave changes
  for human review.
- Pushing to `develop`, `staging` or `main` directly, or changing rulesets.
- Publishing releases or signing installers.
