#!/bin/sh
# Builds the Forge UI demo project from scratch: a small Python shop on black, mypy, isort, Pydantic 1 and Django 4,
# with a project pack `demo` (a grep rule and a deploy ask). Run it again to start over.
set -eu
DEMO="${1:-$HOME/project/forge-ui-demo}"
rm -rf "$DEMO"
mkdir -p "$DEMO/shop" "$DEMO/.forge/packs/demo/rules" "$DEMO/.forge/packs/demo/policies"
cd "$DEMO"
git init -q

cat > pyproject.toml <<'TOML'
[project]
name = "shop"
version = "0.1.0"
requires-python = ">=3.11"
dependencies = ["django>=4.2,<5", "pydantic>=1.10,<2"]

[project.optional-dependencies]
dev = ["black>=24", "mypy>=1.10", "isort>=5"]

[tool.black]
line-length = 100

[tool.mypy]
strict = true
TOML

: > shop/__init__.py
cat > shop/models.py <<'PY'
from pydantic import BaseModel


class Item(BaseModel):
    name: str
    price: int

    class Config:
        allow_mutation = False
PY

cat > .forge/packs/demo/pack.yaml <<'YAML'
description: The demo project's own rules.
YAML
cat > .forge/packs/demo/rules/no-todo.yaml <<'YAML'
description: No TODO is left in the Python files.
scope: {files: ["**/*.py"]}
enforce:
  - grep: {pattern: TODO}
tests:
  match: [{files: {a.py: "# TODO later\n"}}]
  no_match: [{files: {a.py: "x = 1\n"}}]
YAML
cat > .forge/packs/demo/policies/deploy.yaml <<'YAML'
description: Deploying needs a yes.
review: Does the request ask for a deploy?
guards:
  - decision: ask
    command: {name: [deploy]}
    reason: Deploying to production needs a yes.
tests:
  match: ["deploy prod"]
  no_match: ["ls"]
YAML

git add -A
git commit -qm "A small shop"
echo "demo project ready: $DEMO"
