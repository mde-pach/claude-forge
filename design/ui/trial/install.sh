#!/bin/sh
# Installs this branch's Forge as `forge` and `claude-forge` in ~/.local/bin (what a release installer would do).
set -eu
W=$(cd "$(dirname "$0")/../../.." && pwd)
mkdir -p "$HOME/.local/bin"
ln -sf "$W/target/forge-test/claude-forge" "$HOME/.local/bin/claude-forge"
ln -sf "$W/target/forge-test/claude-forge" "$HOME/.local/bin/forge"
echo "Forge installed: $(claude-forge --version 2>/dev/null || echo "open a new terminal, then run: forge --version")"
