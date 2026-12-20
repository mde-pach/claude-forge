#!/bin/zsh
# usage: at.sh file:line [n]
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
for a in "$@"; do f=${a%%:*}; l=${a##*:}; [[ $f != crates/* && $f != packs/* && ! -e $f ]] && f=crates/$f; echo "== $f:$l"; sed -n "${l},$((l+${N:-6}))p" $f; done
