export const meta = {
  name: 'forge-ledger-fix',
  description: 'Last inventory pass: fix the final ledger correctness (refuted claims, split concepts, hidden two-owner concepts, enforce mechanisms) via verified patches',
  phases: [
    { title: 'Fix', detail: 'fixers write patch files, none touches the ledger' },
    { title: 'Verify', detail: 'adversarial check of every patch' },
    { title: 'Apply', detail: 'apply patches in order, regenerate stats, re-run the checks' },
  ],
}

const ROOT = '/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
const INV = '/private/tmp/claude-503/s/086674814698/scratchpad/inv'
const L = `${INV}/final/ledger.jsonl`
const C2 = `${INV}/critic2`

const COMMON = `You are part of the last pass of a complete inventory of Forge, a Rust CLI, made so that the coming rework is the last one: exactly one owner per concept, nothing left behind. Be exhaustive and literal: every item of your list gets a decision; no sampling.
Repository (READ ONLY; never modify, never run cargo): ${ROOT}. Read ${ROOT}/ARCHITECTURE.md for the layers, INV1-8 and DR1-16.
The final ledger is ${L}: one JSON line per concept {"concept","definition","family","implementations":[{"at","kind"}],"owner_now","owner_should","status":"single|multi-same|multi-differ|no-owner","differences":[{"input","answers"}],"findings":[…],"enforce","sources"}. canon.tsv (${INV}/final/canon.tsv) maps raw names to concepts. The second critic's report is ${INV}/critic2.md with evidence lists in ${C2}/. Verdicts: ${INV}/ver/*.json and ${INV}/close/*.ver.json.
DO NOT modify the ledger. Write your decisions as a PATCH: ${INV}/final/patches/<your key>.jsonl, one op per line:
{"op":"drop_finding","concept":C,"match":{"code":…,"at":…},"why":…}
{"op":"drop_difference","concept":C,"input":…,"why":…}
{"op":"merge","into":C,"from":[C2,…],"why":…}  (records of "from" fold into "into"; implementations and findings union)
{"op":"set","concept":C,"fields":{…any record fields…},"why":…}  (status, owner_now, owner_should, enforce, differences, implementations)
{"op":"add_record","record":{…full record…},"why":…}
{"op":"add_finding","concept":C,"finding":{"code","at","others","what","evidence","severity","input"},"why":…}
{"op":"canon","raw":…,"canonical":C,"why":…}
Every "why" cites evidence (path:line + quoted code). Read the code; never decide from names alone. Use python3/jq; write only under ${INV}/final/patches/.`

const SUM = {
  type: 'object',
  properties: { key: { type: 'string' }, items: { type: 'integer' }, decided: { type: 'integer' }, ops: { type: 'integer' }, new_defects: { type: 'array', items: { type: 'string' } }, open: { type: 'array', items: { type: 'string' } } },
  required: ['key', 'items', 'decided', 'ops', 'new_defects', 'open'],
}

const FIXERS = [
  { key: 'f1-refuted', task: `N2: refuted claims still in the ledger. Items: every entry of ${C2}/_c2_refuted_persist.txt and ${C2}/_c2_refuted_diffs.txt, PLUS every verdict "refuted" in ${INV}/ver/*.json and ${INV}/close/*.ver.json (collect by command). For each, find whether the ledger still carries the claim (finding, difference or implementation, possibly reworded or without a source id: search by place AND by input) and emit drop_finding / drop_difference / set ops; where the verdict says the claim is real but of lower severity (e.g. drift not defect), emit a set that corrects the severity rather than a drop. Also: the python pack's untyped-packages setting is declared, shown in spec 07 and docs, and read by nothing (critic2 new defect, ${C2}/findings.jsonl): add it.` },
  { key: 'f2-split-a', task: `N3/G3: concepts still split. ${C2}/_c2_shared_sites.txt lists code sites that are owner or copy in two or more records (304 are owner in one record and copy in another). Take the FIRST HALF of the site lines (split by command, write the half you take to ${INV}/final/patches/f2-a.sites). For each site, read the records that claim it and the code: either the records are the same concept (merge, choose the best canonical name and the owner it should have), or the site legitimately serves two concepts (then fix the kind so a site is owner of at most one concept unless it truly decides both, saying which). Also the named clusters: excluded directories, release URL, quote removal (unquote), lock files opened for a lock, and add "whether a path is strictly below a directory" to canon (canon op).` },
  { key: 'f2-split-b', task: `N3/G3: concepts still split. ${C2}/_c2_shared_sites.txt lists code sites that are owner or copy in two or more records. Take the SECOND HALF of the site lines (split by command; write the half you take to ${INV}/final/patches/f2-b.sites). For each site, read the records that claim it and the code: either the records are the same concept (merge, choose the best canonical name and the owner it should have), or the site legitimately serves two concepts (fix the kind so a site is owner of at most one concept unless it truly decides both, saying which). Do not duplicate merges another fixer would make for the first half: if a merge involves a record only reachable from the first half, still emit it; the apply step dedupes.` },
  { key: 'f3-single', task: `N1: ${C2}/_c2_single_multifile.txt lists 140 records marked "single" whose owners sit in several files. For each read every implementation and judge: layering (one decides, the others are layers of one mechanism: set kinds owner/delegate/glue accordingly), delegate (they call the owner), or copy (re-decide: set status multi-same or multi-differ, list differences with input and each answer, owner_should, enforce). Also ${C2}/_c2_multi_lt2.txt: 38 multi records listing fewer than 2 sites: complete their implementations or correct their status.` },
  { key: 'f4-enforce', task: `Every record with status multi-same, multi-differ or no-owner must carry a CONCRETE enforcement that makes owner_should the only door, checkable by a machine. ${C2}/_c2_multi_nomech.txt lists 325 whose enforce is a placeholder or names no mechanism ("Shared utils", "One rule", "?", "-"); first recompute by command the full set of multi-*/no-owner records whose enforce does not name a concrete mechanism, and cover them all. Allowed mechanisms (name the exact item): (a) visibility: the owner's input or output is a type only the owner can construct (name the type), other implementations become impossible; (b) clippy.toml disallowed-methods / disallowed-types naming the exact std or crate path that copies use (e.g. std::path::Path::strip_prefix outside crate X); (c) a pattern in scripts/ci/architecture.py: a regex forbidden outside the owner's path (give the regex and the allowed path); (d) loader or schema rejection for pack data (name the schema field or loader check); (e) a test that enumerates all sites (name what it enumerates). Prefer (a), then (b), then (c). For pack-data duplicates, name the engine mechanism or shared data that would own it. Emit one set op per record with fields {enforce}.` },
]

phase('Fix')
const fixed = await parallel(FIXERS.map(f => () => agent(`${COMMON}

Your key: ${f.key}. ${f.task}
Before returning, check by command that every item of your list has at least one op or an explicit {"op":"none","item":…,"why":…} line.
Return the summary.`, { label: `fix:${f.key}`, phase: 'Fix', schema: SUM })))

phase('Verify')
const VER = {
  type: 'object',
  properties: { patches: { type: 'array', items: { type: 'string' } }, checked: { type: 'integer' }, rejected: { type: 'integer' }, corrected: { type: 'integer' } },
  required: ['patches', 'checked', 'rejected', 'corrected'],
}
const verified = await parallel([['f1-refuted', 'f3-single'], ['f2-split-a', 'f2-split-b', 'f4-enforce']].map((ks, i) => () => agent(`${COMMON}

You adversarially verify the patches ${ks.map(k => `${INV}/final/patches/${k}.jsonl`).join(', ')}.
For every merge, drop and status change: try to REFUTE it by reading the code (a merge of two different questions, a drop of a claim that is actually true, a copy judged as layering). For enforce ops: check that the mechanism is concrete and would actually stop the copies listed in the record (e.g. a disallowed method that copies do not use stops nothing). Check at least one in two of all other ops.
Write ${INV}/final/patches/ver-${i}.jsonl: one line per op you reject or correct: {"patch":"<key>","line":N,"verdict":"reject|correct","replacement":<op or null>,"why":"evidence"}.
Return the summary.`, { label: `verify:${i}`, phase: 'Verify', schema: VER })))

phase('Apply')
const applied = await agent(`${COMMON}

You apply the patches. This time you MAY write ${L} (back it up first to ${INV}/final/ledger.before-fix.jsonl) and ${INV}/final/canon.tsv, stats.json, accounting.json.
1. Load patches ${INV}/final/patches/f*.jsonl and apply the verifier decisions in ${INV}/final/patches/ver-*.jsonl (reject = skip the op; correct = use the replacement).
2. Apply in this order: f1 (drops), f2-a and f2-b (merges and canon; follow merge chains, dedupe identical merges), f3 (status and kinds), f4 (enforce). When an op names a concept merged away earlier, redirect it to the surviving record. Write every conflict and its resolution to ${INV}/final/patches/apply.log.
3. Regenerate ${INV}/final/stats.json (records, by status, by family, findings by code and severity) and ${INV}/final/accounting.json from the CURRENT ledger.
4. Re-run the critic's checks by command and report each number: refuted claims still present (search every refuted verdict's place and input); multi-*/no-owner records without a concrete enforce; sites that are owner in more than one record; records marked single with owners in several files and no judgement; canonical concepts with not exactly one record; defects without input.
Return a plain report: what changed (counts per op), the check numbers, and anything still open.`, { label: 'apply', phase: 'Apply' })

return { fixed, verified, applied }
