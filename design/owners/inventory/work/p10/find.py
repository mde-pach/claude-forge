import json
G="crates/forge-guard/src/"; FA="crates/forge-app/src/"; FC="crates/forge-check/src/"; FK="crates/forge-packs/src/"
GC="guard-commands"; PF="paths-files"; NT="notes-text-output"
L=[]
def x(code,family,concept,at,others,what,evidence,severity,inp=""):
    d=dict(code=code,family=family,concept=concept,at=at,others=others,what=what,evidence=evidence,severity=severity)
    if inp: d["input"]=inp
    L.append(d)
OPTIS=[FK+"model/command.rs:177",G+"line/call.rs:61",G+"line/call.rs:153",G+"line/walk/run.rs:74",G+"line/walk/run.rs:75",G+"line/walk/run.rs:77",G+"line/walk/run.rs:169",G+"decider/package.rs:53",G+"decider/package.rs:100",G+"decider/package.rs:107",G+"decider/package.rs:118",G+"decider/ephemeral.rs:156",G+"decider/discard.rs:25"]
x("DUP",GC,"whether a read option is of a class",G+"line/args.rs:170",OPTIS,
  "Two functions answer 'is this option word of class C': Opt::is (by name or by the one-letter options of a cluster) and forge-packs Options::is (by exact name). Callers pick either, so a clustered short option is seen by some readings and missed by others; every site below except call.rs:154, run.rs:177 and runs_stdin uses the name-only one.",
  "list.iter().any(|x| x == self.name) || self.letters(options.clusters()).iter().any(|l| list.contains(l))  vs  self.of(class).iter().any(|x| x == name)",
  "defect","see the four site findings: pip install -Ur requirements.txt; env -iS '…'; npx -yp cowsay ./x.js; python3 -mpip install requests")
x("DUP",GC,"install at a command position",G+"decider/package.rs:107",[FK+"model/command.rs:177",G+"line/args.rs:170"],
  "install_at tests requirements/editable/with/elsewhere/interpreter/dry_run by exact option name. tokens() reads a cluster ending in a value option as one Opt named after the whole cluster (-Ur, value = next word), so the requirements file (or the editable path) is consumed as a value of an unknown option and the install names nothing: package-manager lets it through.",
  "Some(v) if opts.is(OptionClass::Requirements, o) => requirements.push(v),",
  "defect","uv project (uv.lock): `pip install -Ur requirements.txt` is not denied while `pip install -U -r requirements.txt` is; `pip install -Ue .` with uv.toml is not denied while `pip install -U -e .` is")
x("DUP",GC,"where a wrapper's command starts",G+"line/walk/run.rs:75",[G+"line/walk/run.rs:169",G+"line/args.rs:170"],
  "wrapped() and given() test the split option (-S) by exact name, so `-iS 'cmd'` (cluster) is neither a split wrapper nor a split script: the command line env runs is never parsed and no guard sees its commands.",
  "Arg::Opt(o) if options.is(OptionClass::Split, o.name) => return None,",
  "defect","uv project: `env -iS 'pip install requests'` is not denied; `env -i -S 'pip install requests'` is")
x("DUP",GC,"operand and package option of a launcher",G+"decider/ephemeral.rs:156",[FK+"model/command.rs:177",G+"line/args.rs:170"],
  "Launch::operand recognises the package option by exact name; a clustered -yp is read as an unknown option whose value is the package, so the launcher looks like it runs a local path.",
  "Arg::Opt(o) if opts.is(OptionClass::Package, o.name) => package = Some(o.name),",
  "defect","`npx -yp cowsay ./x.js` gives no ephemeral-exec finding; `npx -y -p cowsay ./x.js` gives 'npx -p fetches a package from a registry and runs it'")
x("DUP",GC,"first command after a runner's options",G+"line/call.rs:153",[G+"line/args.rs:106"],
  "command_after returns `o.next - 1` as the module's word index, assuming the module is the separate next word. For an attached value (-mpip) tokens() gives name -m, value pip, next = the word after; o.next-1 is the option word itself, so the runner position is `-mpip` (no model) and pip is never a command position.",
  "Arg::Opt(o) if options.is(OptionClass::Module, o.name) => return o.value.map(|_| o.next - 1),",
  "defect","uv project (uv.lock): `python3 -mpip install requests` is not denied; `python3 -m pip install requests` is")
x("DUP",GC,"what a command at a position does",G+"line/call.rs:87",[FK+"model/command.rs:523",FA+"hook/runtime/mod.rs:242"],
  "forge-app only_reads decides 'the command only reads' with Command::does_with on the raw words after the name, which does not skip options before the subcommand (Call::at does) and falls back to the command's own does where Call::does gives None. A reading git call with a top-level option is taken as changing its arguments, and the internals refusal fires.",
  "models.get(command.name_at(at)).and_then(|m| m.does_with(&args)) == Some(forge_guard::Does::Read)",
  "defect","Bash `git -C . log forge.lock` is refused as an internals change while `git log forge.lock` is not refused (09.43)")
x("DUP",GC,"subcommand of a command line",G+"line/call.rs:35",["crates/forge-capabilities/src/digest.rs:160"],
  "The capability digest guesses the subcommand from the next word's shape instead of reading it through the model (Call::at), so options before the subcommand hide it.",
  "if let Some(sub) = c.words.get(at + 1).and_then(subcommand) {",
  "drift","`git -C sub status` is shown as `git` (Call::at reads `git status`)")
x("DUP",PF,"directory after cd <target>",G+"line/mod.rs:224",["crates/forge-core/src/relpath.rs:33"],
  "chdir lets any dynamic word starting with $HOME through, and relpath::resolve only checks for `$` when no home prefix matched, so `$HOME/$P` becomes the literal directory <home>/$P instead of Unknown. A Known directory outside the repository then switches off package-manager (outside_repo) for what follows.",
  "if target.dynamic && !(s.starts_with(\"$HOME\") || s.starts_with(\"${HOME}\")) {",
  "defect","root /home/u/proj, uv project: `cd \"$HOME/$P\" && pip install requests` (P=proj) is not denied; Dir is Known(/home/u/$P)")
x("ERR",GC,"repository paths a command's pathspecs discard",G+"decider/discard.rs:28",[G+"line/args.rs:131"],
  "discarded reads pathspecs as plain text (Args positionals are &str, Word.dynamic is lost), so an expanded pathspec is taken as a literal path that covers nothing; the doc says paths that cannot be known give None (found, no detail). The deny guard of git-discard does not hold and the call falls to the ask guard.",
  "let specs: Vec<&str> = match words.iter().position(|w| w.text == \"--\") {",
  "defect","turn snapshot with src/app.py changed before the turn: `F=src/app.py; git restore \"$F\"` is asked instead of denied")
x("DUP",GC,"a command's arguments read through its option vocabulary",G+"decider/package.rs:239",[G+"line/args.rs:80"],
  "The venv target is read by hand (first word not starting with '-') instead of through the one tokenizer, so an option value is taken as the target directory.",
  ".find(|a| !a.starts_with('-'));",
  "defect","uv project: `python3 -m venv --prompt x /tmp/scratch` is denied (target read as `x`, inside), while `python3 -m venv /tmp/scratch` is not (no_match case of pip-install.yaml); the venv model also lists no value options")
x("DUP",GC,"a command's arguments read through its option vocabulary",G+"line/args.rs:80",[FC+"exec/keys/ops/entries.rs:29",G+"decider/discard.rs:28",G+"line/walk/run.rs:193",G+"line/mod.rs:255"],
  "args.rs claims to be 'the one tokenizer every reading of options uses' but options are also read by hand: discard re-scans for `--`, piped_text skips echo options with starts_with('-'), is_option is a separate test, and forge-check entries words() pairs value flags with their next word (no --x=v, no clusters).",
  "if value_flags.iter().any(|f| f == w[i]) && i + 1 < w.len() {",
  "drift")
x("DUP",GC,"whether a word is written as an option",G+"line/mod.rs:255",[G+"line/args.rs:91",G+"line/walk/run.rs:193",G+"decider/package.rs:242"],
  "Four tests of 'is an option word' disagree on '-' alone (an option for run.rs:193 and package.rs:242, not for is_option and tokens) and on '+x'.",
  "w.starts_with('-') && w.len() > 1",
  "drift","`echo - | sh`: piped_text drops '-' as an option")
x("DUP",GC,"one-letter options a single-sign word is written as",G+"line/args.rs:31",[G+"line/args.rs:97",G+"line/args.rs:158"],
  "Clusters are recognised three ways: Opt::letters (len>2, alnum body), tokens (is_char_boundary(2), alnum bytes after the sign), Args::has (alnum body, or first letter followed by '.' or '='). Nothing ties them.",
  "let all = clusters && body.bytes().all(|b| b.is_ascii_alphanumeric());",
  "drift")
x("DR1",GC,"permission rule read",G+"guard.rs:123",[FK+"model/items.rs:755",FK+"load/items/policy.rs:78",G+"permission.rs:78"],
  "A permission rule stays a String in the catalog and is parsed when the guard is built, not at load: the load only splits the tool name, the schema regex is not enforced on pack files. A malformed via: hook rule loads clean and makes Guard::new fail in the hook's planning on every call; a malformed via: settings rule loads, is written to settings, and only fails in `forge pack test`.",
  "let rule = PermissionRule::parse(&format!(\"/permissions/{i}/rule\"), &x.rule).map_err(err)?;",
  "defect","policy permission {decision: deny, rule: \"Read(src\", via: hook}: load accepts it (tool part Read is a FileTool), Guard::new fails with Problem::Permission in the hook planning (planning.rs:237), so every PreToolUse ends in a GuardError; {rule: \"Bash(npm test\", via: settings}: no load issue")
x("DUP",GC,"permission rule syntax",G+"permission.rs:84",[FK+"model/items.rs:754",FK+"load/items/policy.rs:78",FA+"pack/policy.rs:71"],
  "Four readers of `Tool(specifier)` accept different sets: schema regex ^[A-Za-z][A-Za-z0-9_*-]*(\\(.+\\))?$ ; load split_once('('); PermissionRule::parse (tool may start with _ - * or a digit, `Tool()` is Any); policy cases text_call (tool alnum or _, no - or *).",
  "if tool.is_empty() || !tool.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*')) {",
  "drift","`Bash()` rejected by the schema, accepted by parse as every Bash call")
x("DR3",GC,"a controls policy's own decision on a call",G+"guard.rs:220",[G+"decider/mod.rs:51"],
  "Guard::controls branches on the decider's name literal to let package-add judge edits; the DECIDERS table has no cell for it, and the name string is repeated.",
  "g.commands.is_none() && g.decider.as_ref().is_some_and(|d| d.decider.as_str() == \"package-add\")",
  "smell")
x("DUP",NT,"package-add detail",G+"guard.rs:225",[G+"decider/package.rs:164"],
  "The 'it adds <names>' detail is formatted in the guard for edits and in package_add for commands.",
  "let detail = format!(\"it adds {}\", decider::list(&names));",
  "drift")
x("DUP",GC,"compiled guard entry",G+"guard.rs:75",[FK+"model/items.rs:775"],
  "CompiledGuard is a field-for-field copy of forge-packs Guard, filled by cloning each field.",
  "struct CompiledGuard { decision: Decision, commands: Option<Vec<CommandMatcher>>, decider: Option<DeciderRef>, reason: Option<String> }",
  "smell")
x("DR4",GC,"commands a guard entry judges",G+"guard.rs:78",[FK+"model/items.rs:779"],
  "Option<Vec<CommandMatcher>> where None means 'every command of the line', the exact pattern DR4 names (should be a Where-like enum).",
  "/// Absent: every command of the line.\n    commands: Option<Vec<CommandMatcher>>,",
  "smell")
x("DR4",GC,"decider and behaviour results",G+"decider/discard.rs:62",[G+"decider/mod.rs:23",G+"behaviour.rs:189",G+"decider/package.rs:35",G+"behaviour.rs:140"],
  "Meaning carried by booleans and options: Option<Option<String>> (found with or without detail), Found.reason Option (replace the entry's), Class::Counted(usize, bool), Install.elsewhere: bool, step returns (bool, state).",
  "pub(super) fn decide(inputs: &Inputs<'_>) -> Option<Option<String>> {",
  "smell")
x("DR5",GC,"a controls policy's own decision on a call",G+"guard.rs:208",[G+"behaviour.rs:156",G+"permission.rs:147"],
  "Impossible cases represented: controls is only called on Body::Controls yet re-matches it with an else; step looks up b.kinds.get(i) for an index classify took from the same list; PermissionRule::matches ends in a catch-all.",
  "let Body::Controls { permissions, guards } = &p.body else {\n            return None;",
  "smell")
x("ERR",GC,"decider run by name",G+"decider/mod.rs:70",[],
  "An unknown decider name gives None (the guard never holds) silently; the catalog is loaded against the same registry, so the case is either impossible (DR5) or a silent no-opinion.",
  "let (_, _, decide) = DECIDERS.iter().find(|(name, _, _)| *name == decider.decider.as_str())?;",
  "smell")
x("INV3",PF,"whether a path exists or is executable",G+"context.rs:25",[G+"context.rs:30","crates/forge-core/src/fs.rs:58",FA+"exec.rs:123",G+"lib.rs:11"],
  "Surroundings' default methods read the file system from forge-guard, a crate ARCHITECTURE and lib.rs call pure ('no file system'); forge-app's Around and CaseSurroundings use the defaults. is_executable is the third copy of forge_core::fs::is_executable.",
  "std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)",
  "drift")
x("DUP",PF,"absolute path of a path a call names",G+"context.rs:74",[FA+"hook/decide/pre.rs:41",FA+"hook/decide/events.rs:169",G+"permission.rs:158",G+"decider/package.rs:140"],
  "Context::absolute and forge-app pre.rs absolute are the same function; events.rs absolute_path (used by repo_path for test edits and manifest adds) does not expand ~; package::inside resolves again; path_matches joins to the root. Unresolvable words silently fall back to cwd.join(word).",
  "forge_core::relpath::resolve(path, Some(self.cwd), self.home)\n            .unwrap_or_else(|| forge_core::relpath::normalize_lexically(&self.cwd.join(path)))",
  "drift","root /home/u/proj, Edit of ~/proj/pyproject.toml: behaviour matchers see pyproject.toml, forge-app manifest_adds/test-edit repo_path gives None")
x("DUP",PF,"whether a repository path is at or under another",G+"decider/discard.rs:56",[FA+"hook/cache.rs:47","crates/forge-model/src/units.rs:122","crates/forge-apply/src/place.rs:75"],
  "Four inline copies of 'path is dir or below it'; forge-core relpath has no owner.",
  "spec.is_empty() || path == spec || path.strip_prefix(spec).is_some_and(|rest| rest.starts_with('/'))",
  "drift")
x("DUP",NT,"list of names for a person",G+"decider/package.rs:152",["crates/forge-extensions/src/support/text.rs:30"],
  "Same 'a, b and c' joiner in two crates.",
  "[init @ .., last] => format!(\"{} and {last}\", init.join(\", \")),",
  "drift")
x("DUP",PF,"last path component",G+"line/mod.rs:250",["crates/forge-model/src/plan/scope.rs:140","crates/forge-packs/src/model/files.rs:92",FC+"exec/files/sets.rs:18","crates/forge-model/src/deps.rs:284",FC+"exec/keys/tree.rs:103",FC+"functions/locks.rs:183",FC+"exec/action/tool.rs:189"],
  "basename is one of many inline rsplit('/') copies; forge-core relpath owns dir_of but no name_of. basename is also pub with no outside caller.",
  "s.rsplit('/').next().unwrap_or(s)",
  "smell")
x("DUP",NT,"shell quoting of command words",G+"line/mod.rs:151",["crates/forge-core/src/shell.rs:14"],
  "text_from quotes only words with whitespace and does not escape a single quote; forge_core::shell::join owns POSIX quoting. forge-check records.rs:158 puts text_from's output in the finding text.",
  "if w.text.is_empty() || w.text.contains(char::is_whitespace) {\n                out.push('\\'');",
  "drift","word `it's here` shows as 'it's here' (unbalanced); word `a;b` shows bare")
x("DUP",GC,"whether an install changes the project's packages",G+"decider/package.rs:57",[FC+"exec/records.rs:155"],
  "forge-check re-derives 'not elsewhere and not a dry run' with Install::has(DryRun) (pre options and both vocabularies) while install_at decides DryRun from the subcommand vocabulary only.",
  "if inst.elsewhere || inst.has(OptionClass::DryRun) {",
  "drift")
x("DUP",GC,"words of a simple command that may name a file",G+"behaviour.rs:100",[FA+"hook/decide/pre.rs:66"],
  "Both read 'every word that is not a command position names a path' over the same SimpleCommand.",
  "cmd.words.iter().enumerate().any(|(i, w)| !cmd.positions.contains(&i) && names_file(files, &w.text, ctx))",
  "drift")
x("DUP",GC,"variables a declaration command sets",G+"matcher.rs:88",[G+"line/walk.rs:214"],
  "exports_any re-splits declaration words on '=' though the walk already read them as assignments (Line.variables); `NAME+=v` gives the name `NAME+` here, `NAME` in the walk.",
  "&& cmd.words[e + 1..].iter().any(|w| w.text.split_once('=').is_some_and(|(n, v)| m.env_named(n, v)))",
  "drift","matcher env_any [PATH] does not hold on `export PATH+=:/x && make`")
x("DUP",GC,"quote removal of a shell word",G+"line/lex.rs:115",[G+"line/walk/word.rs:96",G+"line/walk/word.rs:79",G+"line/walk/word.rs:119"],
  "The tokenizer re-implements quote removal: in double quotes it keeps a backslash-newline that unescape_dquoted removes, and it has no $'…' (ANSI-C) reading.",
  "if c == '\\\\' && matches!(nx, '$' | '`' | '\"' | '\\\\') {",
  "drift","a line with a syntax error holding \"a\\<newline>b\": tokenizer word `a\\\\nb`, grammar word `ab`")
x("DR8",GC,"whether a line's text names a launcher",G+"decider/ephemeral.rs:69",[G+"line/lex.rs:11",G+"line/walk.rs:49"],
  "A third reading of the command line: the raw text split on non [A-Za-z0-9-_./] characters, quotes, comments and heredocs included, instead of the parsed Line.",
  ".split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/')))",
  "smell")
x("DUP",GC,"whether a command is installed from its dir up to the repository",G+"decider/ephemeral.rs:118",["crates/forge-core/src/relpath.rs:75","crates/forge-launcher/src/pin.rs:81"],
  "Own upward walk with a '.git' literal as a stop; forge-core ancestors() owns 'nearest X at or above' (relative), forge-launcher walks to .git again.",
  "if d == ctx.root || ctx.world.exists(&d.join(\".git\")) || !d.pop() {",
  "smell")
x("DUP",GC,"whether a word names a local path or package",G+"decider/package.rs:64",[G+"decider/ephemeral.rs:190",G+"decider/ephemeral.rs:210"],
  "starts_with(['.', '/', '~']) written three times.",
  "a.starts_with(['.', '/', '~']) || prefixes.iter().any(|p| a.starts_with(p.as_str()))",
  "smell")
x("LIT",GC,"remote spec text of a launcher",G+"decider/ephemeral.rs:203",["packs/python/uv/commands/uv.yaml:50","packs/typescript/npm/commands/npx.yaml:5"],
  "Fallback text duplicates the value packs give in exec.remote.",
  "let what = exec.remote.as_deref().unwrap_or(\"a version or source\");",
  "smell")
x("DUP",GC,"setup statements",G+"line/mod.rs:40",[G+"line/mod.rs:32",G+"line/mod.rs:34",G+"line/mod.rs:38"],
  "SETUP restates CHDIR, POPD and DECLARE by hand.",
  "\"cd\", \"pushd\", \"popd\", \"export\", \"declare\", \"typeset\", \"readonly\", \"local\", \"set\", ...",
  "drift")
x("DUP",PF,"cd with no target goes home",G+"line/walk/run.rs:100",[G+"line/mod.rs:231"],
  "Both moves_to and chdir decide that `cd` alone goes home.",
  "None => self.home.clone().map_or(Dir::Unknown, Dir::Known),",
  "smell")
x("LIT",GC,"milliseconds in a second",G+"behaviour.rs:25",[FA+"hook/decide/pre.rs:143",FA+"pack/policy.rs:155"],
  "Moment's unit conversion is written in forge-guard and again in forge-app when building the moment from seconds.",
  "Moment(self.0.saturating_add(seconds.saturating_mul(1000)))",
  "smell")
x("INV7",GC,"whether a permission rule covers a call",G+"permission.rs:139",[FA+"host/wire.rs:73",G+"permission.rs:136"],
  "forge-guard knows Claude Code's permission grammar, its mcp__<server>__<tool> naming ('__') and parses host tool names into FileTool, knowledge INV7 keeps in forge-app's host module.",
  "let tool_ok = rt == tool || tool.strip_prefix(rt.as_str()).is_some_and(|r| r.starts_with(\"__\"));",
  "drift")
x("SIZE",GC,"whether a permission rule covers a call",G+"permission.rs:111",[],
  "match within match within closure chains six levels deep.",
  "Some(prefix) => { let p: Vec<&str> = ...; line.commands.iter().any(|c| { c.positions.iter().any(|&i| {",
  "smell")
x("SIZE",GC,"package-manager bypass at a command position",G+"decider/package.rs:197",[],
  "54 lines mixing filter, install reading, closures for detail and venv target reading.",
  "fn bypass_at(",
  "smell")
x("DEAD",GC,"command names at a command's positions",G+"line/mod.rs:146",[],
  "No caller in product or tests.",
  "pub fn names(&self) -> impl Iterator<Item = &str> {",
  "smell")
x("DEAD",GC,"whether some active policy is a behaviour",G+"guard.rs:160",[],
  "No caller in product or tests.",
  "pub fn has_behaviours(&self) -> bool {",
  "smell")
x("DEAD",GC,"how a line was read",G+"line/mod.rs:195",[G+"line/walk.rs:52",G+"line/walk.rs:120"],
  "Line.reading (and the Reading enum) is written by the walk and never read anywhere.",
  "pub reading: Reading,",
  "smell")
x("DEAD",GC,"pub API used only by forge-guard's own tests",G+"answer.rs:77",[G+"guard.rs:39",G+"model.rs:34","crates/forge-guard/tests/guard.rs:143"],
  "Answer::verdict and FreshSession have no product caller; CommandModels::new is pub only for the test file.",
  "pub fn verdict(&self) -> Option<&Verdict> {",
  "smell")
x("VIS",GC,"crate-internal items declared pub",G+"line/call.rs:82",[G+"line/call.rs:105",G+"line/call.rs:113",G+"line/call.rs:121",G+"line/mod.rs:27",G+"line/mod.rs:57",G+"line/mod.rs:78",G+"line/mod.rs:136",G+"line/mod.rs:207",G+"line/mod.rs:212",G+"line/mod.rs:219",G+"line/mod.rs:250",G+"model.rs:67",G+"model.rs:80",G+"model.rs:85",G+"decider/package.rs:40"],
  "pub items with no caller outside forge-guard (Call::subcommand/exec/launcher/runs_binary, MAX_DEPTH, Dir::known, Word::plain, SimpleCommand::effective, Line::next_stage/variable, chdir, basename, CommandModels::versioned_base/iter/managing); Source is pub in a private module and not re-exported.",
  "pub fn subcommand(&self) -> Option<&'m Subcommand> {",
  "smell")
x("INV1",GC,"command models re-exported",G+"model.rs:8",[FK+"model/command.rs:225",FK+"model/command.rs:621"],
  "forge-guard re-exports forge-packs command model types that are themselves the serde/JsonSchema file format (Options from OptionClasses, Command from CommandFile), so the file shape reaches downstream crates through two paths.",
  "pub use forge_packs::model::command::{ Alone, Command, Declared, Does, Exec, ...};",
  "smell")
x("DOC",GC,"errors building the guard",G+"error.rs:20",[G+"guard.rs:123"],
  "GuardError::Policy says a policy's matcher, behaviour or permission may not compile; only permission rules produce it.",
  "/// A policy's matcher, behaviour or permission does not compile.",
  "smell")
x("DOC",GC,"which permissions the guard decides",G+"guard.rs:27",[FA+"pack/policy.rs:170"],
  "Permissions::All names `forge explain` as a user; only pack policy tests build a guard with All.",
  "/// Every one: what the call's answer would be with the settings applied too (`forge explain`, policy tests).",
  "smell")
x("DR5",PF,"whether a path matches a permission path pattern",G+"permission.rs:158",[G+"guard.rs:260"],
  "path_matches joins a relative path to the root, but permission_holds always passes an absolute path (Context::absolute from cwd); the branch is unreachable and would answer differently (root vs cwd) if reached.",
  "forge_core::relpath::normalize_lexically(&if p.is_absolute() { p.to_path_buf() } else { root.join(p) });",
  "smell")
x("ERR",GC,"source text of a node / tree of a script",G+"line/walk.rs:294",[G+"line/walk.rs:28"],
  "Invalid UTF-8 slices become '' and a set_language failure becomes 'no tree' silently.",
  "src.get(a..b).and_then(|s| std::str::from_utf8(s).ok()).unwrap_or(\"\")",
  "smell")
x("DUP",GC,"reason text of a policy entry",G+"guard.rs:214",[G+"guard.rs:189",G+"guard.rs:223",G+"guard.rs:232"],
  "'the entry's reason, else the policy's description' is written four times.",
  "x.reason.clone().unwrap_or_else(|| p.description.clone())",
  "smell")
x("DOC",GC,"repository paths a command's pathspecs discard",G+"decider/discard.rs:11",[G+"decider/discard.rs:32"],
  "The doc says the subcommand's leading positionals come before the paths; with no more positionals than `leading`, all of them are taken as paths.",
  "if rest.len() > sub.leading { rest[sub.leading..].to_vec() } else { rest.clone() }",
  "smell")
x("INV8","test-harness","tests of a library crate","crates/forge-guard/tests/guard.rs:1",["crates/forge-guard/tests/guard.proptest-regressions:1"],
  "forge-guard carries its own test suite (tables and proptests calling the library), while INV8 says behaviour is tested through the binary; three pub items exist for it.",
  "//! suite (crates/forge-tests) checks one line of each behaviour through the hook; these tables check the reading.",
  "smell")
x("DR3",GC,"command lines a command runs",G+"line/walk/run.rs:117",[],
  "A Script entry whose applet does not match returns Vec::new(), dropping what earlier `runs` entries already gathered; correctness depends on the order the model conversion pushes runs.",
  "_ => return Vec::new(),",
  "smell")
with open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/p10.findings.jsonl","w") as o:
    for d in L: o.write(json.dumps(d)+"\n")
print(len(L))
