#!/bin/sh
# Adds a rule to the demo pack after the first apply: the next apply lists it as new (10.77, 10.78).
set -eu
DEMO="${1:-$HOME/project/forge-ui-demo}"
cat > "$DEMO/.forge/packs/demo/rules/no-print.yaml" <<'YAML'
description: Code logs instead of printing.
scope: {files: ["**/*.py"]}
enforce:
  - grep: {pattern: "^\\s*print\\("}
tests:
  match: [{files: {a.py: "print(1)\n"}}]
  no_match: [{files: {a.py: "log(1)\n"}}]
YAML
cd "$DEMO" && git add -A && git commit -qm "A new rule: no print" && echo "added demo/no-print"
