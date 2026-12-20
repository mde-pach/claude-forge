M=[]
def m(concept, owner_now, owner_should, impls, diffs, enforce, sev, code="DUP"):
    M.append(dict(concept=concept, owner_now=owner_now, owner_should=owner_should, implementations=impls, differences=diffs, enforce=enforce, _sev=sev, _code=code))

# ---------------- guard-commands ----------------
m("whether an option word is of an option class",
  "none (two functions: forge-guard Opt::is and forge-packs Options::is)",
  "forge-guard line::args (Opt::is over the read Opt; Options::is made private to forge-packs)",
  ["crates/forge-guard/src/line/args.rs:170 Opt::is (owner candidate: by name or by the letters of a cluster)",
   "crates/forge-packs/src/model/command.rs:177 Options::is (copy: exact name only)",
   "crates/forge-guard/src/decider/package.rs:53 Install::has (copy-caller: Options::is on two vocabularies)",
   "crates/forge-guard/src/decider/package.rs:100,107-118 install_at (Options::is)",
   "crates/forge-guard/src/line/walk/run.rs:74,75,77,169 wrapped/given (Options::is)",
   "crates/forge-guard/src/line/call.rs:61,152,153 Call::at/command_after (Options::is)",
   "crates/forge-guard/src/decider/ephemeral.rs:156 Launch::operand (Options::is)",
   "crates/forge-guard/src/decider/discard.rs:25 discarded (Options::is)",
   "crates/forge-guard/src/line/call.rs:154,184,185 and walk/run.rs:177 (Opt::is: the only sites using the letters)"],
  ["`pip install -Ur requirements.txt` (uv project): install_at sees option `-Ur` (not Requirements by name) -> no requirements, package-manager lets it through; `pip install -U -r requirements.txt` is denied",
   "`env -iS 'pip install requests'`: wrapped/given test Split by name -> the script is never parsed; `env -i -S '...'` is",
   "`npx -yp cowsay ./x.js`: Launch::operand misses Package -> no ephemeral-exec finding; `npx -y -p cowsay ./x.js` gives one",
   "`python3 -Im pip install requests` (uv project): command_after tests Module with Options::is on the cluster name `-Im` -> pip is skipped as the option's value and never a command position; its Program test on the next line uses Opt::is and would see a cluster"],
  "Make Options::is pub(crate) in forge-packs (or remove it) and expose only Opt::is(&Options, class); every reader goes through an Opt from args::tokens. CI pattern: `\\.is\\(OptionClass::` outside crates/forge-guard/src/line/args.rs fails.",
  "defect")

m("command position after a runner's module option",
  "forge-guard line::call::command_after",
  "forge-guard line::args (an Opt carrying where its value is: attached or next word)",
  ["crates/forge-guard/src/line/call.rs:153 command_after (owner; returns o.next - 1)",
   "crates/forge-guard/src/line/args.rs:80 tokens (decides attached vs next-word value; Opt has no 'value index')"],
  ["`python3 -mpip install requests` (uv project): tokens gives name -m value pip next=after; o.next-1 is the `-mpip` word -> no model, pip never a command position, not denied; `python3 -m pip install requests` is denied"],
  "Give Opt a typed value position (enum Value{Attached(&str), Next(usize)}) built only by tokens; command_after reads it, no index arithmetic.",
  "defect")

m("one-letter options a single-sign word is written as (option cluster)",
  "none (three readings inside forge-guard args.rs)",
  "forge-guard line::args::Opt::letters",
  ["crates/forge-guard/src/line/args.rs:31 Opt::letters (len>2, not --, alnum body)",
   "crates/forge-guard/src/line/args.rs:97 tokens (is_char_boundary(2), alnum bytes after the sign)",
   "crates/forge-guard/src/line/args.rs:158 Args::has (alnum body, or first letter then '.' or '=')"],
  ["`-i.bak`: Args::has('-i') true; Opt::letters gives only `-i` (first letter) -> agree; `-é`(2-byte): tokens short=false (no char boundary at 2), letters takes the char -> letters ['-é'] but tokens never splits it",
   "`-x=v`: Args::has('-x') true by the '=' rule; Opt::letters([-x]) when clusters off; Opt::is with class [-x] true; agree today, three rules"],
  "One private fn cluster(text, clusters) -> Option<Vec<letter>> in args.rs used by tokens, letters and has.",
  "drift")

m("whether a word is written as an option",
  "none (four tests)",
  "forge-guard line::args::tokens (the one tokenizer; is_option made a thin delegate or removed)",
  ["crates/forge-guard/src/line/mod.rs:255 is_option (`-x`, not `-` alone, never `+x`)",
   "crates/forge-guard/src/line/args.rs:91 tokens (`-` alone positional; `+x` an option when the vocabulary has plus)",
   "crates/forge-guard/src/line/walk/run.rs:193 piped_text (starts_with('-'): `-` alone skipped as an option)",
   "crates/forge-guard/src/decider/package.rs:242 bypass_at venv target (starts_with('-'))",
   "crates/forge-check/src/exec/keys/ops/entries.rs:29 words (value flags paired by hand)"],
  ["`echo - | sh`: piped_text drops `-`; tokens keeps it positional",
   "`python3 -m venv --prompt x /tmp/scratch` (uv project): bypass_at takes `x` as the target (inside the repo) -> denied, while `python3 -m venv /tmp/scratch` is not",
   "`+x` with a plus vocabulary: tokens an option, is_option not"],
  "Read every argument list through args::tokens/Args::read; CI pattern: `starts_with('-')` in crates/forge-guard/src outside line/args.rs fails.",
  "defect")

m("what a command at a position does",
  "forge-guard line::call::Call::does (used by every decider)",
  "forge-guard Call::does (Command::does_with removed from forge-packs)",
  ["crates/forge-guard/src/line/call.rs:87 Call::does (owner: skips options before the subcommand, honours alone, None when subcommands exist and none matched)",
   "crates/forge-packs/src/model/command.rs:523 Command::does_with (copy: subcommand at args[0], ignores alone, falls back to the command's own does)",
   "crates/forge-app/src/hook/runtime/mod.rs:242 Live::only_reads (caller of the copy, decides 09.42/09.43 Read vs Change)"],
  ["Bash `git -C . log forge.lock`: does_with([-C, ., log, forge.lock]) -> None -> Touch::Changes -> internals refusal fires; Call::does reads `git log` -> Read (09.43 says reading is allowed)",
   "a model with subcommands and its own `does: read`, called with an unknown subcommand: does_with -> Read (only reads), Call::does -> None"],
  "Delete Command::does_with; only_reads builds a Call::at(models, words, at, dir, home) and asks does(). clippy disallowed-methods on forge_packs::model::command::Command::does_with.",
  "defect")

m("program and subcommand of a command line (shown to the selector)",
  "none (digest guesses; guard reads it through the model)",
  "forge-guard Call::at (Call.typed)",
  ["crates/forge-guard/src/line/call.rs:35 Call::at (owner: options before the subcommand skipped, longest subcommand)",
   "crates/forge-capabilities/src/digest.rs:161 subcommand (copy: word-shape heuristic, 32 literal)",
   "crates/forge-capabilities/src/digest.rs:172 command_target (copy: name + next plain word)"],
  ["Bash `cat secrets` -> target `cat secrets`: an argument is sent to the remote selector though the disclosure promises no arguments (05.30); Call::at has no subcommand for cat",
   "Bash `git -C repo status` -> digest `git`; Call::at -> `git status`"],
  "command_target calls Call::at and uses Call.typed (or the name alone when the command has no model); delete subcommand(). CI pattern: no `fn subcommand` in forge-capabilities.",
  "defect")

m("a command's arguments read through its option vocabulary",
  "forge-guard line::args::tokens (documented 'the one tokenizer')",
  "forge-guard line::args::tokens",
  ["crates/forge-guard/src/line/args.rs:80 tokens (owner)",
   "crates/forge-guard/src/decider/discard.rs:28 discarded (copy: re-scans for `--`, loses Word.dynamic)",
   "crates/forge-guard/src/decider/package.rs:239 bypass_at venv target (copy: first word not starting with '-')",
   "crates/forge-guard/src/line/walk/run.rs:193 piped_text (copy: echo options skipped by prefix)",
   "crates/forge-check/src/exec/keys/ops/entries.rs:29 words (copy: value flags paired with the next word, no --x=v, no clusters)"],
  ["`F=src/app.py; git restore \"$F\"` with src/app.py changed before the turn: discarded takes `$F` as a literal path -> no cover -> the deny guard does not hold, the call is asked instead of denied",
   "`python3 -m venv --prompt x /tmp/scratch`: target read as `x` (see option-word concept)"],
  "Make Arg/Args the only argument reader: deciders receive Args (positionals keep their Word, so dynamic survives). CI pattern on `.position(|w| w.text == \"--\")` and `starts_with('-')` outside args.rs.",
  "defect")

m("whether a call matcher's variable is set by a declaration command",
  "forge-guard line::walk (Walker::declaration reads assignments)",
  "forge-guard line::walk (SimpleCommand carries the declared names; matcher reads them)",
  ["crates/forge-guard/src/line/walk.rs:214 Walker::declaration (owner: NAME+=v gives NAME)",
   "crates/forge-guard/src/matcher.rs:83 exports_any (copy: split_once('=') on words)",
   "crates/forge-guard/src/line/mod.rs:239 is_assignment (third NAME rule)",
   "crates/forge-guard/src/decider/ephemeral.rs:93 dynamic_name ($VAR name rule)"],
  ["matcher env_any [PATH] on `export PATH+=:/x && make`: exports_any sees name `PATH+` -> does not hold; the walk records PATH"],
  "Store the declared (name, value) pairs on SimpleCommand in the walk; exports_any reads them; one pub(crate) fn var_name(s) in line/mod.rs for all NAME rules.",
  "defect")

m("quote and escape removal of a shell word",
  "none (grammar walk and fallback tokenizer each decide)",
  "forge-guard line::walk::word (unescape_* functions shared by the tokenizer)",
  ["crates/forge-guard/src/line/walk/word.rs:79 unescape_bare, :96 unescape_dquoted, :119 unescape_ansi, :20 raw strip (grammar)",
   "crates/forge-guard/src/line/lex.rs:105 single_quoted, :115 double_quoted, :129 plain (tokenizer copies)"],
  ["a line with a syntax error holding \"a\\<newline>b\": tokenizer word `a\\\\\\nb` (backslash-newline kept), grammar word `ab`",
   "`$'a\\tb'` on a line with a syntax error: tokenizer has no ANSI-C quoting, reads `$a\\tb`; grammar gives `a<TAB>b`"],
  "The tokenizer calls word.rs's unescape_bare/unescape_dquoted/unescape_ansi on the raw quoted slice; lex.rs keeps only splitting.",
  "drift")

m("redirection and heredoc reading",
  "none (grammar walk and tokenizer)",
  "forge-guard line::walk::redirect",
  ["crates/forge-guard/src/line/walk/redirect.rs:118 file_redirect, :85 heredoc, :94 heredoc bodies (grammar)",
   "crates/forge-guard/src/line/lex.rs:173 redirect, :208 heredoc, :227 heredoc_bodies (tokenizer copies; tab stripping for <<- written twice)",
   "crates/forge-guard/src/line/lex.rs:54 end_command vs crates/forge-guard/src/line/walk.rs:177 new_pipeline (pipeline numbering in both)"],
  ["no input found where they differ today (readers agree); two copies of operator tables and tab stripping"],
  "Operator table and heredoc tab stripping as one private module used by both readers.",
  "drift")

m("whether a line's text names a launcher",
  "forge-guard decider::ephemeral::names_launcher (raw text)",
  "forge-guard Line (parsed commands and positions)",
  ["crates/forge-guard/src/decider/ephemeral.rs:68 names_launcher (copy: raw text split on non [A-Za-z0-9-_./])",
   "crates/forge-guard/src/line/walk.rs:49 parse / crates/forge-guard/src/line/lex.rs:11 split (owner readers)"],
  ["`$TOOL cowsay  # like npx` with TOOL unassigned: dynamic_name falls back to names_launcher, the comment word npx makes it true -> 'cannot be checked' finding; the parsed line names no launcher"],
  "Read Line.commands positions (and Line.variables) instead of the text; CI pattern: `.line.text.split(` in deciders fails.",
  "defect", code="DR8")

m("setup statements of the shell (05.30)",
  "forge-guard line::builtins (SETUP restates CHDIR, POPD, DECLARE)",
  "forge-guard line::builtins (SETUP built from CHDIR+POPD+DECLARE+others)",
  ["crates/forge-guard/src/line/mod.rs:40 SETUP", "crates/forge-guard/src/line/mod.rs:32 CHDIR", ":34 POPD", ":38 DECLARE"],
  ["none today; adding a DECLARE builtin leaves SETUP behind"],
  "Build SETUP as a const concatenation (or a fn) of the other tables.",
  "drift")

m("directory a cd moves to",
  "forge-guard line::chdir (plus Walker::moves_to)",
  "forge-guard line::chdir",
  ["crates/forge-guard/src/line/mod.rs:219 chdir (owner)", "crates/forge-guard/src/line/walk/run.rs:90 Walker::moves_to (cd alone goes home decided again at :100)",
   "crates/forge-core/src/relpath.rs:33 resolve (dynamic test skipped once a home prefix matched)"],
  ["`cd \"$HOME/$P\" && pip install requests` (root /home/u/proj, uv project): chdir lets $HOME through, resolve keeps `$P` literally -> Dir Known(/home/u/$P) outside the repo -> package-manager off, not denied"],
  "chdir alone decides; a dynamic word other than exactly $HOME/${HOME} is Unknown; moves_to delegates.",
  "defect")

m("absolute path of a path a call names",
  "none (forge-guard Context::absolute and three forge-app copies)",
  "forge-guard Context::absolute (or forge-core relpath::resolve with one fallback), forge-app calls it",
  ["crates/forge-guard/src/context.rs:74 Context::absolute (owner: ~ and $HOME expanded, fallback cwd.join normalised)",
   "crates/forge-app/src/hook/decide/pre.rs:41 absolute (copy, same answer)",
   "crates/forge-app/src/hook/decide/events.rs:169 absolute_path (copy: no ~ expansion) used by repo_path (test edits, manifest adds, mirror)",
   "crates/forge-guard/src/decider/package.rs:135 inside (copy: resolves and starts_with(root))",
   "crates/forge-guard/src/permission.rs:151 path_matches (joins relative to root, unreachable)"],
  ["Edit of `~/proj/pyproject.toml` with root /home/u/proj: internals and policies see /home/u/proj/pyproject.toml; repo_path gives None -> manifest_adds and the test-edit ask skip it, the file is mirrored as outside",
   "Edit of `~/notes.md`: repo_path judges `<cwd>/~/notes.md` (an outside file that does not exist)"],
  "One fn in forge-core relpath (resolve with cwd fallback) taking a typed WrittenPath; forge-app's absolute_path deleted; CI pattern: `normalize_lexically(&if p.is_absolute()` outside forge-core.",
  "defect")

m("whether a repository path is at or under another",
  "none (four inline copies)",
  "forge-core relpath (fn covers(dir, path))",
  ["crates/forge-guard/src/decider/discard.rs:56 covers", "crates/forge-app/src/hook/cache.rs:47 Placed::covers", "crates/forge-model/src/units.rs:122", "crates/forge-apply/src/place.rs:75"],
  ["agree today on '' (everything) and prefix+'/'; Placed::covers is used for 'unit holding a path' where the model's deepest unit differs (see units-placement group: a root-only policy applies in a nested unit pkg/)"],
  "forge-core relpath::covers; CI pattern `starts_with(&format!(\"{d}/\"))`.",
  "drift")

m("permission rule syntax (Tool(specifier))",
  "none (schema regex, load split, guard parse, policy-case parse)",
  "forge-packs load (parse once into a typed PermissionRule in the Catalog; DR1), forge-guard matches it",
  ["crates/forge-packs/src/model/items.rs:750-755 schema regex ^[A-Za-z][A-Za-z0-9_*-]*(\\(.+\\))?$",
   "crates/forge-packs/src/load/items/policy.rs:74-80 controls (split_once('('), tool checked against FileTool only)",
   "crates/forge-guard/src/permission.rs:78 PermissionRule::parse (owner today, at guard build)",
   "crates/forge-app/src/pack/policy.rs:71 text_call (policy cases: tool alnum or _)"],
  ["`Read(src/**` (no closing paren, via: hook): load accepts, Guard::new fails in hook planning -> every PreToolUse ends in a GuardError note and no policy decides",
   "`Bash()`: schema refuses, parse accepts as every Bash call",
   "case `mcp__my-srv__x(arg)`: text_call refuses the '-' and runs it as a shell command; the guard accepts the tool"],
  "Parse at load into forge-packs model PermissionRule{tool, spec}; forge-guard compiles from it; text_call uses the same parser; the String field disappears (type only the loader makes).",
  "defect")

m("what the guard reads a call as (Act)",
  "forge-app hook/decide/pre.rs act (session)",
  "forge-app host (one fn building Act from a typed Call, used by hooks and forge pack test)",
  ["crates/forge-app/src/hook/decide/pre.rs:117 act (owner)",
   "crates/forge-app/src/pack/policy.rs:131 PolicyRun::decides (copy)"],
  ["policy permission `WebFetch(domain:example.com)` with case `WebFetch(domain:example.com)`: pack test passes Act::Other(Some(arg)) -> decided; the session passes Act::Other(None) -> never decides",
   "permission `Glob` (via hook) and case calls [{tool: Glob}] (no path): pack test Act::Other(None) -> the File/Other branch of PermissionRule::matches holds -> decided; a session Glob call without path gives Act::Files(Glob, []) -> no path -> no opinion",
   "a server read/edit tool: session Act::Files(Read|Edit, paths), pack test Act::Other"],
  "forge pack test builds a host Call (wire::call_from) and goes through pre.rs act; make act pub(crate) in host and the copy is deleted.",
  "defect")

m("lookups the guard makes of project and machine (Surroundings)",
  "forge-guard context::Surroundings (trait with file-system default methods)",
  "forge-guard Surroundings without defaults (pure); forge-app world adapters implement exists/is_executable via forge-core fs",
  ["crates/forge-guard/src/context.rs:20 Surroundings (trait; :25 exists and :30 is_executable read the file system by default)",
   "crates/forge-app/src/hook/runtime/mod.rs:181 Around (session)",
   "crates/forge-app/src/pack/policy.rs:24 CaseSurroundings (forge pack test)",
   "crates/forge-check/src/exec/records.rs:120 Detached (records)",
   "crates/forge-guard/tests/guard.rs:56 World (test double)",
   "crates/forge-core/src/fs.rs:58 is_executable (owner of the executability test)"],
  ["Around: facts failure -> has_role false, role_is_empty true; CaseSurroundings: `|| !root.exists()` never true; Detached: everything unknown. is_executable body identical to forge-core fs::is_executable (third copy)"],
  "Remove default bodies (INV3: forge-guard pure); adapters delegate to forge_core::fs; clippy disallowed std::fs in forge-guard.",
  "drift", code="INV3")

m("behaviour state of a policy for an agent",
  "forge-guard BehaviourCounts trait; three adapters",
  "forge-app hook store (one adapter), forge pack test reuses it",
  ["crates/forge-guard/src/guard.rs:32 BehaviourCounts (port)", "crates/forge-app/src/hook/decide/pre.rs:32 Counts (session, keyed RuleId)",
   "crates/forge-app/src/pack/policy.rs:50 NoCounts (pack test, keyed String; name says no counts)", "crates/forge-guard/src/guard.rs:39 FreshSession (dead: tests only)"],
  ["same answer (stored state or default); NoCounts keys by String: an id rendered differently would miss"],
  "One adapter type over BTreeMap<RuleId, BehaviourState>; delete FreshSession.",
  "smell")

m("moment in milliseconds from seconds",
  "forge-guard behaviour::Moment (after) and forge-app (hook, pack test)",
  "forge-guard Moment::from_secs",
  ["crates/forge-guard/src/behaviour.rs:24 Moment::after (×1000)", "crates/forge-app/src/hook/decide/pre.rs:143 Moment(now*1000)", "crates/forge-app/src/pack/policy.rs:142 Moment(1_000_000)"],
  ["agree today"],
  "Moment::from_secs constructor; tuple field private (type only forge-guard makes).",
  "drift", code="LIT")

m("words of a simple command that may name a file",
  "none (forge-guard behaviour and forge-app pre)",
  "forge-guard SimpleCommand (fn argument_words)",
  ["crates/forge-guard/src/behaviour.rs:99 command_names_file", "crates/forge-app/src/hook/decide/pre.rs:54 touched (Shell arm)"],
  ["agree today (non-position words); touched also adds writing redirect targets, behaviour does not: `cat x > forge.lock` names forge.lock for internals but not for a call matcher's files"],
  "SimpleCommand::argument_words() in forge-guard; both callers use it.",
  "drift")

m("whether an install changes the project's packages",
  "forge-guard decider::package Install::changes_project (private)",
  "forge-guard Install::changes_project (made pub)",
  ["crates/forge-guard/src/decider/package.rs:57 changes_project (owner: source != DryRun && !elsewhere; DryRun from the subcommand vocabulary only)",
   "crates/forge-check/src/exec/records.rs:155 installs (copy: inst.elsewhere || inst.has(DryRun) over both vocabularies)"],
  ["a dry-run option declared in the command model's top-level options (not the subcommand's): package decider treats the install as changing packages, forge-check records skip it as a dry run"],
  "Expose changes_project; records calls it. The Install fields become private.",
  "drift")

m("whether a word names a local path or package",
  "forge-guard decider::package::is_local",
  "forge-guard decider::package::is_local",
  ["crates/forge-guard/src/decider/package.rs:63 is_local", "crates/forge-guard/src/decider/ephemeral.rs:190 classify (inline starts_with(['.', '/', '~']))", "crates/forge-guard/src/decider/ephemeral.rs:210 initializer (inline)"],
  ["ephemeral classify/initializer ignore the model's `local` prefixes (they test exec.paths + starts_with): a spec matching a `local` prefix of the model (e.g. `file:`) is local for the package decider and a remote spec for ephemeral-exec"],
  "ephemeral calls is_local(word, &model.local).",
  "drift")

m("nearest directory at or above holding something",
  "forge-core relpath::ancestors (relative)",
  "forge-core relpath (absolute variant with a stop)",
  ["crates/forge-guard/src/decider/ephemeral.rs:107 installed (own loop, '.git' literal)", "crates/forge-core/src/relpath.rs:75", "crates/forge-launcher/src/pin.rs:81", "crates/forge-app/src/hook/scope.rs:95 nearest"],
  ["ephemeral stops at a directory holding `.git` (a nested repo) while scope::nearest stops at the git toplevel"],
  "forge-core relpath::nearest_up(start, stop, pred).",
  "smell")

m("reason text of a policy entry",
  "forge-guard Guard (four inline fallbacks)",
  "forge-guard Compiled (fn reason_of(entry_reason))",
  ["crates/forge-guard/src/guard.rs:189", ":214", ":223", ":232 (x.reason.or(p.description))"],
  ["agree today"],
  "One private fn on Compiled.",
  "smell")

m("package-add detail text (it adds a, b and c)",
  "forge-guard (two places)",
  "forge-guard decider::package",
  ["crates/forge-guard/src/guard.rs:225 controls (edits)", "crates/forge-guard/src/decider/package.rs:161 package_add (commands)"],
  ["agree today"],
  "One fn adds_detail(names) in decider::package.",
  "smell")

m("list of names for a person (a, b and c)",
  "none",
  "forge-core text",
  ["crates/forge-guard/src/decider/package.rs:152 list", "crates/forge-extensions/src/support/text.rs:30 and_list"],
  ["identical today"],
  "forge-core text::and_list; CI pattern on `format!(\"{} and {last}\"`.",
  "smell")

m("compiled guard entry",
  "forge-packs model Guard; forge-guard CompiledGuard field copy",
  "forge-packs model Guard (borrowed by forge-guard)",
  ["crates/forge-packs/src/model/items.rs:775 Guard", "crates/forge-guard/src/guard.rs:75 CompiledGuard"],
  ["field-for-field copy; commands Option<Vec> = every command (DR4) in both"],
  "Hold &Guard in Compiled; replace Option<Vec> by an enum Commands{Every, Matching(Vec)}.",
  "smell")

m("parse of a command line run from a directory",
  "forge-guard Guard::parse (only tests call it)",
  "forge-guard Line::parse with Start built by one constructor",
  ["crates/forge-guard/src/guard.rs:155 Guard::parse", "crates/forge-app/src/hook/runtime/mod.rs:253 Live::line", "crates/forge-check/src/exec/records.rs:147 installs", "crates/forge-capabilities/src/digest.rs:173 command_target", "crates/forge-app/src/pack/policy.rs:140 (uses Guard::parse)"],
  ["records.rs passes home None (cd ~ unknown), the hook passes the home; digest from root not cwd"],
  "Start::new(cwd, home) the only constructor; Guard::parse removed or used everywhere.",
  "smell")

m("compiled regular expression of pack data",
  "forge-packs model::values::Pattern (fancy_regex) and two regex-crate copies",
  "forge-packs Pattern",
  ["crates/forge-packs/src/model/values.rs:22 Pattern::new (fancy_regex, 02.55 message)", "crates/forge-packs/src/model/command.rs:46 pattern (regex crate)", "crates/forge-packs/src/model/guard.rs:49 regex (regex crate, (?s))"],
  ["`(?=x)` in a command model's declared.spec is refused, accepted in a Pattern field; `.` crosses newlines only in guard regexes"],
  "One compile fn with a flags parameter; clippy disallowed regex::Regex::new in forge-packs model.",
  "drift")

m("fact name of a command-model field",
  "forge-packs model::command::fact deserializer",
  "same",
  ["crates/forge-packs/src/model/command.rs:42 fact", "crates/forge-packs/src/model/command.rs:664 Command::try_from managed_by (FactName::parse inline)"],
  ["agree today"],
  "managed_by uses the fact deserializer.",
  "smell")

m("command text shown in a finding (shell quoting of command words)",
  "forge-core shell::join (owner); forge-guard text_from copy",
  "forge-core shell::join",
  ["crates/forge-core/src/shell.rs:14 join", "crates/forge-guard/src/line/mod.rs:151 SimpleCommand::text_from (copy)", "crates/forge-guard/src/line/walk/run.rs:227 join_texts (unquoted by design, eval text)"],
  ["word `it's here`: text_from shows 'it's here' (unbalanced); join gives 'it'\\''s here'", "word `a;b`: text_from bare, join quotes"],
  "text_from calls forge_core::shell::join.",
  "drift")

m("two sandbox entries at one depth conflict (merge of sandbox values)",
  "none (load and apply decide separately)",
  "forge-packs (typed SandboxValue with a merge rule used by load and forge-apply)",
  ["crates/forge-packs/src/load/items/policy.rs:147 check_sandbox_keys", "crates/forge-apply/src/desired/mod.rs:259,285 policies merge"],
  ["two same-depth policies with sandbox filesystem.allowWrite '{a}' and '{b}': load error 'both set sandbox', apply would merge both lists"],
  "SandboxValue::merge in forge-packs used by both.",
  "defect")

m("logical records of a file (continuations joined)",
  "forge-check exec::records (engine) and forge-extensions docker",
  "forge-check exec::records (exposed to pack code through forge-sdk)",
  ["crates/forge-check/src/exec/records.rs:17 records", "crates/forge-extensions/src/docker/nonroot.rs:108 records", "crates/forge-extensions/src/docker/nonroot.rs:78 stages (vs packs/docker/data/dockerfile.yaml)"],
  ["Dockerfile with CRLF line ends and `\\` continuations: nonroot strips \\r then joins; the engine's `\\\\[ \\t]*$` does not match before \\r -> records differ"],
  "sdk exposes the engine's records reader; the extension calls it.",
  "defect")

m("forge commands the agent may run / name of the use subcommand",
  "none (forge-app AGENT_COMMANDS, forge-capabilities USE, clap)",
  "forge-cli clap table (one command table carrying 'agent may run'); forge-capabilities reads USE from it",
  ["crates/forge-app/src/check.rs:53 AGENT_COMMANDS (+ 'statusline' inline :63)", "crates/forge-capabilities/src/deliver.rs:17 USE", "crates/forge-cli/src/cli.rs (clap)", "crates/forge-capabilities/src/session.rs:174 loads (USE at at+1)"],
  ["renaming `use` in clap: on-demand lines and load counting still say `use`; AGENT_COMMANDS allows the old word"],
  "One const table of subcommands with an agent flag in forge-core (or forge-cli exported down); CI pattern on '\"use\"' literals.",
  "drift")

m("command line that loads a capability or catalogue (claude-forge use <name>)",
  "forge-capabilities deliver::on_demand_line (PROGRAM + USE)",
  "forge-capabilities deliver (fn use_command(name))",
  ["crates/forge-capabilities/src/deliver.rs:29 on_demand_line", "crates/forge-app/src/catalogue.rs:158 (literal claude-forge use)", "crates/forge-app/src/report/text.rs:178 (literal)", "crates/forge-packs/src/load/migrations.rs:168 desugar (literal)", "crates/forge-apply/src/desired/mod.rs:119 USE_ALLOW `Bash(claude-forge use *)`"],
  ["agree while PROGRAM = claude-forge; a renamed PROGRAM leaves four literals"],
  "fn use_command(name) in forge-core next to PROGRAM; CI pattern `claude-forge use` outside it.",
  "drift")

m("program name in messages to the person",
  "forge-core PROGRAM",
  "forge-core PROGRAM",
  ["crates/forge-core/src/lib.rs:38 PROGRAM", "crates/forge-core/src/lib.rs:41 is_forge ('forge' alias)", "crates/forge-capabilities/src/store.rs:52 OffReason texts `forge apply --user`", "crates/forge-capabilities/src/error.rs:111 KeyRefused", "crates/forge-apply/src/desired/commit.rs:12,18 CHECK/GIT_HOOK (claude-forge literal)"],
  ["selector off: `claude-forge status` tells to run `forge apply --user`, which does not exist when only claude-forge is installed"],
  "Messages format PROGRAM; CI pattern on '`forge ' in strum texts.",
  "defect", code="NAME")

# ---------------- hooks-session ----------------
m("Claude Code event of a hook word",
  "none (host ROWS and EventName strum props)",
  "forge-app host::hooks ROWS (one table; EventName gets its claude event from it)",
  ["crates/forge-app/src/host/hooks.rs:51 ROWS", "crates/forge-app/src/hook/event.rs:16,59 EventName props / default_claude_event", "crates/forge-app/src/host/hooks.rs:82 TRIGGER_HOOK (restates EventName::Trigger)", "crates/forge-app/src/host/wire.rs:208 parse (falls back to the prop)"],
  ["post-tool-types: registered at PostToolBatch, EventName says PostToolUse; stdin without hook_event_name -> answered as PostToolUse (Wake today, no visible effect)"],
  "EventName carries the row (a table cell per variant, INV7 inside host); delete the strum props.",
  "drift")

m("timeout of a hook entry",
  "host ROWS (timeouts) and hook::budgets copies",
  "forge-app host::hooks ROWS; Budgets derive from it",
  ["crates/forge-app/src/host/hooks.rs:54,62 ROWS 180/60", "crates/forge-app/src/hook/budgets.rs:91 PRE_TOOL_TIMEOUT 180", "crates/forge-app/src/hook/budgets.rs:93 POST_TOOL_TIMEOUT 60"],
  ["agree today; review budget and post_tool_wait follow a copy (doc says derived)"],
  "Budgets::SPEC reads hooks::timeout(\"pre-tool\") (const fn over ROWS).",
  "drift")

m("per-hook-word behaviour (spinner, not-installed message, locks while deciding)",
  "inline matches on hook word strings / EventName",
  "the event table (one row per hook word)",
  ["crates/forge-app/src/host/hooks.rs:139 spinner", "crates/forge-app/src/host/hooks.rs:127 wrapper (session-start message)", "crates/forge-app/src/hook/event.rs:66 locks_while_deciding"],
  ["n/a: decisions on names (DR3)"],
  "Columns of the event table.",
  "smell", code="DR3")

m("hook wrapper command (run Forge when installed)",
  "none (host wrapper, forge-apply CHECK/GIT_HOOK)",
  "forge-core (fn installed_wrapper(call, missing)) used by host and forge-apply",
  ["crates/forge-app/src/host/hooks.rs:122 wrapper (PROGRAM)", "crates/forge-apply/src/desired/commit.rs:12 CHECK (claude-forge literal)", "crates/forge-apply/src/desired/commit.rs:18 GIT_HOOK"],
  ["PROGRAM renamed: hooks follow, the commit check does not"],
  "One wrapper fn; CI pattern `command -v claude-forge`.",
  "drift")

m("hook event of a Forge hook wrapper command (test harness)",
  "none (two parsers in forge-tests)",
  "forge-tests one parser (inverse of the product wrapper format)",
  ["crates/forge-tests/src/fixtures.rs:467 hook_event_of", "crates/forge-tests/src/session.rs:455 forge_hook_of", "crates/forge-tests/tests/forge/s10_apply/entries.rs:221 wrapper (expected value with product escaping)"],
  ["`sh -c '... exec claude-forge hook pre-tool --x'`: forge_entries says `pre-tool --x`, dispatch runs `pre-tool`", "`claude-forge hook stop` (no exec): dispatch runs it, forge_entries ignores it"],
  "One fn in forge-tests fixtures used by both.",
  "drift")

m("whether this level is applied (store used, opinion held)",
  "none (three answers)",
  "forge-app hook::scope::Scope::applied",
  ["crates/forge-app/src/hook/scope.rs:81 Scope::applied (owner)", "crates/forge-app/src/hook/mod.rs:111 keeps_state (copy: user level always)", "crates/forge-app/src/hook/decide/events.rs:20 applied_project (project level only)"],
  ["user-level hook without a user record: keeps_state true -> the store is locked, loaded and written; Scope::applied false -> no opinion"],
  "keeps_state delegates to Scope::applied; applied_project = applied() && level==Project; make the Applied field private to scope.",
  "drift")

m("deny response with a reason",
  "two helpers",
  "forge-app hook::response (Response::deny)",
  ["crates/forge-app/src/hook/decide/agents.rs:11 deny", "crates/forge-app/src/hook/decide/pre.rs:27 deny"],
  ["identical"],
  "One constructor on Response/Decision.",
  "smell")

m("whether a person attends / Claude Code entrypoint values",
  "two constants in forge-app hook (outside host)",
  "forge-app host (entrypoint table)",
  ["crates/forge-app/src/hook/mod.rs:51 PRINT_ENTRYPOINT 'sdk-cli'", "crates/forge-app/src/hook/review.rs:95 UNATTENDED", "crates/forge-app/src/hook/mod.rs:54 OSC9_TERMINALS"],
  ["agree today"],
  "Host table of entrypoints with attendance and rewake columns.",
  "drift")

m("MCP tool name of a server tool (mcp__<server>__<tool>)",
  "none (four places, two crates outside host)",
  "forge-app host (compose + parse) ; forge-apply and forge-guard receive typed names",
  ["crates/forge-app/src/host/hooks.rs:95 names (compose)", "crates/forge-app/src/host/wire.rs:74 server_tool (parse)", "crates/forge-apply/src/desired/mod.rs:334 servers (compose mcp__<server>)", "crates/forge-guard/src/permission.rs:139 matches (parse prefix + '__')"],
  ["agree today"],
  "host::mcp module; INV7 check in scripts/ci/architecture.py for `mcp__` outside host.",
  "drift", code="INV7")

m("whether a prompt is the person's",
  "none (wire and transcript in host; markers in forge-capabilities)",
  "forge-app host (one fn person_prompt over text)",
  ["crates/forge-app/src/host/wire.rs:179 event (Prompt arm)", "crates/forge-app/src/host/transcript.rs:15 person_prompt", "crates/forge-capabilities/src/digest.rs:114 is_claude_code_message (markers)"],
  ["whitespace-only prompt: hook says Person (turn opens), transcript says not (last turn not reset)"],
  "One host fn; markers moved into host (INV7).",
  "drift")

m("what a tool call names (target)",
  "host (two readers)",
  "forge-app host wire (one fn target(name, input))",
  ["crates/forge-app/src/host/wire.rs:85,89 claude_paths/tool_of", "crates/forge-app/src/host/transcript.rs:7 raw_target", "crates/forge-app/src/host/mod.rs:76 paths", "crates/forge-app/src/pack/policy.rs:100 calls_of (first path)"],
  ["input {file_path: \"\", path: \"src\"}: wire drops the empty one -> src; transcript and policy cases take \"\""],
  "host::paths returns non-empty only.",
  "drift")

m("reviewer agent name and definition path",
  "host REVIEWER and forge-apply REVIEWER_FILE",
  "forge-app host (path computed from REVIEWER, given to forge-apply)",
  ["crates/forge-app/src/host/mod.rs:81 REVIEWER", "crates/forge-apply/src/desired/mod.rs:122 REVIEWER_FILE", "crates/forge-apply/src/desired/mod.rs:232 Builder::reviewer"],
  ["agree today"],
  "forge-apply receives the path in its inputs; CI pattern quality-reviewer outside host.",
  "drift")

m("working repository of a run (scope root)",
  "none (hook, CLI, launcher)",
  "forge-app project (one fn root_of(cwd_chain)) used by hooks and CLI; launcher keeps its own only for start dir",
  ["crates/forge-app/src/hook/scope.rs:107 resolve_at (input cwd > CLAUDE_PROJECT_DIR > cwd > '/', nearest forge.lock/forge.yaml under git top)", "crates/forge-app/src/project.rs:55 repository (CLAUDE_PROJECT_DIR > cwd, git top)", "crates/forge-launcher/src/lib.rs:70 Situation::read (cwd.join(CLAUDE_PROJECT_DIR))"],
  ["forge.yaml only in /r/sub of git repo /r: hooks root /r/sub (RepoId of /r/sub, session store and notes there), forge apply/check use /r", "relative CLAUDE_PROJECT_DIR: launcher joins it to cwd, forge-app uses it raw"],
  "One resolver in forge-app project; scope calls it.",
  "defect")

m("lazy planning of one hook process (catalog, configs, decisions, facts, plan of a level)",
  "forge-app project::Loaded (CLI) and hook runtime Planning (copy)",
  "forge-app project::Loaded (Planning wraps it in OnceCells)",
  ["crates/forge-app/src/project.rs:81-227 Loaded::load/project/decisions/facts/plan", "crates/forge-app/src/hook/runtime/planning.rs:42,71,85,108,119,131,142 Planning::*", "crates/forge-app/src/hook/runtime/planning.rs:244 ToolsConfigured vs crates/forge-app/src/wiring.rs:364"],
  ["pack load errors: hook keeps 3 joined by '; ', CLI all as lines", "config refusal: hook Issues::to_string, CLI refused() lines"],
  "Planning holds a Loaded and calls its methods; ToolsConfigured has one type with an optional recorder.",
  "drift")

m("key of the session plan",
  "forge-app hook::cache PlanCache",
  "forge-app hook::cache (fn key(repo))",
  ["crates/forge-app/src/hook/cache.rs:406,413 PlanCache", "crates/forge-app/src/exec.rs:67 plan_key (second reader: 'project.json', untyped 'key')", "crates/forge-app/src/activate.rs:109 (uses plan_key)"],
  ["agree while the file name and field stay"],
  "PlanCache::key(home, repo) pub(crate); exec calls it.",
  "drift", code="DR9")

m("export lines of the agent's shell (shell quoting of a word)",
  "forge-core shell::quote (owner) ; three hand quotings",
  "forge-core shell::quote",
  ["crates/forge-core/src/shell.rs:4 quote", "crates/forge-app/src/activate.rs:37 Activated::exports (PATH unquoted)", "crates/forge-app/src/activate.rs:171 quoted (always quotes)", "crates/forge-app/src/hook/decide/events.rs:60 session_env (PATH unquoted, var in bare single quotes)", "crates/forge-app/src/exec.rs:93", "crates/forge-app/src/servers.rs:441 shell_word"],
  ["repository at '/Users/me/My Projects/app' without CLAUDE_ENV_FILE: `export PATH=/Users/me/My Projects/app/.venv/bin:$PATH` -> PATH=/Users/me/My", "FORGE_HOME under '/Users/a b/': the env-file PATH line breaks; a personal layer path holding ' breaks the export"],
  "All export lines through shell::quote; CI pattern `export PATH={}`.",
  "defect")

m("test file a test-edits rule judges",
  "none (hook by role marker, forge-check by roles map or glob)",
  "forge-model ProjectFacts::is_marked(Tests) (request carries the answer)",
  ["crates/forge-app/src/hook/runtime/mod.rs:312 Live::test_edits (is_marked; in_effect and audience re-derived)", "crates/forge-check/src/functions/tests.rs:226 test_edits (request.roles or r.files.is_match on a unit-relative path)", "crates/forge-model/src/facts.rs:324 is_marked"],
  ["forge-check matches the role glob on the unit-relative path, the hook on the repository path: a tests glob `tests/**` and pkg/tests/test_a.py in unit pkg can be judged by one and not the other (unverified which way the model marks it)"],
  "ActionRequest carries the tests-marked files from the model; delete the glob test in forge-check.",
  "drift")

m("test-edit gate of an edit call",
  "three inline gates",
  "forge-app hook Ports::test_edits (single gate)",
  ["crates/forge-app/src/hook/decide/post.rs:74 approvals", "crates/forge-app/src/hook/decide/pre.rs:182 test_edit_ask", "crates/forge-app/src/hook/runtime/mod.rs:323 Live::test_edits (gates again on rules)"],
  ["agree today; uses Placed::covers (prefix) where Live::test_edits uses at_path (deepest unit)"],
  "Ports::test_edits alone gates.",
  "drift")

m("whether the plan has a type check",
  "inline predicate x4",
  "SessionPlan::has_type_check",
  ["crates/forge-app/src/hook/decide/post.rs:18 kept_for_types", "crates/forge-app/src/hook/decide/post.rs:274", "crates/forge-app/src/hook/runtime/types.rs:74,80"],
  ["identical"],
  "Method on SessionPlan.",
  "smell")

m("id of a call a snapshot collects",
  "post.rs snapshot_id",
  "Ctx::snapshot_id",
  ["crates/forge-app/src/hook/decide/post.rs:23 snapshot_id", "crates/forge-app/src/hook/decide/pre.rs:240 inline"],
  ["identical"],
  "Method on Ctx.",
  "smell")

m("forge-failure note of a failure",
  "forge-app hook decide::failed",
  "decide::failed",
  ["crates/forge-app/src/hook/decide/mod.rs:465 failed", "crates/forge-app/src/hook/mod.rs:102,124,142", "crates/forge-app/src/hook/runtime/effects.rs:19", "crates/forge-app/src/hook/runtime/mod.rs:431", "crates/forge-app/src/hook/turn.rs:294,401"],
  ["texts formatted per site"],
  "Note::forge_failure(context, err) the only constructor of ForgeFailure in forge-app.",
  "smell")

m("Claude Code configuration directory and user settings",
  "forge-core Env::claude_config_dir",
  "forge-app host (INV7) over a forge-core env port",
  ["crates/forge-core/src/world/env.rs:169 claude_config_dir", "crates/forge-app/src/project.rs:63 claude_dir", "crates/forge-app/src/pipeline.rs:144 user_plugins (settings.json, enabledPlugins)", "crates/forge-apply/src/place.rs:215", "crates/forge-tests/src/project.rs:114 user_claude_dir (ignores CLAUDE_CONFIG_DIR)", "crates/forge-tests/src/fixtures.rs:397 user_settings"],
  ["tests: CLAUDE_CONFIG_DIR set -> product writes there, harness reads ~/.claude"],
  "host::settings module; INV7 CI check for 'enabledPlugins'.",
  "drift", code="INV7")

m("command line as the agent's Bash runs it (test harness)",
  "none (three harness helpers)",
  "forge-tests Session::agent_bash",
  ["crates/forge-tests/src/session.rs:392 agent_bash", "crates/forge-tests/src/session.rs:421 bash_through", "crates/forge-tests/tests/forge/s09_session/start.rs:211 in_shell", "crates/forge-tests/tests/forge/s06_tools/provisioning.rs:459 inline"],
  ["SessionStart exported PATH to a venv: bash_through('python -c 1') runs the system python, agent_bash the venv's"],
  "bash_through runs through agent_bash.",
  "drift")

m("whether the agent woke (exit 2) (test harness)",
  "HookResponse::wakes",
  "HookResponse::wakes",
  ["crates/forge-tests/src/session.rs:661 wakes", "crates/forge-tests/tests/forge/s09_session/post_tool.rs:264 wake", "crates/forge-app/src/host/wire.rs:45 WAKE_EXIT"],
  ["agree"],
  "post_tool.rs uses wakes().",
  "smell")

m("exit code of a hook call",
  "host Emitted.code (i32) and forge-cli conversion",
  "host Emitted with a typed exit enum",
  ["crates/forge-app/src/host/wire.rs:45 WAKE_EXIT / Emitted.code", "crates/forge-cli/src/main.rs:273 hook_call (u8::try_from(..).unwrap_or(0))"],
  ["an out-of-range code becomes 0 (success)"],
  "enum HookExit{Done, Wake} -> u8 in host.",
  "smell", code="ERR")

m("internals of Forge a path belongs to",
  "forge-core Home::contains (physical) and hook Live::internal (lexical for path/launch roots)",
  "forge-core Home (one fn classify(path))",
  ["crates/forge-app/src/hook/runtime/mod.rs:463 Live::internal", "crates/forge-core/src/world/home.rs:157 contains", "crates/forge-app/src/hook/runtime/mod.rs:61 canonical_parent vs crates/forge-core/src/world/home.rs:311 physically"],
  ["a Read of a launcher under <cache>/launch reached through a symlinked directory: Live::internal's PathDir test is lexical -> misses; home.contains resolves physically -> Internal::Root -> refused although a PATH directory is readable (09.44)"],
  "Home::internal(path) -> Internal in forge-core.",
  "drift")

# ---------------- capabilities ----------------
m("active items and the name the agent uses for them",
  "none (forge-capabilities gather, forge-app catalogue::active)",
  "forge-model Plan (active items with names, one rule for capabilities and catalogues)",
  ["crates/forge-capabilities/src/gates.rs:40 Capabilities::gather (sorted by pack id)", "crates/forge-app/src/catalogue.rs:18 active (plan order; doc says by id)", "crates/forge-capabilities/src/gates.rs:12 ActiveCapability vs crates/forge-app/src/catalogue.rs:12 ActiveCatalogue"],
  ["catalogue listing order differs from capability order for two packs listed out of id order", "capability acme/x and catalogue other/x both active: each keeps the short name x (uniqueness per kind); `claude-forge use x` silently returns the capability"],
  "One fn in forge-model: active_named(items) used by both; names unique across both kinds.",
  "drift")

m("active item named by the agent (use resolution)",
  "forge-capabilities Capabilities::named; forge-app copy for catalogues",
  "same owner as active items",
  ["crates/forge-capabilities/src/gates.rs:71 named", "crates/forge-app/src/capability.rs:54 named_text (catalogue lookup)", "crates/forge-capabilities/src/session.rs:174 loads (uses named)"],
  ["agree per kind; see above for cross-kind collision"],
  "One lookup over both kinds.",
  "drift")

m("whether the capability selector is asked on this machine",
  "forge-capabilities SelectorStore::state; three callers compose load+state",
  "forge-capabilities (fn selector_here(home, http) -> Result<SelectorHere, ConfigError|StoreError>)",
  ["crates/forge-capabilities/src/store.rs:86 SelectorStore::state", "crates/forge-app/src/hook/runtime/mod.rs:140 capabilities_at (config error and store error -> NoConsent silently)", "crates/forge-app/src/report/sources/machine.rs:59 capabilities (shows the error text)", "crates/forge-app/src/apply/ask.rs:80 selector_consent (error -> AppError)"],
  ["selector.yaml with `timeout_ms: 0`: hook treats the selector as never consented, no note; status prints the config error", "unreadable key file: hook NoConsent, status the read error"],
  "One composed fn; the typed error becomes a note through ConfigError::note (now dead).",
  "defect")

m("whether a trigger reads a hook call",
  "forge-capabilities Trigger::listens_to (private)",
  "forge-capabilities Triggers::any_listens(call) pub",
  ["crates/forge-capabilities/src/triggers.rs:221 listens_to", "crates/forge-app/src/hook/runtime/mod.rs:413 trigger (closure copy)"],
  ["identical today"],
  "Expose Triggers::listens(call); delete the closure.",
  "drift")

m("capability loads of a command line",
  "forge-capabilities session::loads",
  "same",
  ["crates/forge-capabilities/src/session.rs:174 loads", "crates/forge-app/src/hook/runtime/mod.rs:438 Live::loads (pre-check is_forge scan)"],
  ["same answer; double scan"],
  "Drop the pre-check; build Capabilities lazily inside loads.",
  "smell")

m("context text of a delivery (on-demand section)",
  "forge-capabilities deliver::render",
  "forge-capabilities deliver (fn on_demand_section(lines))",
  ["crates/forge-capabilities/src/deliver.rs:131 render", "crates/forge-app/src/hook/decide/pre.rs:99 command_line (re-renders heading + offered)", "crates/forge-capabilities/src/deliver.rs:144,148,152 section_len/body_len/total_len (mirror render by hand; bytes for BLANK_LINE)"],
  ["agree today (ASCII separator)"],
  "One section fn; lengths computed from the rendered string.",
  "drift")

m("parts joined by a blank line",
  "none (four in forge-capabilities, one in forge-app)",
  "forge-core text (or one const in forge-capabilities)",
  ["crates/forge-capabilities/src/triggers.rs:19,273 PART_SEPARATOR/join", "crates/forge-capabilities/src/deliver.rs:19 BLANK_LINE", "crates/forge-capabilities/src/session.rs:54,127 \"\\n\\n\"", "crates/forge-app/src/hook/decide/events.rs:32 join (drops blank parts), :231 join_lines"],
  ["events::join drops whitespace-only parts, join_lines keeps them"],
  "One joiner.",
  "smell")

m("refusal text of use for an unavailable name",
  "forge-capabilities NotAvailable (typed) and forge-app copy",
  "forge-capabilities NotAvailable rendered at the edge",
  ["crates/forge-capabilities/src/use_cmd.rs:9 NotAvailable", "crates/forge-app/src/capability.rs:39 use_named (own format!)"],
  ["identical text; typed error discarded (DR7)"],
  "use_named returns the typed error; the edge renders it.",
  "drift")

m("moments that call the selector (disclosure vs triggers)",
  "triggers.yaml decides; disclosure restates",
  "forge-capabilities triggers (disclosure built from the trigger table)",
  ["crates/forge-capabilities/src/config.rs:105 disclosure", "crates/forge-capabilities/data/triggers.yaml"],
  ["a trigger added in triggers.yaml: disclosure and consent hash unchanged, consent not asked again (05.38)"],
  "disclosure() lists the triggers' described moments.",
  "drift")

m("numbers of the capability path (digest limits vs session budgets)",
  "two policy holders",
  "forge-app hook Budgets (DR13) passed into forge-capabilities",
  ["crates/forge-capabilities/src/digest.rs:27 DigestLimits::STANDARD", "crates/forge-app/src/hook/budgets.rs:106 capability_chars, :108 prompt_chars", "crates/forge-capabilities/src/digest.rs:161 subcommand 32"],
  ["agree today"],
  "Budgets holds DigestLimits.",
  "drift", code="LIT")

m("capability log line format",
  "forge-capabilities log (writer LogEntry::line, reader counts)",
  "forge-capabilities log",
  ["crates/forge-capabilities/src/log.rs:44 line", "crates/forge-capabilities/src/log.rs:97 counts", "crates/forge-tests/src/selector.rs:242 decisions (second reader)"],
  ["agree today"],
  "Tests read through the binary (forge status) or a serde type.",
  "drift", code="DR9")

m("selector configuration shape",
  "forge-capabilities SelectorConfig::parse",
  "same",
  ["crates/forge-capabilities/src/config.rs:78 parse", "crates/forge-tests/src/selector.rs:34 shipped (line match)"],
  ["`model: some-model  # pinned`: harness reads `some-model  # pinned`"],
  "Harness asks the binary.",
  "drift", code="DR9")

m("optional user configuration file (absent means default)",
  "per crate",
  "forge-core (fn read_optional_config)",
  ["crates/forge-capabilities/src/config.rs:67 SelectorConfig::load", "crates/forge-core/src/world/http.rs:154 mirror config", "crates/forge-capabilities/src/triggers.rs:170 embedded parse", "crates/forge-capabilities/src/store.rs:128 read_optional (IsADirectory -> error; forge-apply's -> None)"],
  ["a directory at the file path: store errors, forge-apply reads none"],
  "forge-core fs::read_optional.",
  "drift")

m("catalogue reading place (Here assembly)",
  "three hand assemblies",
  "forge-app catalogue (fn Here::of(plan, catalogue, root))",
  ["crates/forge-app/src/capability.rs:61", "crates/forge-app/src/report/sources/machine.rs:27", "crates/forge-app/src/hook/runtime/catalogues.rs:25"],
  ["same; read closure ignores errors in all"],
  "Constructor on Here.",
  "smell")

m("display form of a path for the selector",
  "forge-capabilities Places::show; forge-core relpath",
  "forge-core relpath::shown",
  ["crates/forge-capabilities/src/digest.rs:89 show", "crates/forge-core/src/relpath.rs:7 relative_to", "crates/forge-apply/src/desired/mod.rs:244 (~/ form)"],
  ["Read of `/repo/a/../../etc/hosts` shows `a/../../etc/hosts` instead of `/etc/hosts`"],
  "relpath::shown(root, home, path) with normalisation.",
  "defect")
