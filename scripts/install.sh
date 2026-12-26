#!/bin/bash
# Builds t3fleet and installs it as /Applications/t3fleet.app, replacing a running copy (or
# t3boat, which it takes over from: same MCP port, and it adopts t3boat's machines on first start).
set -euo pipefail
cd "$(dirname "$0")/.."
bun install --frozen-lockfile
bun run build
app=apps/desktop/src-tauri/target/release/bundle/macos/t3fleet.app
for name in t3fleet t3boat; do
  osascript -e "tell application \"$name\" to quit" >/dev/null 2>&1 || true
done
sleep 2
rm -rf /Applications/t3fleet.app /Applications/t3boat.app
cp -R "$app" /Applications/
open /Applications/t3fleet.app
echo "installed /Applications/t3fleet.app"
