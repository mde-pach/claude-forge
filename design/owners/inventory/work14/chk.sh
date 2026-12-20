#!/bin/bash
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
while IFS='|' read -r name pat n; do
  [ -z "$name" ] && continue
  res=$(grep -rnE "$pat" crates/ --include='*.rs')
  c=$(printf "%s" "$res" | grep -c . )
  echo "== $name: $c"
  printf "%s\n" "$res" | head -${n:-3}
done
