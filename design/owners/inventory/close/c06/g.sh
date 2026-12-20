#!/bin/bash
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
for p in "$@"; do echo "== $p"; grep -rn --include='*.rs' -F -- "$p" crates/*/src | grep -v '^crates/forge-tests' | head -10; done
