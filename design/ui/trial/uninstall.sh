#!/bin/sh
# Takes the trial away: Forge from the demo project, the demo, Forge's state and the two commands.
set -eu
DEMO="$HOME/project/forge-ui-demo"
[ -d "$DEMO" ] && (cd "$DEMO" && claude-forge remove --yes >/dev/null 2>&1 || true)
rm -rf "$DEMO" "$HOME/.local/state/forge" "$HOME/.local/bin/claude-forge" "$HOME/.local/bin/forge"
[ -f "$HOME/.claude/agents/quality-reviewer.md.bak" ] && mv "$HOME/.claude/agents/quality-reviewer.md.bak" "$HOME/.claude/agents/quality-reviewer.md"
echo "Forge and the demo are gone"
