# Privacy

Lumora Convert exists for files that must not leave the computer. This page says
what that means in practice, where its limits are, and how to check it.

## What the app does not do

- It contains no networking library and opens no connection.
- It does not check for updates. New versions are on the
  [releases page](https://github.com/TrungPQ15/lumora-convert/releases).
- It has no telemetry, crash reports or account.
- It writes nothing into your documents about you or your computer beyond what
  the source file already contained.

## What it stores

- The results, where you ask for them.
- Your language, target format, paper size, merge and LibreOffice choices, in the
  app's own browser storage. File names and folders are not remembered.
- Temporary copies while LibreOffice works, in a private folder that only your
  user can read. They are removed as soon as the file is converted. If the
  computer loses power meanwhile, the system's temporary folder may keep them.

## Check it yourself

`scripts/check-offline.sh` lists every library in the app for each system and
fails when one can open a connection. It runs on every pull request. To see it
from the outside, block the app in your firewall, or watch it:

```sh
# Linux: prints every internet connection the app and LibreOffice try to open
strace -f -e trace=connect lumora-convert-app 2>&1 | grep AF_INET
```

The one thing you may see is LibreOffice asking the print service on your own
computer (`127.0.0.1`, port 631) which printers there are.

## Limits

- **The window** is drawn by the web view of your system: WebView2 on Windows,
  WebKit on macOS and Linux. The app's content security policy allows only its
  own files, so the interface cannot load anything from the internet. The web
  view itself is part of the operating system and follows that system's settings,
  such as diagnostic data in Windows.
- **LibreOffice** is a separate program. The app starts it with macros off, with
  links to other files not updated, and with its network traffic sent to a closed
  port on your own computer. These settings reduce what a hostile document could
  do; they are not a sandbox. Switch LibreOffice off under **Options** to do
  without it.
- **Links inside documents** are copied to the result. The app never opens them,
  but a PDF reader may when you click one.
- **Support the project**, under **Options**, opens the sponsor page on GitHub in
  your browser when you press it. The app gives the address to your system and
  opens no connection itself. It is the only web page the app can open.
- **Cloud folders.** If you save into a folder that OneDrive, iCloud or a similar
  service copies, that service uploads the result.
