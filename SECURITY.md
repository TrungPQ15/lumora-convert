# Security policy

## Reporting a vulnerability

Please report security issues privately through
[GitHub security advisories](https://github.com/TrungPQ15/lumora-convert/security/advisories/new)
rather than in a public issue. You will get an answer within a week. Do not
attach a private document; describe how to build one that shows the problem.

Only the latest release gets fixes.

## What counts

The app opens files that come from other people, so these are in scope:

- a file that makes the app run code, or read or write outside the chosen folder;
- a file that makes the app or LibreOffice, as the app starts it, connect to a
  network;
- a result that replaces or damages an existing file;
- text in a document that is run as markup or script in the window or in a
  result.

A file that only makes its own conversion fail or takes long is a bug; please use
[Issues](https://github.com/TrungPQ15/lumora-convert/issues).

[docs/privacy.md](docs/privacy.md) describes what the app stores and where its
limits are.
