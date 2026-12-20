#!/bin/sh
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
for f in $(cat /private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c15w/b$1.txt); do echo "#### $f"; awk '{print FNR" "$0}' $f; done
