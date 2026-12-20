#!/bin/bash
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
n=${N:-30}
for p in "$@"; do echo "=== $p"; grep -rn --include='*.rs' -e "$p" crates | grep -v "^crates/forge-tests" | head -$n; done
