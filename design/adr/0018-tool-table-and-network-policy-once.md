# 18. Tool resolution and network policy are fixed once

Status: accepted (2026-12-05)

Superseded in part: resolutions are made per process and never stored; a child Forge process resolves again (06.32).

## Context
Tools were re-resolved per call, `FORGE_TOOL_DOWNLOAD` was passed down to children, and the process PATH was
mutated, so one run could see different executables.

## Decision
A tool is resolved at most once per (tool, unit) per run (06.11) and written to the run scratch directory, where
child Forge processes read it (06.32). The network policy is decided once per invocation from a table (06.96); no
env flag passes it on and PATH is never changed.

## Consequences
Every enforcement, reader, audit and server of a run agrees on each executable. After-edit runs never download.
