#!/bin/bash
# usage: g.sh name pattern [n]
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
echo "== $1 ($(grep -rnE "$2" crates/ --include='*.rs' | grep -v "crates/forge-sdk/src" | wc -l))"
grep -rnE "$2" crates/ --include='*.rs' | grep -v "crates/forge-sdk/src" | head -${3:-4}
