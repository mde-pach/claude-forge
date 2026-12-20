#!/bin/bash
cd /Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui
while IFS= read -r line; do
  [ -z "$line" ] && continue
  name="${line%%::*}"; pat="${line#*::}"
  echo "=== $name"
  git grep -n -E "$pat" -- 'crates/*/src/**' 'install.sh' 'npm/**' 'python/**' '.github/**' 'Cargo.toml' | grep -v "^crates/forge-tests" | head -n 7 | cut -c1-210
done
