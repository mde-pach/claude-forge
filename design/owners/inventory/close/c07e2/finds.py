import json
B="/private/tmp/claude-503/s/086674814698/scratchpad/inv/"
F=[]
def f(**k):
    k.setdefault("verdict","confirmed"); k["gap"]="G7"; F.append(k)
f(code="ERR",family="cli-composition",concept="tour screen of an attended terminal",at="crates/forge-cli/src/tour.rs:89",
  others=["crates/forge-cli/src/tour.rs:90","crates/forge-cli/src/tour.rs:91","crates/forge-cli/src/tour.rs:339","crates/forge-cli/src/tour.rs:351"],
  what="A terminal that cannot be set up (raw mode, alternate screen, Terminal::new) or an event read error is turned into the person quitting the tour: term is None, run() returns false, and the reason is never shown.",
  evidence="let term = enable_raw_mode().ok().and_then(|()| execute!(std::io::stderr(), EnterAlternateScreen).ok())...; fn run(&mut self) -> bool { if self.term.is_none() { return false; } ... Err(_) => return false,",
  severity="smell",input="an attended terminal (stdin and stderr ttys) where enable_raw_mode or event::read fails: the tour ends as if quit, with no message")
f(code="ERR",family="state-cache",concept="recursive copy of a tree",at="crates/forge-check/src/base_tree.rs:83",
  others=["crates/forge-check/src/base_tree.rs:118"],
  what="copy_rec and packages propagate every I/O error with ? except read_dir entry errors, which .flatten() drops: the base copy silently lacks that entry and the base run compares against an incomplete tree.",
  evidence="for e in std::fs::read_dir(src)?.flatten() { copy_rec(&e.path(), &dst.join(e.file_name()))?; }",
  severity="smell",input="a directory whose iteration yields an Err entry (I/O error mid-listing): the entry is missing from the base tree and no error is raised")
f(code="DUP",family="packs-loading-model",concept="match of a pack regular expression",at="crates/forge-packs/src/model/values.rs:34",
  others=["crates/forge-check/src/exec/records.rs:25","crates/forge-check/src/exec/records.rs:104","crates/forge-check/src/exec/pattern.rs:126","crates/forge-check/src/exec/keys/require.rs:121","crates/forge-check/src/exec/keys/ops/entries.rs:76","crates/forge-check/src/exec/keys/ops/entries.rs:84","crates/forge-check/src/exec/pattern.rs:64"],
  what="Pattern documents the policy 'a match that exceeds the backtracking limit counts as no match' and owns is_match/firsts, but exposes regex() so six call sites re-implement the policy with .ok().flatten() / .ok()?? / captures_iter().flatten(); pattern.rs builds its own fancy_regex (RegexBuilder) outside Pattern. Copies agree today; nothing keeps them so.",
  evidence="values.rs:15 'Matching never fails: a match that exceeds the engine's backtracking limit counts as no match.' / records.rs:25 c.regex().find(line).ok().flatten() / entries.rs:84 let c = r.captures(&s).ok()??;",
  severity="drift")
f(code="ERR",family="conditions-plan",concept="names a related file lacks",at="crates/forge-check/src/exec/files/related.rs:156",
  others=["crates/forge-check/src/exec/files/related.rs:107","crates/forge-check/src/change.rs:147"],
  what="every_name keeps related files that exist (tree.exists) and reads each with text_of(..).unwrap_or_default(): a file that exists but cannot be read is empty text, so every name is reported missing from it.",
  evidence="let text = self.text_of(r).unwrap_or_default(); ... related.iter().filter(|r| self.tree.exists(r)).filter_map(lacking)",
  severity="defect",input="a related file with mode 000 (exists, read fails with EACCES): a finding says it lacks every name, instead of a read error")
f(code="DUP",family="paths-files",concept="file text read lossily",at="crates/forge-check/src/change.rs:147",
  others=["crates/forge-check/src/functions/mod.rs:130","crates/forge-ecosystems/src/lsp.rs:255"],
  what="Three functions have the identical body std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned()) (already ledgered; confirmed again from the ERR sweep).",
  evidence="fn read(path: &std::path::Path) -> Option<String> { std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned()) }",
  severity="drift")
f(code="ERR",family="git-change-turn",concept="a rewritten path taken into the change",at="crates/forge-check/src/change.rs:138",
  others=["crates/forge-check/src/change.rs:129"],
  what="take_in reads the path now and treats any read error as deletion (removed from existing and added), while the base copy read three lines above maps its error to CheckError.",
  evidence="match std::fs::read(root.join(path)) { Ok(now) => {...} Err(_) => { change.existing.remove(path); change.added.remove(path); } }",
  severity="defect",input="a path rewritten by an action that is now unreadable (EACCES) or is a directory: the change records it as deleted and no file checks run on it")
f(code="ERR",family="conditions-plan",concept="whether one need holds for a group",at="crates/forge-check/src/exec/files/pair.rs:96",
  others=["crates/forge-check/src/exec/files/pair.rs:97","crates/forge-check/src/exec/files/sets.rs:259","crates/forge-check/src/exec/files/sets.rs:260","crates/forge-packs/src/model/files.rs:320"],
  what="A pair need with `key` holds whenever key_value cannot read the base: no `files` (file ''), an extension with no data format, a base that does not parse, or a key path KeyPath::parse refuses all give was=None and need() returns (true, now). FileSet.key is a plain String never parsed at load.",
  evidence="let Some(was) = key_value(tree.base(&file).as_deref(), &file, key) else { return Ok((true, now)); }; / match KeyPath::parse(key).ok()?.value(&doc)?",
  severity="defect",input="needs: [{files: [package.json], key: 'deps.[name]'}] (filter without '='): the need always holds and the pair never reports; same for a base package.json with a syntax error")
f(code="ERR",family="documents-config",concept="document an in-set or satisfies requirement reads",at="crates/forge-check/src/exec/keys/tree.rs:127",
  others=["crates/forge-check/src/exec/keys/tree.rs:147","crates/forge-check/src/exec/keys/require.rs:81","crates/forge-check/src/exec/keys/require.rs:84","crates/forge-check/src/exec/keys.rs:222"],
  what="document_at and enclosing_document drop the parse error (.ok()): in_set then has no names and skips every entry, satisfies gets None and returns nothing; the same parse error on a Loaded file is a 'cannot be parsed' finding.",
  evidence="self.format_of(path)?.parse(&self.read(side, path)?).ok()",
  severity="defect",input="an in-set requirement whose set file (e.g. a workspace package.json) has a syntax error: the requirement reports nothing, no finding and no note")
f(code="ERR",family="tool-run",concept="engine function run as an action",at="crates/forge-check/src/exec/action/code.rs:30",
  others=[],
  what="A function's with.tool is free-form (never checked at load) and a value that is not a tool id is dropped by .ok(): the function runs with no declared tool.",
  evidence="let tools = with.get(\"tool\").and_then(Value::as_str).and_then(|t| ToolId::parse(t).ok());",
  severity="smell",input="a rule `run: {function: X, with: {tool: 'Bad Id'}}`: no load issue; the function sees no tool")
f(code="ERR",family="documents-config",concept="key paths parsed from pack data",at="crates/forge-check/src/exec/keys/ops.rs:98",
  others=["crates/forge-check/src/exec/keys.rs:64","crates/forge-check/src/exec/keys/ops/requirements.rs:144","crates/forge-check/src/exec/keys/ops/versions.rs:120","crates/forge-check/src/exec/keys/ops/entries.rs:185","crates/forge-packs/src/model/keys.rs:231"],
  what="Key paths are never parsed at load (forge-packs keeps them as String). An assertion's own keys that do not parse give Skip::DoesNotCompile (keys.rs:64-67), but ops::paths silently drops versions `with`, coverage `by` and satisfies keys that do not parse, and requirements.rs:144 drops set keys: the assertion finds nothing.",
  evidence="fn paths(keys: &[String]) -> Vec<KeyPath> { keys.iter().filter_map(|k| KeyPath::parse(k).ok()).collect() }",
  severity="defect",input="a coverage-by-prefix assertion with by: ['a..b'] (empty segment): no entry is covered-checked against it, no skip, no load issue")
f(code="DUP",family="packs-loading-model",concept="value of a data entry <data>.<key>",at="crates/forge-check/src/exec/action.rs:205",
  others=["crates/forge-packs/src/load/mod.rs:170"],
  what="Load splits and validates '<data>.<key>' (Ctx::data_entry) but keeps the raw string; the run splits it again with its own fallback (no '.' -> key ''). Copies agree today because load refuses the bad form.",
  evidence="let (name, key) = entry.split_once('.').unwrap_or((entry, \"\"));",
  severity="drift")
f(code="PERF",family="documents-config",concept="duration text in seconds",at="crates/forge-check/src/exec/keys/ops/requirements.rs:32",
  others=["crates/forge-check/src/exec/keys/ops/requirements.rs:45","crates/forge-check/src/exec/keys/ops/requirements.rs:53","crates/forge-check/src/exec/keys/ops/versions.rs:66"],
  what="Constant regexes are compiled on every call (with unreachable .ok()? error paths) while shell.rs uses OnceLock and forge-extensions a regex! macro.",
  evidence="let short = Regex::new(r\"^([0-9]+(?:\\.[0-9]+)?)(ms|s|m|h|d|w)$\").ok()?;",
  severity="smell")
with open(B+"close/c07-err-2.findings.jsonl","w") as o:
    for x in F: o.write(json.dumps(x)+"\n")
open(B+"close/c07-err-2.rows.jsonl","w").close()
print(len(F))
