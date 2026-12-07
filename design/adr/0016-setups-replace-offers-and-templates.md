# 16. Setups replace offers and init templates

Status: accepted (R0, 2026-12-05)

## Context
Offers, `forge init` templates and raw `run:` steps were three ways to change project files, with their own
consent, recording and undo stories.

## Decision
One kind, the setup: actions through tool operations or templates (no raw `run:`), `when` judged per unit,
proposed by `forge apply` (no `forge setup`). Once accepted its changes are the project's and unrecorded; declining
writes `off` with a reason to `forge.yaml`. The one exception is the include setup: its line is then owned, recorded
`included`, and `forge remove` takes it out.

## Consequences
Setups never depend on Forge to be undone, except the include line, which points at a file Forge owns.
