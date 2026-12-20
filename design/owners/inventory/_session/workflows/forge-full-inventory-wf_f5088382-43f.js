export const meta = {
  name: 'forge-full-inventory',
  description: 'Complete inventory of Forge: every function, type, pack file and spec item classified by concept; copies and rule violations merged, verified, and swept until dry',
  phases: [
    { title: 'Read', detail: 'one reader per batch: every file read in full, every function and type classified' },
    { title: 'Merge', detail: 'one merger per concept family: clusters concepts across batches' },
    { title: 'Verify', detail: 'adversarial check of each family ledger' },
    { title: 'Converge', detail: 'blind sweeps by other modalities until a round finds nothing new' },
    { title: 'Critic', detail: 'what is missing' },
  ],
}

const ROOT = '/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
const INV = '/private/tmp/claude-503/s/086674814698/scratchpad/inv'
const BATCHES = args

const GROUPS = [
  { key: 'g01-paths-state', families: ['paths-files', 'state-cache', 'git-change-turn'] },
  { key: 'g02-documents', families: ['documents-config'] },
  { key: 'g03-model', families: ['units-placement', 'project-facts', 'conditions-plan'] },
  { key: 'g04-tools', families: ['tool-run', 'tool-resolution-provision'] },
  { key: 'g05-servers', families: ['servers'] },
  { key: 'g06-output', families: ['notes-text-output', 'report-status'] },
  { key: 'g07-session', families: ['guard-commands', 'hooks-session', 'capabilities'] },
  { key: 'g08-packs-apply', families: ['packs-loading-model', 'apply-writing'] },
  { key: 'g09-code-cli', families: ['ecosystems', 'extensions', 'sdk', 'cli-composition', 'other'] },
  { key: 'g10-tests', families: ['test-harness', 'tests'] },
  { key: 'g11-pack-data', families: ['pack-data'] },
  { key: 'g12-spec-docs', families: ['spec', 'docs-ci'] },
]
const FAMILIES = GROUPS.flatMap(g => g.families)

const COMMON = `You are part of a COMPLETE inventory of Forge, a Rust CLI, done so that the coming rework is the last one: the codebase must end state of the art, with exactly one owner per concept and nothing left behind. Two earlier reworks missed things because they sampled, accepted "different contract" excuses, and closed items "done in part". Do not repeat that: be exhaustive and literal.

Repository (READ ONLY, never modify, never run cargo or tests): ${ROOT}
Your only writable place: ${INV} (write files there with the Write tool or a shell heredoc).
Read ${ROOT}/ARCHITECTURE.md first: its layers, "Owns" table, Invariants 1-8 (INV1..INV8) and Design rules 1-11 (DR1..DR11) are the bar.

Vocabulary:
- A CONCEPT is what code decides, computes or produces, named as a short lowercase noun phrase of the question it answers or the thing it makes, in Forge's own words, e.g. "unit holding a path", "repository path of an absolute path", "timeout of a tool run", "shell quoting of a word", "kept codes of a reader". Name the concept, not the function; two functions answering the same question get the SAME concept name even if they answer it differently.
- FAMILY is one of: ${FAMILIES.join(', ')}.
- KIND of an implementation: owner (the one place the concept is decided), delegate (answers by calling the owner), copy (re-decides a concept decided elsewhere, fully or partly: give same_as), local (a helper meaningful only here), glue (wiring), dead (nothing in product calls it), test (test or test support).
- Two implementations that answer the same question for the same input are COPIES even if a comment says "different contract"; if they give different answers for some input, that is a DIFFERENCE (a defect or a drift) and must be stated with the input.
Finding codes: DUP (concept decided in more than one place), INV1..INV8, DR1..DR11, DEAD, SIZE (over about 60 code lines or deep nesting, hard to read), DOC (comment or doc contradicting code), VIS (pub where crate-private suffices), ERR (error silently swallowed or turned into a default), LIT (bare duration, magic number or text literal that belongs in a policy or table), KNOB (env var or option existing only for tests), COMPAT (compatibility or migration code; forbidden), NAME (a name that misleads about what the code does). Severity: defect (observable wrong behaviour: give the input), drift (copies agree today but nothing keeps them so), smell.`

const P1_SUMMARY = {
  type: 'object',
  properties: {
    batch: { type: 'string' },
    items_expected: { type: 'integer' },
    items_written: { type: 'integer' },
    missing: { type: 'array', items: { type: 'string' } },
    concepts: { type: 'integer' },
    copies: { type: 'integer' },
    findings: { type: 'integer' },
    defects: { type: 'array', items: { type: 'string' }, description: 'one line each: file:line, what goes wrong, for which input' },
  },
  required: ['batch', 'items_expected', 'items_written', 'missing', 'concepts', 'copies', 'findings', 'defects'],
}

function readerPrompt(b) {
  const files = `${INV}/lists/${b.id}.files`
  if (b.kind === 'product' || b.kind === 'harness' || b.kind === 'tests') {
    return `${COMMON}

Your batch: ${b.id} (${b.kind}, ${b.files} files, ${b.lines} lines, ${b.fns} functions, crates ${b.crates.join(', ')}).
Files (path TAB lines): ${files}. Functions: ${INV}/lists/${b.id}.tsv (columns: id file line end label role vis code_lines in_callers uncalled; from a static call graph, so check "uncalled" before calling something dead).

1. Read EVERY file of the batch IN FULL with the Read tool (all lines, in chunks if long). Grep alone is not reading.
2. Write ${INV}/p1/${b.id}.jsonl: EXACTLY one JSON line per function of the tsv: {"id":<tsv id>,"label":"…","file":"…","line":N,"concept":"…","family":"…","kind":"…","same_as":["path:line",…],"rules":["DR2",…],"note":"≤200 chars; for a copy, what differs"}. Then one JSON line per type defined in the batch (struct, enum, trait, type alias, const table): {"type":"Name","file":"…","line":N,"concept":"…","family":"…","kind":"…","same_as":[…],"note":"…"}.${b.kind === 'tests' ? ' For a test function, concept = the behaviour it pins (spec item id if named), kind = test; note duplicated setup it re-writes instead of a harness helper, and tests that pin the same behaviour twice.' : ''}${b.kind === 'harness' ? ' The harness is test support: note helpers that duplicate each other or product code, and fixtures re-implementing product logic.' : ''}
3. For every function whose concept could be decided elsewhere, SEARCH THE WHOLE REPOSITORY (grep crates/) for other implementations of the same concept, inside and outside your batch, and list them in same_as. This cross-search is the point of the inventory: do it for every non-trivial function.
4. Write ${INV}/p1/${b.id}.findings.jsonl: one JSON line per finding: {"code":"DUP|INV4|DR3|…","family":"…","concept":"…","at":"path:line","others":["path:line"],"what":"…","evidence":"quoted code line(s)","severity":"defect|drift|smell","input":"for a defect, the input that goes wrong"}. Check every function against every invariant and design rule; be concrete.
5. Check completeness with a command: every tsv id appears exactly once in your jsonl (python3 or jq). Fix any gap before returning.
Return the summary.`
  }
  if (b.kind === 'packs') {
    return `${COMMON}

Your batch: ${b.id}: Forge's bundled packs (data, no Rust). Files (path TAB lines): ${files}. The schemas are ${ROOT}/schemas/*.json; spec/02-packs.md and spec/06-tools.md say what each file kind means.
1. Read EVERY file of the batch in full.
2. Write ${INV}/p1/${b.id}.jsonl: one JSON line per file: {"file":"…","kind":"tool|rule|policy|ecosystem|pack|case|code|other","concept":"what it describes","family":"pack-data","same_as":["files describing the same thing"],"note":"…"}.
3. Write ${INV}/p1/${b.id}.findings.jsonl with codes: PACKDUP (the same block, template or reader shape written in several files: a general mechanism or shared data is missing), PACKDRIFT (files describing the same thing inconsistently), INV4 (engine code knowing this pack's tool, language or package by name: grep crates/ for the names this batch defines), DEAD (data nothing reads, rules with no case), ENGINE (logic encoded in data that the engine should own, or a per-tool special case). Same line format as: {"code":…,"family":"pack-data","concept":…,"at":"path:line","others":[…],"what":…,"evidence":…,"severity":…,"input":…}.
4. Check every listed file has a line. Return the summary (items = files).`
  }
  if (b.kind === 'spec') {
    return `${COMMON}

Your batch: ${b.id}: the spec (${files}). Each numbered item is written **NN.NNN**.
1. Read every spec file in full.
2. Write ${INV}/p1/${b.id}.jsonl: one JSON line per numbered item: {"item":"06.155","concept":"…","family":"spec","topic":"<one of the other families>","same_as":["items stating the same mechanism"],"note":"…"}.
3. Write ${INV}/p1/${b.id}.findings.jsonl with codes SPECDUP (one mechanism specified in several items, possibly differently), SPECCONFLICT (items contradicting each other: quote both), SPECCODE (an item the code visibly contradicts: check the code for every item whose mechanism you can locate with one grep, at least for every item naming a function, file or option), SPECGAP (a mechanism the ARCHITECTURE Owns table or code has that no item states). Same line format with family "spec".
4. Check every item has a line. Return the summary (items = spec items).`
  }
  return `${COMMON}

Your batch: ${b.id}: documentation site, ARCHITECTURE.md, README, Cargo manifests, clippy.toml, build scripts, CI workflows and repository scripts (${files}).
1. Read every file in full.
2. Write ${INV}/p1/${b.id}.jsonl: one JSON line per file: {"file":"…","kind":"doc|arch|manifest|ci|script|other","concept":"…","family":"docs-ci","note":"…"}.
3. Write ${INV}/p1/${b.id}.findings.jsonl with codes DOCDRIFT (docs saying what the spec or code contradicts), ARCHGAP (a concept the code has with no row in the ARCHITECTURE Owns table or invariant 2; list as many as you can find by reading crates/*/src module names), ARCHWRONG (ARCHITECTURE stating something the code does not do, e.g. a layer dependency the Cargo manifests break), CIGAP (an invariant or design rule nothing in CI checks: name it), DUP (scripts duplicating each other). Same line format with family "docs-ci".
4. Check every listed file has a line. Return the summary (items = files).`
}

const CONCEPTS = {
  type: 'object',
  properties: {
    group: { type: 'string' },
    rows_read: { type: 'integer' },
    concepts_total: { type: 'integer' },
    multi: {
      type: 'array',
      description: 'every concept with more than one implementation (copies), or with no owner',
      items: {
        type: 'object',
        properties: {
          concept: { type: 'string' },
          owner_now: { type: 'string' },
          owner_should: { type: 'string' },
          implementations: { type: 'array', items: { type: 'string' } },
          differences: { type: 'array', items: { type: 'string' } },
          enforce: { type: 'string' },
        },
        required: ['concept', 'owner_now', 'owner_should', 'implementations', 'differences', 'enforce'],
      },
    },
    rule_findings: { type: 'integer' },
    defects: { type: 'array', items: { type: 'string' } },
  },
  required: ['group', 'rows_read', 'concepts_total', 'multi', 'rule_findings', 'defects'],
}

function mergePrompt(g) {
  return `${COMMON}

You merge the inventory for the group ${g.key}: families ${g.families.join(', ')}.
Input: every line of ${INV}/p1/*.jsonl and ${INV}/p1/*.findings.jsonl whose "family" (or spec "topic") is one of these families. Select them with python3 or jq; also take lines from other families whose same_as points into rows you have, and rows whose concept obviously belongs here though their family was set otherwise (search concept names).
1. Cluster all rows into canonical concepts BY MEANING, merging synonyms and differently-named implementations of the same question. Read the code of every implementation of every concept that has more than one; do not trust the readers' labels.
2. For each concept with more than one implementation or no clear owner: the owner today (or "none"), the owner it should have under ARCHITECTURE's layers (the lowest crate that can answer it fully), every implementation (path:line), each concrete behaviour difference (input → answer of each), and how to make the owner the only door (private items, a type only the owner makes, a clippy disallowed method, or a CI pattern check).
3. Merge and dedupe the rule findings of these families (same code and place = one); keep every distinct one.
4. Write ${INV}/fam/${g.key}.json (all of: concepts, multi as in the return schema, findings as an array of {code, at, others, what, evidence, severity, input}) and a readable ${INV}/fam/${g.key}.md (one table of concepts with more than one implementation; one table of findings by code).
Return the schema (multi complete; findings counted).`
}

const VERDICTS = {
  type: 'object',
  properties: {
    group: { type: 'string' },
    checked: { type: 'integer' },
    confirmed: { type: 'integer' },
    refuted: { type: 'integer' },
    unsure: { type: 'integer' },
    missed: { type: 'array', items: { type: 'string' }, description: 'copies or defects in this group the ledger missed, found while checking' },
  },
  required: ['group', 'checked', 'confirmed', 'refuted', 'unsure', 'missed'],
}

function verifyPrompt(g) {
  return `${COMMON}

You adversarially verify the ledger ${INV}/fam/${g.key}.json (families ${g.families.join(', ')}). Try to REFUTE every claim by reading the code:
- each concept's implementations: is each really the same question? If two answer the same question, they are copies, whatever their comments say; refute only when they answer different questions (say which);
- each stated difference: confirm with the input and both answers by reading the code paths, or refute;
- each finding of severity defect or drift: confirm or refute with evidence;
- smells: check a sample of at least one in three.
While reading, note any copy or defect in these families the ledger missed.
Write ${INV}/ver/${g.key}.json: {"verdicts":[{"claim":"…","verdict":"confirmed|refuted|unsure","evidence":"path:line and quoted code","why":"…"}],"missed":[…]}.
Return the summary.`
}

const CANDIDATES = {
  type: 'object',
  properties: {
    modality: { type: 'string' },
    candidates: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          concept: { type: 'string' },
          implementations: { type: 'array', items: { type: 'string' } },
          what: { type: 'string' },
          severity: { type: 'string' },
        },
        required: ['concept', 'implementations', 'what', 'severity'],
      },
    },
  },
  required: ['modality', 'candidates'],
}

const MODALITIES = [
  'types: structs, enums and traits with the same or overlapping fields or variants in different crates or modules (parallel models kept in step by hand), and conversions between them',
  'text: string literals, message texts, file names, keys and format strings repeated in several places (grep for repeated literals of 15+ characters and for repeated format! shapes)',
  'standard-library shapes: direct uses of std::fs, Path/PathBuf manipulation, split/trim/strip_prefix on paths or keys, format! building paths or keys, Duration literals, Command/process spawns, serde_json/toml parsing outside their owners',
  'entry points: trace each way in (every CLI command, every hook event, pack test, the SDK for pack code, the MCP proxy, the launcher, the type service host) to the decisions it makes, and list where two entry points reach the same decision through different code',
  'spec chapters: for each mechanism of spec chapters 03, 04, 06, 08, 09 and 10, find all code implementing it and flag mechanisms implemented in more than one place',
  'tests and harness: helpers in crates/forge-tests and crates/*/tests that re-implement product logic or each other, and tests pinning the same behaviour twice',
  'pack data: blocks and shapes repeated across packs/**/*.yaml that an engine mechanism or shared data should own, and engine code special-casing a pack, tool, language or package',
  'state and lifecycles: every file Forge reads or writes under its state, cache and project directories, every lifecycle (run, turn, install, service, review), and where two places read, write or transition the same one',
]

const FRESH = {
  type: 'object',
  properties: {
    fresh: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          concept: { type: 'string' },
          implementations: { type: 'array', items: { type: 'string' } },
          what: { type: 'string' },
          severity: { type: 'string' },
          verdict: { type: 'string', description: 'confirmed after reading the code, or refuted' },
          evidence: { type: 'string' },
        },
        required: ['concept', 'implementations', 'what', 'severity', 'verdict', 'evidence'],
      },
    },
  },
  required: ['fresh'],
}

// ---- Phase 1: read every batch (all must finish before merging: families cross batches)
phase('Read')
const read = await parallel(BATCHES.map(b => () =>
  agent(readerPrompt(b), { label: `read:${b.id}`, phase: 'Read', schema: P1_SUMMARY })
    .then(async s => {
      if (s && s.missing && s.missing.length) {
        const fix = await agent(`${COMMON}\n\nThe reader of batch ${b.id} left these items out of ${INV}/p1/${b.id}.jsonl: ${s.missing.join(', ')}. List: ${INV}/lists/${b.id}.${b.fns ? 'tsv' : 'files'}. Read them in full and append their lines (same format as the existing lines), with cross-searches and findings appended to ${INV}/p1/${b.id}.findings.jsonl. Check completeness by command. Return the summary.`, { label: `fill:${b.id}`, phase: 'Read', schema: P1_SUMMARY })
        return fix || s
      }
      return s
    })))
const readOk = read.filter(Boolean)
log(`read ${readOk.length}/${BATCHES.length} batches; items ${readOk.reduce((a, s) => a + s.items_written, 0)}/${readOk.reduce((a, s) => a + s.items_expected, 0)}`)
const failedBatches = BATCHES.filter((b, i) => !read[i]).map(b => b.id)
if (failedBatches.length) log(`batches with no result: ${failedBatches.join(', ')}`)

// ---- Phase 2+3: merge each group, then verify it (pipeline, no barrier between)
const ledgers = await pipeline(GROUPS,
  g => agent(mergePrompt(g), { label: `merge:${g.key}`, phase: 'Merge', schema: CONCEPTS }),
  (m, g) => m ? agent(verifyPrompt(g), { label: `verify:${g.key}`, phase: 'Verify', schema: VERDICTS }).then(v => ({ merge: m, verify: v })) : null,
)

// ---- Phase 4: converge: blind sweeps, deduped against every ledger, until a round finds nothing new
phase('Converge')
const rounds = []
let dry = 0
for (let r = 0; r < 3 && dry < 1; r++) {
  const mods = r === 0 ? MODALITIES.slice(0, 4) : r === 1 ? MODALITIES.slice(4, 8) : MODALITIES.slice(0, 4)
  const found = (await parallel(mods.map((m, i) => () => agent(`${COMMON}

You sweep Forge for concepts decided in more than one place and for violations of the invariants and design rules, by ONE modality only: ${m}.
You are given no previous results on purpose. Cover the whole repository for your modality${r === 2 ? ', starting from the crates in reverse alphabetical order this time' : ''}. Read the code of every candidate before listing it. List every candidate you can confirm (aim for completeness, not a top-N).
Write them also to ${INV}/conv/r${r}-${i}.json. Return the schema.`, { label: `sweep:r${r}:${i}`, phase: 'Converge', schema: CANDIDATES })))).filter(Boolean)
  const cands = found.flatMap(f => f.candidates)
  if (!cands.length) { dry++; rounds.push({ round: r, candidates: 0, fresh: 0 }); continue }
  const fresh = await agent(`${COMMON}

Candidates from blind sweeps (round ${r}) are in ${INV}/conv/r${r}-*.json. The inventory so far is ${INV}/fam/*.json, ${INV}/ver/*.json and any ${INV}/conv/fresh-*.json of earlier rounds.
For each candidate: is it already in the inventory (same concept and places, possibly under another name)? Keep only the ones that are NOT. For each kept one, read the code and confirm or refute it.
Write the kept ones to ${INV}/conv/fresh-r${r}.json. Return the schema with every kept candidate and its verdict.`, { label: `dedupe:r${r}`, phase: 'Converge', schema: FRESH })
  const confirmed = fresh ? fresh.fresh.filter(x => x.verdict.startsWith('confirmed')).length : 0
  rounds.push({ round: r, candidates: cands.length, fresh: fresh ? fresh.fresh.length : null, confirmed })
  log(`round ${r}: ${cands.length} candidates, ${confirmed} confirmed new`)
  if (fresh && confirmed === 0) dry++
}

// ---- Phase 5: completeness critic
phase('Critic')
const critic = await agent(`${COMMON}

You are the completeness critic of this inventory. Everything is under ${INV}: lists/ (what had to be covered), p1/ (per-batch rows and findings), fam/ (merged ledgers), ver/ (verdicts), conv/ (blind sweeps and fresh findings).
Check, by command where possible: every tsv id and every listed file has a row; every family has a ledger and a verification; verdicts marked unsure; concepts whose implementations were never read; modalities or kinds of problems no phase looked for (e.g. error types, public API surface, naming, module structure, dependency direction, performance-relevant duplication, unsafe or panics); crates or folders under-represented relative to their size.
Write ${INV}/critic.md and return a plain list of gaps, each with what would close it.`, { label: 'critic', phase: 'Critic' })

return {
  read: read.map((s, i) => s ? { batch: s.batch, expected: s.items_expected, written: s.items_written, missing: s.missing.length, concepts: s.concepts, copies: s.copies, findings: s.findings } : { batch: BATCHES[i].id, failed: true }),
  groups: ledgers.map((l, i) => l ? { group: GROUPS[i].key, concepts: l.merge.concepts_total, multi: l.merge.multi.length, findings: l.merge.rule_findings, checked: l.verify && l.verify.checked, confirmed: l.verify && l.verify.confirmed, refuted: l.verify && l.verify.refuted, unsure: l.verify && l.verify.unsure, missed: l.verify && l.verify.missed.length } : { group: GROUPS[i].key, failed: true }),
  rounds,
  critic,
}
