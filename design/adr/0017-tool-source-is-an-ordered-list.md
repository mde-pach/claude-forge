# 17. A tool's source is an ordered list of kinds

Status: accepted (2026-12-05)

Superseded in part: a `project` entry also yields the tool of the unit's environment when that environment is outside
the repository, with provenance `environment` (06.17).

## Context
Where a tool's executable came from was decided by `runner`, `pinned`, `fallback`, `verified`, `present` and a
path-prefix test, with special cases per tool.

## Decision
`source` lists entries of three kinds, `project`, `pinned`, `path`, tried in order; the first that yields an
executable wins and its provenance is kept with it (06). A `project` entry never yields an executable outside the
repository. No cache root is fatal at startup; there is no `uvx` fallback. Single-tool fields become properties of
their concepts (substitutes with `when`, `version.cached`, `source.runtime`).

## Consequences
Tools that used a machine copy list `[project, path]` explicitly (decided per tool).
