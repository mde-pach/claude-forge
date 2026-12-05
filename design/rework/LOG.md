# Rework log

Newest last. Each entry: what was done, by whom (me / agent), what's next. Decisions are in [PLAN.md](PLAN.md).

## 2026-12-05

- Created branch `forge/rework` from `main` (3525c260). `cargo clean` of the shared target (13 GB; disk was at 95 %).
- Audits copied to `design/audit/`; `spec/notes/` moved to `design/notes/`; the old spec moved to `design/old-spec/`
  as reference material only (deleted at R5).
- Wrote `design/rework/PLAN.md` (decisions D1–D7, triage, concept model, vocabulary, pack format v2, crate map,
  design rules, test and spec rules, checklist).
- Next: R0 — spec chapters written in parallel by agents from PLAN.md, then a consistency review.
- R0 started: 6 agents writing spec chapters in parallel (01+07+11+12 · 02+03 · 04+08 · 05 · 06 · 09+10), each also
  writing `design/rework/spec-notes/NN.md` (shared terms, cross-refs, ADR candidates, open questions).
- Meanwhile (me): ADRs 0001–0008 in `design/adr/` (structural rules, engine vs packs, no compat, concept=type, nested
  packs, policies, tests one way, spec is the reference); `ARCHITECTURE.md` (code map, layers, invariants).
- Execution strategy decided for R1–R4: move old crates to `old/crates` (reference only, excluded from the workspace)
  and build the new workspace fresh, contracts first, in waves by layer; behaviour tests written from the spec in
  parallel with the code; pack migration in parallel once the formats are fixed. One shared CARGO_TARGET_DIR.
