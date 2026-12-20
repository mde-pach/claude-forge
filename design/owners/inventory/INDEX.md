# Forge full inventory: where everything is

Repository state read: forge-ui worktree, commit 7c3c5a72. Dates: 2026-12-14 to 2026-12-18.
This folder is a complete copy of the inventory's working folder plus the workflow records. It is untracked in git:
a `git clean -fdx` would erase it. Plan built from it: ../plan/index.html (https://claude.ai/artifact/VrzJPm1duqfrnV6aZ4MMKz).

## Start here
- final/ledger.jsonl — THE result: one record per concept (7,103). Fields: concept, definition, family, implementations[{at,kind}], owner_now, owner_should, status (single|multi-same|multi-differ|no-owner), differences[{input,answers}], findings[], enforce, sources[].
- final/canon.tsv — raw concept name -> canonical concept, home group, definition (every name any agent used).
- final/stats.json, final/accounting.json — counts; where each of the 5,553 source findings ended up.
- ../plan/work.json — the 1,587 records that need rework, by step.

## Run 1 (wf_f5088382-43f): read, merge, verify, sweep, critic
- lists/<batch>.files|.tsv — what each of the 29 batches had to cover (p00-p16 product, h17 harness, t18-t21 tests, k22-k26 packs, s27 spec, d28 docs/CI).
- p1/<batch>.jsonl — one row per function, type, pack file or spec item; p1/<batch>.findings.jsonl — findings.
- fam/<group>.json|.md — merged ledgers of the 12 groups g01-g12; ver/<group>.json — adversarial verdicts.
- conv/r<round>-<i>.json — blind sweeps; conv/fresh-r*.json — new finds after dedupe; conv/types.tsv.
- critic.md + _*.txt — first completeness critic (gaps G1-G17) and its evidence lists.

## Run 2 (wf_24a7bb72-e50): close G1-G17, final ledger, sweeps, critic 2
- gaps/ — inputs prepared for the closers (error sites err-00..03, unsure lists).
- close/<key>.items|findings|rows.jsonl + .ver.json — the 22 closers (c04 pairs ... c15 second reads) and their verifiers; close/codes-map.json.
- final/names-<group>.tsv, final/canonwork/ — concept-name canonicalisation.
- final/ledger-<group>.jsonl — per-group ledgers before assembly.
- final/sweep-r*.json, final/fresh-r*.jsonl — new-modality sweeps and what they added.
- critic2.md + critic2/ — second critic (open: G1 never converges; N1-N6).

## Run 3 (wf_01d69690-383): ledger fix
- final/patches/f*.jsonl — fixers' ops; ver-*.jsonl — verifier rejections/corrections; apply.log — every applied op and conflict.
- final/ledger.before-fix.jsonl, canon.before-fix.tsv, stats.before-fix.json — the ledger before the fix.

## Everything else
- Other top-level files and folders (work*, w5, r12, sw*, v06, c08 ...) — agents' own scripts and intermediate lists, kept as found.
- _session/workflows/*.js — the three workflow scripts; wf_*.json — run records; wf_*.journal.jsonl — every agent's returned result; wf_*.transcripts.tgz — every agent's full transcript (prompts, tool calls, reasoning outputs).
- _session/scratch/ — my own scripts (fix/apply etc.) from the session scratchpad.
- _session/main-transcript.jsonl.gz — this conversation's transcript.
- RESUME.md — how runs were restored and resumed.
