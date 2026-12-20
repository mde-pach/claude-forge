#!/bin/bash
# usage: g16.sh pattern [n]  -- grep crates outside forge-tools/src and forge-tests
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
grep -rn --include='*.rs' -e "$1" crates | grep -v "^crates/forge-tests" | grep -v "^crates/forge-tools/src" | head -${2:-6} | cut -c1-220
