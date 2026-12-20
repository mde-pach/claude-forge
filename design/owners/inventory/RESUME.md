# Resuming the inventory

Paused 2026-12-16 during round 1 of the blind sweeps (Converge). Done: read (29 batches, 100%), merge + verify (12 groups), sweep round 0 + dedupe.

1. Restore the working folder the workflow's prompts name:
   mkdir -p /private/tmp/claude-503/s/086674814698/scratchpad/inv && cp -R design/owners/inventory/{p1,lists,fam,ver,conv} /private/tmp/claude-503/s/086674814698/scratchpad/inv/
2. Resume: Workflow({scriptPath: "<session>/workflows/scripts/forge-full-inventory-wf_f5088382-43f.js", resumeFromRunId: "wf_f5088382-43f", args: <the 29 batches>}).
   Read, merge, verify and round 0 come back from cache; sweeps rounds 1-2 and the critic run live.

## Second run (2026-12-16): closing the critic's gaps

Run 1 (wf_f5088382-43f) finished: read, merge, verify, 3 sweep rounds, critic. critic.md lists G1-G17 (not complete).
Run 2 closes them: workflows/scripts/forge-inventory-close-wf_24a7bb72-e50.js, run wf_24a7bb72-e50, no args.
Phases: Close (22 closers + verifiers -> inv/close/), Ledger (inv/final/names-*, canon.tsv, ledger-*.jsonl, ledger.jsonl, stats.json), Converge (inv/final/sweep-r*, fresh-r*), Critic (inv/critic2.md).
Inputs it needs besides run 1's outputs: inv/gaps/ (err-00..03.txt, unsure-1/2.txt) and inv/_*.txt — all backed up here.
Restore: mkdir -p <inv> && cp -R design/owners/inventory/{p1,lists,fam,ver,conv,gaps,close,final} <inv>/ && cp design/owners/inventory/{critic.md,_*.txt} <inv>/
Resume: Workflow({scriptPath: <session>/workflows/scripts/forge-inventory-close-wf_24a7bb72-e50.js, resumeFromRunId: "wf_24a7bb72-e50"}).

### Paused 2026-12-17 (second run)
Done: Close (44/44), names per group (12/12), global names (canon.tsv), final ledger g01-g06.
Still to run: final ledger g07-g12 (were cut off, rerun from scratch), assemble, converge sweeps, critic2.
Resume as above (restore close/ and final/ too); the done calls come back from cache.

## Third run (2026-12-18): ledger fix, then plan
Run 2 done (critic2.md: G1 sweeps never converge; ledger correctness items N1-N6). Owner chose: fix the ledger, no more blind sweeps; completeness comes from a CI gate per concept in the rework; mechanical gaps (pub surface, error sites) go to lints.
Run 3: workflows/scripts/forge-ledger-fix-wf_01d69690-383.js, run wf_01d69690-383, no args. Patches in inv/final/patches/; apply rewrites final/ledger.jsonl (backup ledger.before-fix.jsonl).
