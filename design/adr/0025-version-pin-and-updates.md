# 25. The lock pins the version; self update owns the install

Status: accepted (2026-12-05)

## Context
`forge.yaml` carried a `forge:` version, nothing moved a project's pin forward, and `self update` guessed how
Forge had been installed.

## Decision
The record (`forge.lock`) alone pins the Forge version; `forge.yaml` has no version key. `forge self update`
replaces the install, recognised by the place of its own executable (12.38), never by a file an installer leaves;
`forge apply --upgrade` moves the pin to the installed version. Neither does the other's job. Every
command, `serve` included, goes through the version launcher.

## Consequences
A team runs the same Forge per commit; updating is two explicit steps.
