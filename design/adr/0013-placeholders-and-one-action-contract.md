# 13. Actions get context only through placeholders and one typed contract

Status: accepted (R0, 2026-12-05)

## Context
Pack shell scripts read `FORGE_*` variables and called `forge_*` shell helpers; engine functions and pack
extensions each had their own calling convention.

## Decision
A shell action receives Forge's values only as shell-quoted placeholders (`{files}`, `{base}`, `{tmp}`,
`{role:x}`, `{fact:x}`, `{op:t/o}`; 04.73); no environment variable or helper library. Engine functions and pack
extensions take one action request and return one action response (08.56–08.61) holding only what the action
declared; accept entries are applied by the run, never by the action.

## Consequences
Every action's inputs are visible in its definition and testable. R4 rewrites the ≈20 pack scripts that used
helpers into placeholders, `keys` enforcements or pack extensions.
