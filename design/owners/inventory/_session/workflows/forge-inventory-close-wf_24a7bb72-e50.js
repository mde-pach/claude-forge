export const meta = {
  name: 'forge-inventory-close',
  description: 'Close the 17 gaps the inventory critic found, build the one final ledger, sweep new modalities until dry, re-run the critic',
  phases: [
    { title: 'Close', detail: 'one closer per gap or modality, each verified adversarially' },
    { title: 'Ledger', detail: 'canonical concept names, then one record per concept' },
    { title: 'Converge', detail: 'blind sweeps by new modalities until a round is dry' },
    { title: 'Critic', detail: 'is every gap G1-G17 closed' },
  ],
}

const ROOT = '/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
const INV = '/private/tmp/claude-503/s/086674814698/scratchpad/inv'
const GROUPS = ['g01-paths-state','g02-documents','g03-model','g04-tools','g05-servers','g06-output','g07-session','g08-packs-apply','g09-code-cli','g10-tests','g11-pack-data','g12-spec-docs']
const FAMILIES = 'paths-files, state-cache, git-change-turn, documents-config, units-placement, project-facts, conditions-plan, tool-run, tool-resolution-provision, servers, notes-text-output, report-status, guard-commands, hooks-session, capabilities, packs-loading-model, apply-writing, ecosystems, extensions, sdk, cli-composition, other, test-harness, tests, pack-data, spec, docs-ci'
const GROUP_FAMILIES = 'g01: paths-files, state-cache, git-change-turn; g02: documents-config; g03: units-placement, project-facts, conditions-plan; g04: tool-run, tool-resolution-provision; g05: servers; g06: notes-text-output, report-status; g07: guard-commands, hooks-session, capabilities; g08: packs-loading-model, apply-writing; g09: ecosystems, extensions, sdk, cli-composition, other; g10: test-harness, tests; g11: pack-data; g12: spec, docs-ci'

const COMMON = `You are part of a COMPLETE inventory of Forge, a Rust CLI, done so that the coming rework is the last one: the codebase must end state of the art, with exactly one owner per concept and nothing left behind. Two earlier reworks missed things because they sampled, accepted "different contract" excuses, and closed items "done in part". Do not repeat that: be exhaustive and literal. Never sample: every item of your list gets a verdict.

Repository (READ ONLY, never modify, never run cargo or tests): ${ROOT}
Your only writable place: ${INV} (write with the Write tool or a shell heredoc; python3 and jq are available).
Read ${ROOT}/ARCHITECTURE.md first: its layers, "Owns" table, Invariants 1-8 (INV1..INV8) and ALL its design rules (DR1..DR16) are the bar.
State of the inventory so far: ${INV}/p1/<batch>.jsonl (rows: one per function, type, pack file, spec item) and p1/<batch>.findings.jsonl; ${INV}/fam/<group>.json (merged ledgers per group), ${INV}/ver/<group>.json (adversarial verdicts on them), ${INV}/conv/fresh-r0..r2.json (blind-sweep finds), ${INV}/critic.md (the gaps G1-G17 you are closing; read the section of your gap).

Vocabulary:
- A CONCEPT is what code decides, computes or produces, named as a short lowercase noun phrase of the question it answers or the thing it makes, in Forge's own words ("unit holding a path", "shell quoting of a word"). Two functions answering the same question get the SAME concept name even if they answer it differently.
- FAMILY is one of: ${FAMILIES}.
- KIND: owner, delegate, copy (give same_as), local, glue, dead, test.
- Two implementations answering the same question for the same input are COPIES whatever their comments say; if they answer differently for some input, that is a DIFFERENCE: state the input and both answers.
Finding codes (ONLY these): DUP, INV1..INV8, DR1..DR16, DEAD, SIZE, DOC, VIS, ERR, LIT, KNOB, COMPAT, NAME, PERF, RACE, GAP (a spec item or approved design with no implementation or no test), DRIFT (an approved design or ADR the code departed from). Severity: defect (observable wrong behaviour: give the input), drift (copies agree today but nothing keeps them so), smell.
Finding line format (JSONL): {"code":"…","family":"…","concept":"…","at":"crates/…:line","others":["path:line"],"what":"…","evidence":"quoted code","severity":"defect|drift|smell","input":"for a defect","verdict":"confirmed","gap":"G<n>"}. Paths are repository-relative and normalised (no ".."). Only write findings you confirmed by reading the code; an item you judged fine gets a row in your items file, not a finding.`

const CLOSE_SUMMARY = {
  type: 'object',
  properties: {
    key: { type: 'string' },
    items_expected: { type: 'integer' },
    items_done: { type: 'integer' },
    findings: { type: 'integer' },
    defects: { type: 'array', items: { type: 'string' }, description: 'one line each: path:line, what goes wrong, for which input' },
    open: { type: 'array', items: { type: 'string' }, description: 'anything you could not settle, with why; should be empty' },
  },
  required: ['key', 'items_expected', 'items_done', 'findings', 'defects', 'open'],
}

const OUT = k => `Write every judged item to ${INV}/close/${k}.items.jsonl (one line per item of your list: {"item":"…","verdict":"…","why":"…","evidence":"path:line + quoted code"}) and every finding to ${INV}/close/${k}.findings.jsonl in the finding line format. New concept rows (for code that had no row) go to ${INV}/close/${k}.rows.jsonl in the p1 row format ({"id"|"type"|"file":…,"concept":…,"family":…,"kind":…,"same_as":[…],"note":…}). Before returning, check BY COMMAND that every item of your list has exactly one line in the items file.`

const CLOSERS = [
  { key: 'c04-pairs', gap: 'G4', task: `The ${INV}/_multi_owner_unledgered.txt pairs (concept TAB places): 28+ concepts with two "owner" rows in different files. For each pair read both sides fully and judge: copy (same question re-decided: a DUP finding, with every input where they differ), delegate (one calls the other: fine), or false owner (they answer different questions: rename the concept of one). Search the repository for a third implementation of each.` },
  { key: 'c05-unsure-a', gap: 'G5', task: `The unsure verdicts in ${INV}/gaps/unsure-1.txt (group g07, mostly never read). For each, find the claim in ${INV}/fam/g07-session.json, read EVERY implementation it names in full, and settle it: confirmed (with the input and both answers) or refuted (with the reason). "Not read" is not allowed.` },
  { key: 'c05-unsure-b', gap: 'G5', task: `The unsure verdicts in ${INV}/gaps/unsure-2.txt (groups other than g07). For each, find the claim in ${INV}/fam/<group>.json, read EVERY implementation it names in full, and settle it: confirmed (with the input and both answers) or refuted (with the reason).` },
  { key: 'c06-items', gap: 'G6a,c,d,e', task: `Items that never got a row. (a) The 129 function definitions in ${INV}/_fn_unlisted.txt (mostly trait method signatures: the ports, e.g. the hook seam forge-app/src/hook/decide/mod.rs:38-100, forge-model ports, forge-sdk traits; plus forge-app/src/apply/round.rs:135 command_line). (c) Types in ${INV}/conv/types.tsv with no row in any p1/*.jsonl (compute the list by command; about 53, e.g. forge-check policy.rs enums, forge-packs same-named types Each x3, Need/Lock/Names/Installed/Decision x2). (d) The lib.rs crate roots of every product crate. (e) crates/forge-capabilities/data/selector.yaml and triggers.yaml. Give each a row (concept, family, kind, same_as after a repository-wide search for other implementations) and findings: ports with more than one implementation of the same concept, port methods nothing calls, same-named types that are parallel models, engine data that duplicates pack data or policy.` },
  { key: 'c06-consts', gap: 'G6b', task: `Every const and static in the product crates (crates/*/src, excluding forge-tests): list them by command (grep -n "^\\s*\\(pub\\(([a-z]*)\\)\\? \\)\\?\\(const\\|static\\) " ), about 362. ${INV}/_consts_unmentioned.txt lists 27 named nowhere in the inventory; do those first, then all others. For each: concept, and findings for LIT (a value that belongs in policy or a table), DUP (the same value or meaning defined in another const, literal, pack file or policy: search for the value AND the meaning), DEAD, VIS. Item = one const.` },
  { key: 'c06-files', gap: 'G6f,G17', task: `Files no batch covered: tests/e2e-cc/**, .config/nextest.toml, .cargo/config.toml, install.sh, npm/stage.mjs, npm/claude-forge/bin/claude-forge.js, python/pyproject.toml, docs/scripts/check-pages.ts and data.ts, every crates/*/README.md, CONTRIBUTING.md, SPECS.md, .qlty/qlty.toml, fixtures/samples/** (check by git grep whether anything outside fixtures/ uses each; DEAD if not), and anything else tracked by git (git ls-files) that is in no ${INV}/lists/*.files and in no lists/*.tsv file column: compute that list by command first and cover it all. Item = one file. Findings: DUP (second copy of a concept, e.g. nextest groups naming spec ids, distribution platform/version logic beside forge-launcher and self_update), DOC (READMEs contradicting code or spec), DEAD. G17: record the DOC finding that ci.yml:40 and scripts/ci/architecture.py:6 name a "schemas" example that does not exist, and compare the descriptions in schemas/*.json with the spec definitions of the 12 file kinds (one item per schema file).` },
  { key: 'c06-adr', gap: 'G6g', task: `Every ADR in ${ROOT}/design/adr (26). Item = one decision of one ADR (split ADRs with several decisions). For each, find the code that implements it and say whether the code follows it today. A departure is a DRIFT finding with the evidence; a decision with no implementation is a GAP finding.` },
  { key: 'c07-err-0', gap: 'G7', task: `Error-handling sites in ${INV}/gaps/err-00.txt (one per line: file:line: code). For each site read the surrounding function and give one verdict: legit (absence is a normal answer, say why), swallowed (an error the user or caller should see is dropped: ERR finding, with the input that hides a failure), defaulted (an error turned into a default value that changes behaviour: ERR finding, with the input and the wrong outcome), duplicate (same fallible read decided elsewhere with different handling: DUP). Item = one site.` },
  { key: 'c07-err-1', gap: 'G7', task: `Same as the err-00 task, for ${INV}/gaps/err-01.txt. For each site: legit, swallowed (ERR), defaulted (ERR) or duplicate (DUP), with the input.` },
  { key: 'c07-err-2', gap: 'G7', task: `Same as the err-00 task, for ${INV}/gaps/err-02.txt. For each site: legit, swallowed (ERR), defaulted (ERR) or duplicate (DUP), with the input.` },
  { key: 'c07-err-3', gap: 'G7', task: `Same as the err-00 task, for ${INV}/gaps/err-03.txt. For each site: legit, swallowed (ERR), defaulted (ERR) or duplicate (DUP), with the input.` },
  { key: 'c08-api', gap: 'G8', task: `The public API surface. Item = one pub use / pub mod / pub item re-exported at a crate root (every crates/*/src/lib.rs, and pub items of pub modules reachable from it). For each, list its users in OTHER crates (grep by path and by name, mind renames and glob imports), and write VIS findings for those no other crate uses (they should be pub(crate) or private), and NAME findings where two crates export different items under the same name.` },
  { key: 'c09-errtypes', gap: 'G9', task: `Error types. Item = one variant of one error type (every enum or struct named *Error or implementing std::error::Error in crates/*/src). For each variant: the failure meaning as a concept, and DUP when another crate's variant means the same failure (merge candidates), DR7 when the error is turned into a string or anyhow before the edge, DR16 per crate (thiserror enums per library crate: forge-cli, forge-ecosystems and forge-tests have no thiserror dependency; check whether that breaks the rule). Also: every message text of a variant duplicated elsewhere.` },
  { key: 'c10-inv', gap: 'G10', task: `Invariants INV1..INV8 of ARCHITECTURE.md, one at a time. Item = one invariant. For each: (1) where it is enforced (clippy.toml, scripts/ci/*.py, a test: name it) or "not enforced"; (2) EVERY violating site in the repository, found by a systematic search you describe (e.g. for INV4: grep crates/ for every tool, language and package name the packs define; for INV5: every way pack code reaches the engine other than forge-sdk), each a finding; or "none, checked by <command>". Invariant 2 lists decisions with one owner: check each named decision has exactly one implementation.` },
  { key: 'c10-dr', gap: 'G10', task: `Design rules DR1..DR16 of ARCHITECTURE.md, one at a time. Item = one rule. For each: where it is enforced or "not enforced", and EVERY violating site found by a systematic search you describe (DR1 parse at load: every regex, glob, template or version parsed after load; DR7 errors typed until the edge; DR12-DR16 in particular were barely checked), each a finding; or "none, checked by <command>". Also map the extra codes the batches used (PACKDUP, PACKDRIFT, ARCHGAP, ENGINE, DOCDRIFT, SPECDUP, SPECCONFLICT, SPECCODE, CIGAP, ARCHWRONG, SPECGAP, TESTHOOK) onto this vocabulary: write ${INV}/close/codes-map.json {extra: canonical}.` },
  { key: 'c11-spec', gap: 'G11', task: `Spec items with no test named after them: ${INV}/_spec_untested.txt (121). For each read the item in ${ROOT}/spec and search crates/*/tests and crates/forge-tests for a test pinning its behaviour under another name. Verdict: definitional (states no behaviour), tested-elsewhere (name the test), untested (a GAP finding with the behaviour that no test pins), or code-missing (GAP: no implementation either).` },
  { key: 'c12-conc', gap: 'G12', task: `Concurrency and lifecycle. Items: every on-disk file or directory Forge writes under its state, cache, tool and project directories (find them via every fs write, rename, create_dir, lock call in crates/*/src), every thread spawn, and every Mutex/RwLock/OnceLock/LazyLock/atomic/static mut. For each file: all writers and readers, whether writes are atomic (temp+rename), which lock guards it, and the race when two hook processes or a hook and a CLI run at once (RACE finding with the interleaving). For each primitive: what it guards and whether a second process would bypass it. Also every lifecycle (server, install, run, turn, review): who starts, who stops, who cleans up; DUP when two places transition the same lifecycle.` },
  { key: 'c13-perf', gap: 'G13', task: `Parse-at-use and per-call cost (DR1 and PERF). Items: every Regex::new, glob compile, template parse, version parse, serde parse of pack data and catalog load in crates/*/src, and every function on the hook path (forge-app/src/hook/**) that reads a file, loads the catalog, computes the plan or spawns a process. For each: is it done at load once, or per call? DR1 finding when pack data is parsed after load; ERR when a failing compile is silently skipped (.ok()?); PERF when the hook path repeats work another step already did in the same process (name both).` },
  { key: 'c14-modules', gap: 'G14', task: `Module structure and naming. Items: (1) every type name defined in more than one module (compute by command over crates/*/src; known: EnvEntry, Fixes, KeyAtom, Lookup, Needs, Preferred, Publish, Replacement, RuleTests, SandboxEntry, Sealed, Side, Stdin, TestDep, ToolOff, Versions, WrittenFile, Each, Need, Lock, Names, Installed, Decision): for each pair, say whether one is the other's wire form, whether the model adds meaning, or whether it is a parallel model (DUP); (2) every module of every crate: its concept in one phrase, and NAME findings for util/support/misc/common-style modules or modules mixing concepts; (3) module dependency direction inside each crate: cycles between sibling modules (DR finding).` },
  { key: 'c15-packs', gap: 'G15', task: `Second full read of crates/forge-packs/src (load/, model/, wire/ and the rest) by a different reader. Read EVERY file in full. Item = one function or type. Compare with the existing rows in ${INV}/p1/p12.jsonl, p13.jsonl, p14.jsonl: for each item, agree or correct the row (wrong concept, missed copy, missed finding). Then write findings the first read missed (DUP, ERR, DR1, VIS, SIZE...).` },
  { key: 'c15-ext', gap: 'G15', task: `Second full read of crates/forge-extensions/src by a different reader. Read EVERY file in full. Item = one function or type. Compare with the existing rows in ${INV}/p1/p09.jsonl: for each item agree or correct it. Then write the findings the first read missed, in particular INV4 (engine code knowing a tool, language or package by name) and copies of engine mechanisms per extension.` },
  { key: 'c15-ts', gap: 'G15', task: `Second full read of ${ROOT}/packs/typescript (all files) by a different reader. Item = one file. Compare with the existing rows in ${INV}/p1/k2*.jsonl for those files; agree or correct. Then findings the first read missed: the same block or reader shape repeated across files (DUP, give all places), files describing the same thing inconsistently, data nothing reads (DEAD), logic the engine should own.` },
]

const VERDICTS = {
  type: 'object',
  properties: {
    key: { type: 'string' },
    checked: { type: 'integer' },
    confirmed: { type: 'integer' },
    refuted: { type: 'integer' },
    unsure: { type: 'integer' },
    missed: { type: 'array', items: { type: 'string' } },
  },
  required: ['key', 'checked', 'confirmed', 'refuted', 'unsure', 'missed'],
}

function verifyPrompt(c) {
  return `${COMMON}

You adversarially verify the work of closer ${c.key} (gap ${c.gap}). Its task was: ${c.task}
Its output: ${INV}/close/${c.key}.items.jsonl, .findings.jsonl and .rows.jsonl.
1. Completeness: check by command that every item of its list has a verdict; list the missing ones in "missed" and judge them yourself.
2. Every finding of severity defect or drift, and every DUP: try to REFUTE it by reading the code. Smells: check at least one in three.
3. Items judged fine (legit, delegate, tested-elsewhere, definitional, none): check at least one in four by reading the code; a wrong "fine" is a missed finding.
Write ${INV}/close/${c.key}.ver.json: {"verdicts":[{"claim":"…","verdict":"confirmed|refuted|unsure","evidence":"path:line + quoted code","why":"…"}],"missed":[finding lines in the finding format]}. "unsure" only with the exact reason the code cannot settle it.
Return the summary.`
}

// ---- Close: every closer, then its verifier (pipeline: no barrier)
phase('Close')
const closed = await pipeline(CLOSERS,
  c => agent(`${COMMON}

You close gap ${c.gap} as closer ${c.key}.
${c.task}
${OUT(c.key)}
Return the summary (key = ${c.key}).`, { label: `close:${c.key}`, phase: 'Close', schema: CLOSE_SUMMARY }),
  (s, c) => s ? agent(verifyPrompt(c), { label: `verify:${c.key}`, phase: 'Close', schema: VERDICTS }).then(v => ({ s, v })) : null,
)
const closeFailed = CLOSERS.filter((c, i) => !closed[i]).map(c => c.key)
if (closeFailed.length) log(`closers with no result: ${closeFailed.join(', ')}`)

// ---- Ledger (barrier: needs everything)
phase('Ledger')
const SOURCES = `Sources, all under ${INV}: p1/*.jsonl and p1/*.findings.jsonl; fam/<group>.json; ver/<group>.json (drop every claim verdict "refuted"; take "missed"); conv/fresh-r*.json (take the confirmed ones); close/*.rows.jsonl, close/*.findings.jsonl, close/*.items.jsonl and close/*.ver.json (drop refuted, take missed); close/codes-map.json (map extra codes onto the vocabulary).`
const NAMES = {
  type: 'object',
  properties: { group: { type: 'string' }, raw_names: { type: 'integer' }, canonical: { type: 'integer' }, merged_examples: { type: 'array', items: { type: 'string' } } },
  required: ['group', 'raw_names', 'canonical', 'merged_examples'],
}
const names = await parallel(GROUPS.map(g => () => agent(`${COMMON}

You canonicalise concept names for group ${g} (families: ${GROUP_FAMILIES}).
${SOURCES}
1. Collect by command every concept name used in any source row or finding whose family belongs to ${g} (and every concept in fam/${g}.json).
2. Cluster them BY MEANING: two names for the same question become one canonical name (short noun phrase, Forge's words). Read code when names are ambiguous. Do not merge different questions.
3. Write ${INV}/final/names-${g}.tsv: raw name TAB canonical name TAB one-line definition of the canonical. Every raw name exactly once (check by command).
Return the summary.`, { label: `names:${g}`, phase: 'Ledger', schema: NAMES })))

const canon = await agent(`${COMMON}

You merge concept names ACROSS groups. Inputs: ${INV}/final/names-g*.tsv (raw TAB canonical TAB definition, one file per group).
The same concept often sits in several groups under different canonical names (known: "shell quoting of a word" under 4 names across g04-g09; paths relative to a repository or unit under about 20 names; locks, timeouts, hashes, fingerprints spread over 4-12 groups; 558 exact names shared by several ledgers).
1. Find every cross-group synonym: start from exact shared names, then keyword families (quote, escape, relative, path, root, lock, timeout, budget, hash, fingerprint, version, glob, match, parse, read, cache, stamp, note, message, status, unit, tool, server, run, turn, config, key, env, install), then the definitions. Do it systematically by command plus judgement; read code when unsure.
2. Write ${INV}/final/canon.tsv: raw name TAB global canonical name TAB home group (where the concept's owner should live) TAB definition. Every raw name of every names file exactly once (check by command).
Return a short text: counts before and after, and the 30 largest merges.`, { label: 'names:global', phase: 'Ledger' })

const LEDGER = {
  type: 'object',
  properties: {
    group: { type: 'string' },
    concepts: { type: 'integer' },
    multi: { type: 'integer' },
    differing: { type: 'integer' },
    findings: { type: 'integer' },
    dropped_refuted: { type: 'integer' },
    unplaced: { type: 'array', items: { type: 'string' } },
  },
  required: ['group', 'concepts', 'multi', 'differing', 'findings', 'dropped_refuted', 'unplaced'],
}
const ledgers = await parallel(GROUPS.map(g => () => agent(`${COMMON}

You write the FINAL ledger records of group ${g}. ${INV}/final/canon.tsv maps every raw concept name to its global canonical name and home group; your concepts are those with home group ${g}.
${SOURCES}
1. Gather, by command, every row, implementation and finding whose concept maps to one of your canonical concepts, from every source (not only your group's files).
2. Write ${INV}/final/ledger-${g}.jsonl: ONE line per canonical concept: {"concept","definition","family","implementations":[{"at":"path:line","kind":"owner|delegate|copy|local|glue|dead|test"}],"owner_now":"path:line or none","owner_should":"crate::module (the lowest crate under the ARCHITECTURE layers that can answer it fully)","status":"single|multi-same|multi-differ|no-owner","differences":[{"input":"…","answers":["at: answer"]}],"findings":[finding lines, deduped: same code and place = one; refuted ones dropped],"enforce":"how the owner becomes the only door: private items, a type only the owner makes, clippy disallowed-methods, or a CI pattern","sources":["p1/p05:123","fam/g04:M12","close/c07-err-1",…]}.
For concepts merged from several names or groups, re-judge owner_should and the differences by reading the code of every implementation.
3. Write ${INV}/final/ledger-${g}.findings-orphans.jsonl for findings whose concept you could not place (should be empty) and list them in "unplaced".
4. Data hygiene: every DUP has its others; every defect has its input (read the code to supply it or downgrade it); paths normalised; same_as pointing to lines in no function get resolved to the item they name.
Return the summary.`, { label: `ledger:${g}`, phase: 'Ledger', schema: LEDGER })))

const assembled = await agent(`${COMMON}

Assemble the final ledger. Inputs: ${INV}/final/ledger-g*.jsonl and their findings-orphans files, ${INV}/final/canon.tsv.
1. Concatenate into ${INV}/final/ledger.jsonl; check every canonical concept of canon.tsv has exactly one record (fix duplicates by merging, missing ones by writing them from the sources).
2. Check every source finding (p1 findings, fam findings, ver missed, conv fresh, close findings and missed) is in some record or explicitly dropped as refuted: write ${INV}/final/unaccounted.jsonl with any that are neither, then place them.
3. Write ${INV}/final/stats.json: concepts, by status, by family, findings by code and severity, defects count, concepts with no enforcement.
Return the stats as text.`, { label: 'ledger:assemble', phase: 'Ledger' })

// ---- Converge: blind sweeps by NEW modalities, deduped against the final ledger, until dry
phase('Converge')
const MODS = [
  'value flow: follow each option of the forge config, each tool-file and rule-file field, and each environment variable Forge reads, from where it is parsed to every place it is used; flag a field interpreted in more than one place, or with different defaults',
  'names and bodies: functions, methods and types with identical or near-identical names across crates and modules, and functions with near-identical bodies (same sequence of calls or the same match arms)',
  'co-change: git log --name-only over the last 400 commits of this repository; pairs of files in different crates or modules that change together often point to one concept split across them: read both and confirm',
  'user-visible outcomes: every message text, exit code, note kind, status line and hook output; where two code paths produce the same user-facing outcome through different code, or the same situation yields different outcomes depending on the entry point',
  'boundaries: every serialisation and deserialisation boundary (hook payloads, JSON on stdin and stdout, state files, MCP, LSP, pack wire, the SDK) and where the same wire shape is parsed or produced twice',
  'discriminations: every match or if on a kind, language, ecosystem, tool name, event name, mode or file extension; where the same discrimination is made in several places (a missing owner of that decision)',
]
const CANDS = {
  type: 'object',
  properties: { modality: { type: 'string' }, candidates: { type: 'array', items: { type: 'object', properties: { concept: { type: 'string' }, implementations: { type: 'array', items: { type: 'string' } }, what: { type: 'string' }, severity: { type: 'string' } }, required: ['concept', 'implementations', 'what', 'severity'] } } },
  required: ['modality', 'candidates'],
}
const FRESH = {
  type: 'object',
  properties: { kept: { type: 'integer' }, confirmed_defect_or_drift: { type: 'integer' }, confirmed_smell: { type: 'integer' }, refuted: { type: 'integer' } },
  required: ['kept', 'confirmed_defect_or_drift', 'confirmed_smell', 'refuted'],
}
const rounds = []
for (let r = 0; r < 3; r++) {
  const mods = r === 0 ? MODS.slice(0, 3) : r === 1 ? MODS.slice(3, 6) : MODS.slice(0, 3)
  const found = (await parallel(mods.map((m, i) => () => agent(`${COMMON}

You sweep Forge by ONE modality only: ${m}.
You get no previous results on purpose. Cover the whole repository for your modality${r === 2 ? ', starting from the last crate in alphabetical order this time' : ''}. Read the code of every candidate before listing it; list every candidate you can confirm (completeness, not a top-N).
Write them to ${INV}/final/sweep-r${r}-${i}.json. Return the schema.`, { label: `sweep:r${r}:${i}`, phase: 'Converge', schema: CANDS })))).filter(Boolean)
  const n = found.reduce((a, f) => a + f.candidates.length, 0)
  const fresh = await agent(`${COMMON}

Candidates from blind sweeps of round ${r}: ${INV}/final/sweep-r${r}-*.json. The inventory is ${INV}/final/ledger.jsonl (plus ${INV}/final/fresh-r*.jsonl of earlier rounds).
For each candidate: is it already in the ledger (same concept and places, possibly under another name: search by places AND by meaning)? For each one that is NOT, read the code and confirm or refute it. Append the confirmed ones to the ledger as new records or as new implementations or findings of an existing record (rewrite ${INV}/final/ledger.jsonl), and list them in ${INV}/final/fresh-r${r}.jsonl.
Return the counts.`, { label: `dedupe:r${r}`, phase: 'Converge', schema: FRESH })
  rounds.push({ round: r, candidates: n, ...(fresh || {}) })
  log(`round ${r}: ${n} candidates, ${fresh ? fresh.confirmed_defect_or_drift : '?'} new defects or drifts, ${fresh ? fresh.confirmed_smell : '?'} new smells`)
  if (fresh && fresh.confirmed_defect_or_drift === 0 && fresh.confirmed_smell === 0) break
}

// ---- Critic
phase('Critic')
const critic = await agent(`${COMMON}

You are the completeness critic, second pass. The first pass is ${INV}/critic.md (gaps G1-G17). Since then: closers in ${INV}/close/ (with .ver.json verifications), the final ledger ${INV}/final/ledger.jsonl with canon.tsv and stats.json, and new sweeps final/sweep-r*.json + final/fresh-r*.jsonl.
For EACH gap G1-G17: closed or not, with the command output that shows it. Then look for gaps the first critic did not name. Also check: refuted claims absent from the ledger; every ledger record with status multi-* has owner_should and enforce; every defect has an input.
Write ${INV}/critic2.md and return the list of gaps still open, each with what would close it (empty if none).`, { label: 'critic2', phase: 'Critic' })

return {
  close: closed.map((x, i) => x ? { key: CLOSERS[i].key, expected: x.s.items_expected, done: x.s.items_done, findings: x.s.findings, defects: x.s.defects.length, open: x.s.open.length, checked: x.v && x.v.checked, refuted: x.v && x.v.refuted, unsure: x.v && x.v.unsure, missed: x.v && x.v.missed.length } : { key: CLOSERS[i].key, failed: true }),
  names: names.map((x, i) => x ? { group: x.group, raw: x.raw_names, canonical: x.canonical } : { group: GROUPS[i], failed: true }),
  canon,
  ledgers,
  assembled,
  rounds,
  critic,
}
