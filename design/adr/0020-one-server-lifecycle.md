# 20. One server lifecycle, switch and start command

Status: accepted (2026-12-05)

Superseded in part: the type service runs once per repository, on `<cache>/types/<repo-id>.sock` (06.124).

## Context
The type service, the LSP hub and MCP servers each had their own start command, idle and restart numbers, and
switch (`FORGE_TYPES`, …).

## Decision
Every server follows one supervision lifecycle and one table of numbers (06.117). `FORGE_SERVERS=off` (env only)
switches every server off. One hidden command starts them: `forge serve types|lsp|mcp`, through the version launcher.
The type service is per unit (`<cache>/types/<repo-id>-<unit>.sock`).

## Consequences
A new server kind adds a row to the server kinds, not a lifecycle. `forge types` stays for type questions.
