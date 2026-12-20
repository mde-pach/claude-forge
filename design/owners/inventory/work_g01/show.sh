#!/bin/bash
# usage: show.sh N file:line ...
R=/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
n=$1; shift
for a in "$@"; do f=${a%%:*}; l=${a##*:}; s=$((l>3?l-3:1)); e=$((l+n)); echo "=== $a"; sed -n "${s},${e}p" "$R/$f" | cut -c1-200; done
