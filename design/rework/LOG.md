# Rework log

Newest last. Each entry: what was done, by whom (me / agent), what's next. Decisions are in [PLAN.md](PLAN.md).

## 2026-12-05

- Created branch `forge/rework` from `main` (3525c260). `cargo clean` of the shared target (13 GB; disk was at 95 %).
- Audits copied to `design/audit/`; `spec/notes/` moved to `design/notes/`; the old spec moved to `design/old-spec/`
  as reference material only (deleted at R5).
- Wrote `design/rework/PLAN.md` (decisions D1–D7, triage, concept model, vocabulary, pack format v2, crate map,
  design rules, test and spec rules, checklist).
- Next: R0 — spec chapters written in parallel by agents from PLAN.md, then a consistency review.
