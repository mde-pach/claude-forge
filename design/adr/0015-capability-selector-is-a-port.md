# 15. The capability selector is a port configured by data

Status: accepted (2026-12-05)

Superseded in part: tests never call the real selector and no answer is kept; they run against a selector they serve
themselves (02.63, 05.62). This replaces the last sentence of the Decision and of the Consequences.

## Context
The capability engine had a vendor client, model and endpoint in Rust, its model pinned in the project lock,
and the service decided selection itself, untestable without it.

## Decision
The selector is a port. Its protocol, endpoint, model, key variable and timeout are a selector configuration
(Forge ships a default; the person may replace it at `<config>/selector.yaml`). It returns a value per statement;
Forge applies thresholds (05.19). Capability tests call it for real in the one test run; answers are kept in
`<cache>/selector/` keyed by the hash of the whole call (05.64).

## Consequences
Selection policy is engine code with tests; vendors change by data. A changed input always makes a real call.
