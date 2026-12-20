#!/bin/bash
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
n=${2:-6}
out=$(grep -rnE --include='*.rs' -e "$1" crates | grep -v '^crates/forge-tests/')
echo "== $1: $(printf '%s' "$out" | grep -c .)"
printf '%s\n' "$out" | head -$n | cut -c1-230
