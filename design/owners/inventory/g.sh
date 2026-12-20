#!/bin/bash
# usage: g.sh pattern [n]
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
echo "== $1"
/usr/bin/grep -rn --include="*.rs" -- "$1" crates | /usr/bin/grep -v "^crates/forge-tests" | /usr/bin/grep -v "/tests/" | head -${2:-12}
