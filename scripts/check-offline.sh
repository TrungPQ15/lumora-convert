#!/usr/bin/env bash
# Fails when the desktop app would contain a crate that can talk to a network,
# on any system we build for. "Your files never leave your computer" should be
# something the build proves, not something the README promises.
set -euo pipefail
cd "$(dirname "$0")/.."

forbidden='^(ureq|reqwest|hyper|hyper-util|isahc|curl|curl-sys|attohttpc|minreq|surf|h2|h3|quinn|tiny_http|tungstenite|tokio-tungstenite|rustls|native-tls|openssl|openssl-sys|hickory-resolver|socket2|tauri-plugin-(http|updater|upload|websocket|localhost))$'
targets=(x86_64-unknown-linux-gnu x86_64-pc-windows-msvc x86_64-apple-darwin aarch64-apple-darwin)

failed=0
for target in "${targets[@]}"; do
  crates=$(cargo tree --locked -p lumora-convert-app -e normal --target "$target" --prefix none --format '{p}' | cut -d' ' -f1 | sort -u)
  # An empty list would mean that nothing was checked.
  grep -qx tauri <<<"$crates" || { echo "could not list the crates for $target" >&2; exit 1; }
  if found=$(grep -E "$forbidden" <<<"$crates"); then
    echo "$target contains networking crates:" $found >&2
    failed=1
  fi
done

# The engine and the shell open no socket themselves, and neither does the page.
if grep -rnE 'std::net|tokio::net|TcpStream|UdpSocket|XmlHttpRequest|WebSocket|fetch_with' crates/*/src src-tauri/src ui/src; then
  echo "source code uses the network" >&2
  failed=1
fi
if grep -oE '"csp": *"[^"]*"' src-tauri/tauri.conf.json | grep -E "https?://[^i]|\*|wss?:"; then
  echo "the content security policy allows the network" >&2
  failed=1
fi

[ "$failed" = 0 ] && echo "No networking code in the app (${#targets[@]} targets)."
exit "$failed"
