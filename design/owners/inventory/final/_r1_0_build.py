import json
G="user-visible-outcomes"
F=[]
def f(code,family,concept,at,others,what,evidence,severity,inp=""):
    d={"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"verdict":"confirmed","gap":G}
    if inp: d["input"]=inp
    F.append(d)

f("DRIFT","report-status","note recorded by a hook, as read back","crates/forge-app/src/hook/notes.rs:69",
  ["crates/forge-app/src/hook/statusline.rs:36","crates/forge-app/src/report/mod.rs:405","crates/forge-core/src/output.rs:277"],
  "NoteStore::read folds the stored `about` into the text and returns notes with subject None. Every reader of hook notes then sees a note about no item: `forge status --json` writes about:null (spec 11 Formats <note>: about is the id), the statusline cannot count items (see next finding), explain's subject filter can never match them.",
  "notes.rs:69 `Some(about) => Note::new(kind, format!(\"{about}: {}\", s.text)),` (no .about(...))","defect",
  "a PostToolUse run records the missing-tool note about rule python/ruff/lint; `forge status --json` prints {\"kind\":\"missing-tool\",\"about\":null,\"text\":\"python/ruff/lint: skipped: …\"} while the same note made by the status command itself prints about:\"python/ruff/lint\".")
f("DRIFT","report-status","items not checked here (status line count)","crates/forge-app/src/hook/statusline.rs:33",
  ["crates/forge-app/src/hook/notes.rs:69"],
  "11.43 counts distinct items of waiting missing-tool/not-enforced notes; the code keys by `n.subject` else the full text, and NoteStore::read always gives subject None, so it counts distinct texts.",
  "statusline.rs:36 `.map(|n| n.subject.as_ref().map_or_else(|| n.text.clone(), ToString::to_string))`","defect",
  "two waiting notes about rule R: `R: skipped: ruff is not installed (looked in …)` and later `R: not enforced: no Forge tool file covers ruff 0.1.0` -> `forge ◐ 2 not checked here` instead of 1.")
f("DRIFT","state-cache","the user level's state directory","crates/forge-app/src/project.rs:136",
  ["crates/forge-app/src/project.rs:71","crates/forge-app/src/status.rs:46","crates/forge-app/src/apply/mod.rs:234","crates/forge-app/src/report/sources/machine.rs:74","crates/forge-app/src/hook/scope.rs:130","crates/forge-app/src/hook/runtime/effects.rs:53","crates/forge-core/src/world/home.rs:240"],
  "At user level Loaded.repo is RepoId::of_physical_path(claude dir), so `forge status --user` / `forge apply --user` read and clear <state>/<hash>/notes/hooks.json and the capability log at <state>/<hash>/; hooks outside any project write <state>/user/notes/hooks.json (spec 09 Notes file) and write no user-level capability log. The user level's notes are never shown or cleared, its capability counts are always 0.",
  "project.rs:136 `repo: RepoId::of_physical_path(&claude),`; status.rs:46 `NoteStore::of(&a.ctx.world.home, Some(&a.loaded.repo))`; home.rs:240 `repo.map_or_else(|| self.user_state_dir(), …)`","defect",
  "a user-level hook outside any repository records a forge-failure note; `forge status --user` shows `Notes: none` and the note stays forever.")
f("DRIFT","report-status","the launcher's note in a report command","crates/forge-app/src/status.rs:144",
  ["crates/forge-app/src/report/mod.rs:405","crates/forge-cli/src/main.rs:141","crates/forge-app/src/status.rs:45"],
  "11.8: a report command shows the launcher's note in its report, so main does not print it for check/status/explain. explain builds the report then keeps only notes whose subject is the item: the launcher note (subject None) is dropped, and printed nowhere.",
  "report/mod.rs:405 `Section::Notes(v) => Section::Notes(keep(v, |n| n.subject.as_ref().is_some_and(|s| is(s.as_str()))))`; main.rs:142 `&& !reports`","defect",
  "forge.lock pins a version not in the cache; `forge explain python/ruff` runs the installed version and says nothing of it (status and check print the note).")
f("DRIFT","cli-composition","commands the version launcher runs for","crates/forge-launcher/src/command.rs:41",
  ["spec/11-outputs-and-cli.md:Formats 11.35"],
  "Spec 11.35: every command runs the launcher, `serve` included, except exec, internal and types. classify() makes `serve` (and `self`) Exempt, so `forge serve …` always runs the installed binary, never the pinned one, with no note.",
  "command.rs:41 `Some(\"exec\" | \"internal\" | \"serve\" | \"types\" | \"self\") => Command::Exempt,`","defect",
  "lock pins 0.9.0 cached; `forge serve types` runs the installed 1.0.0 type service silently.")
f("DUP","cli-composition","refusal of apply --upgrade with a newer pin","crates/forge-app/src/apply/ask.rs:60",
  ["crates/forge-launcher/src/lib.rs:175","crates/forge-launcher/src/lib.rs:138","crates/forge-cli/src/main.rs:135"],
  "The same refusal is decided twice with the same text: the launcher (lock found from cwd, nearest forge.lock up to the git root) and apply's upgrade_refusal (lock read at the repository root only). They disagree when the nearest lock is not the root's; the launcher's is printed via main::say, the app's via Out::tell.",
  "ask.rs:65 `(read_lock_state(&root), …)`, ask.rs:72 `\"this project pins Forge {pinned}, newer than the installed {FORGE_VERSION}; update Forge first (forge self update)\"`; lib.rs Refusal #[error(\"this project pins Forge {pinned}, newer than the installed {installed}; update Forge first (forge self update)\")]","drift",
  "cwd in pkg/ holding forge.lock pinning an older version, root forge.lock pinning a newer one: the launcher runs here (RunHere), then apply refuses with exit 1 citing the root pin.")
f("DUP","notes-text-output","a note with its next step, as text","crates/forge-app/src/check.rs:291",
  ["crates/forge-app/src/check.rs:397","crates/forge-app/src/report/text.rs:224","crates/forge-app/src/hook/decide/events.rs:99","crates/forge-app/src/port.rs:26"],
  "Five renderers of 'note, then its next step under it' (11.40): check's with_step, full_report's inline copy, the status Notes section, the session line, Out::note. Indents differ (report `  note\\n    next:`, session line `Forge: note\\n  next:`, stderr `forge: note: …\\nforge:   next: …`); nothing ties them to 11.40's `  next: …`.",
  "check.rs:293 `format!(\"{n}\\n    {step}\")`; text.rs:225 `format!(\"{n}\\n{step}\")` (indent by heading_list); events.rs:100 `lines.push(format!(\"  {step}\"))`; port.rs:29 `self.tell(&format!(\"  {step}\"))`","drift")
f("DUP","notes-text-output","a note as JSON","crates/forge-app/src/check.rs:444",
  ["crates/forge-core/src/output.rs:272"],
  "Two JSON shapes for one Note: derived Serialize (kind, about, text, next) used by the status report, and check's hand-built object (kind, rule, text, next). Spec documents both, but two owners; `rule` also holds tool ids (a type service start note, about Tool).",
  "check.rs:444 `json!({\"kind\": n.kind, \"rule\": n.subject.as_ref().map(|s| s.as_str()), \"text\": n.text})`","smell")
f("DUP","report-status","forge check's exit code and status word","crates/forge-app/src/check.rs:118",
  ["crates/forge-check/src/policy.rs:175","crates/forge-app/src/check.rs:433","crates/forge-app/src/check.rs:458"],
  "The exit of `forge check` is mapped from RunStatus twice: check() returns Exit by its own match, the JSON `exit` field uses RunStatus::exit_code; the status word is a third match (RunStatus also derives a kebab Serialize giving `advice-only`).",
  "check.rs:119 `RunStatus::Pass | RunStatus::AdviceOnly => Exit::Done,`; policy.rs:177 `RunStatus::Pass | RunStatus::AdviceOnly => 0,`","drift")
f("ERR","tool-run","a rule job that panics","crates/forge-check/src/run/steps.rs:133",
  ["crates/forge-check/src/run/steps.rs:125","crates/forge-check/src/exec/action/code.rs:61","crates/forge-app/src/hook/mod.rs:100"],
  "Three outcomes for one panic: an extension panic is caught as a failure (code.rs); a concurrent job's panic becomes Ran::Clean (counted as checked and passed) with a note whose text repeats the rule id already in `about` (`R: R: the check broke`); a job run alone (fixes, rewriting actions) is not caught, so `forge check` aborts (exit 101, outside 11.31) while a hook turns it into `The <event> hook failed inside Forge.`.",
  "steps.rs:134 `let mut d = Done::of(RuleRun::Ran(Ran::Clean));` steps.rs:136 `Note::new(NoteKind::ForgeFailure, format!(\"{}: the check broke\", job.rule.id)).about(NoteSubject::Rule(job.rule.id.clone()))`; steps.rs:126 `planned[i].done = Some(exec::run(exec, &planned[i].job));` (no catch)","defect",
  "an engine panic in a concurrent rule run: `forge check --all` prints `Ran: …, passed: R` and under Not covered `R: R: the check broke`.")
f("DRIFT","report-status","kind of the 'ok: only warnings' note","crates/forge-check/src/exec/action/check.rs:144",
  ["crates/forge-app/src/check.rs:391","crates/forge-app/src/hook/statusline.rs:35","spec/08-runs.md:175"],
  "A rule whose tool printed only warnings passes but leaves a not-enforced note (08 says so). Consumers keyed on the kind then misreport it: `forge check --all` lists it under `Not covered (install what is missing, then run it again)`, the statusline counts it as `not checked here`, and the session line shows it. Spec 08's kind contradicts 11.6/11.28/11.43.",
  "check.rs:144 `let note = Note::new(NoteKind::NotEnforced, \"ok: only warnings\");`","smell",
  "ruff exits 0 with warnings only: full report shows the rule both in `Ran … passed: R` and in `Not covered: R: ok: only warnings`.")
f("DRIFT","hooks-session","kind of the stop-let-through notes","crates/forge-app/src/hook/turn.rs:385",
  ["crates/forge-app/src/hook/turn.rs:341","crates/forge-app/src/hook/statusline.rs:42"],
  "The 09.72/09.73 notes (findings left after being shown once; stop blocks budget) are recorded as not-enforced, a kind meaning 'cannot be enforced here'. After a later clear stop the statusline reads them as unchecked items.",
  "turn.rs:385 `notes.extend(note.map(|n| Note::new(NoteKind::NotEnforced, n)));`","defect",
  "turn 1 stop let through per 09.72; turn 2 stop passes: statusline prints `forge ◐ 1 not checked here` though every rule ran.")
f("DRIFT","hooks-session","note for a refused forge.yaml in a hook","crates/forge-app/src/hook/runtime/planning.rs:49",
  ["crates/forge-app/src/hook/runtime/planning.rs:93","crates/forge-app/src/hook/decide/events.rs:131","crates/forge-app/src/hook/decide/pre.rs:223","crates/forge-app/src/hook/decide/mod.rs:465"],
  "09.22: a refused forge.yaml or personal file records the `config` note of 07.3. kept() caches every planning failure as a String and returns HookError::Plan, and failed() always makes a forge-failure note, so the typed HookError::Config never reaches a note of kind config.",
  "planning.rs:50 `cell.get_or_init(|| make().map_err(|e| e.to_string())).as_ref().map_err(|e| HookError::Plan(e.clone()))`; mod.rs:466 `Note::new(forge_core::output::NoteKind::ForgeFailure, format!(\"{what}: {e}\"))`","defect",
  "forge.yaml with a refused key: the PreToolUse hook records forge-failure `The policies could not be judged: forge.yaml: …`; statusline shows `forge ⚠ failed (forge status)`.")
f("DUP","capabilities","is the capability selector on here","crates/forge-app/src/hook/runtime/mod.rs:149",
  ["crates/forge-app/src/report/sources/machine.rs:62","crates/forge-capabilities/src/error.rs:60","crates/forge-app/src/hook/runtime/mod.rs:113","crates/forge-app/src/pipeline.rs:61"],
  "Decided twice: the report shows a configuration or store error as the selector state; the hook maps both to Off(NoConsent) silently. ConfigError::note (the config note for exactly this) has no caller. Likewise Triggers::embedded's error is dropped silently in hooks but is an error in pipeline.rs.",
  "runtime/mod.rs:149 `SelectorConfig::load(…).ok()`; mod.rs:158 `_ => SelectorHere::Off(OffReason::NoConsent),`; machine.rs:66 `Err(e) => e.to_string(),`","defect",
  "invalid YAML in the selector configuration: `forge status` says `Capabilities (<path>: …)`, hooks select nothing and record no note.")
f("DUP","tool-resolution-provision","a provisioning failure's note","crates/forge-app/src/apply/mod.rs:228",
  ["crates/forge-tools/src/provision.rs:262","crates/forge-tools/src/provision.rs:244"],
  "apply rebuilds each failure's note by hand as machine with the tool in the text, instead of ProvisionError::note (kind by 06.93: checksum/extract are config, cache is forge-failure; about the tool). Text agrees today; kind and subject do not.",
  "apply/mod.rs:228 `ctx.out.note(&Note::new(NoteKind::Machine, format!(\"{tool}: {e}\")));`","drift",
  "a checksum mismatch during `forge apply`: a machine note with no about, where every other path gives a config note about the tool.")
f("DUP","notes-text-output","what the person is told when downloads are off","crates/forge-app/src/apply/mod.rs:206",
  ["crates/forge-app/src/self_update.rs:70","crates/forge-tools/src/provision.rs:128","crates/forge-launcher/src/note.rs:59"],
  "FORGE_NO_DOWNLOAD is said four ways: `Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)`, `The download did not happen: downloads are turned off.` (a hand copy of the launcher's composed sentence), `… is not installed and downloads are off here`, `downloads are turned off`.",
  "self_update.rs:70 `ctx.out.tell(\"The download did not happen: downloads are turned off.\")`","smell")
f("DR7","notes-text-output","a note printed by forge remove","crates/forge-app/src/remove.rs:91",
  ["crates/forge-app/src/port.rs:26"],
  "remove writes a note as a told line starting with `note: ` instead of a Note with a kind through Out::note; it has no kind and cannot be recorded or rendered like other notes.",
  "remove.rs:91 `ctx.out.tell(&format!(\"note: this machine has no record of what forge added here; …\"))`","smell")
f("DUP","capabilities","the 'no capability named' refusal","crates/forge-app/src/capability.rs:39",
  ["crates/forge-capabilities/src/use_cmd.rs:8","crates/forge-app/src/capability.rs:50"],
  "use_capability returns the typed NotAvailable with this exact text; forge use discards it (`if let Ok`) and tells a hand-written copy.",
  "capability.rs:39 `ctx.out.tell(&format!(\"No capability named \\\"{name}\\\" is available here.\"));`; use_cmd.rs:8 `#[error(\"No capability named \\\"{name}\\\" is available here.\")]`","drift")
f("DUP","capabilities","the name the agent uses for a capability","crates/forge-app/src/report/text.rs:176",
  ["crates/forge-capabilities/src/gates.rs:51","crates/forge-capabilities/src/capability.rs:0".replace(":0",""),"crates/forge-app/src/catalogue.rs:26"][0:1]+["crates/forge-app/src/catalogue.rs:26"],
  "The Moves line prints `claude-forge use <last id segment>`; the name `forge use` accepts is the last segment only when unique among active capabilities, else the full id (gates.rs).",
  "text.rs:176 `let name = m.id.rsplit('/').next().unwrap_or(&m.id);`; gates.rs:52 `let name = if unique { c.id.last().to_owned() } else { c.id.as_str().to_owned() };`","defect",
  "active capabilities a/move-x (a move) and b/move-x: status says `claude-forge use move-x`; `forge use move-x` prints `No capability named \"move-x\" is available here.`, exit 1.")
f("DUP","capabilities","short names of capabilities and catalogues","crates/forge-app/src/catalogue.rs:26",
  ["crates/forge-capabilities/src/gates.rs:51","crates/forge-app/src/capability.rs:50","crates/forge-app/src/catalogue.rs:158","crates/forge-capabilities/src/deliver.rs:31"],
  "Uniqueness of a short name is computed per kind; `forge use <name>` tries capabilities first. A capability and a catalogue sharing a last segment are both advertised as that name and the catalogue's is unreachable.",
  "catalogue.rs:26 `let unique = cats.iter().filter(|o| o.id.last() == c.id.last()).count() == 1;`; capability.rs:50 `if let Ok(text) = use_capability(…) { return Ok(Some(text)); }`","defect",
  "active capability p/models and active catalogue q/models: the catalogue's line `(3 more: claude-forge use models src)` prints the capability's text.")
f("DUP","documents-config","line of an id forge.yaml names that names nothing","crates/forge-app/src/project.rs:186",
  ["crates/forge-app/src/hook/runtime/planning.rs:201"],
  "The `<file>: <pointer>: <message>` lines of 07.13 are formatted twice, for commands and for the session plan's config notes.",
  "project.rs:187 `format!(\"{PROJECT_FILE}: {}: {}\", n.pointer, n.message)`; planning.rs:202 `format!(\"{file}: {}: {}\", n.pointer, n.message)`","drift")
f("DUP","report-status","notes a command shows besides its run's","crates/forge-app/src/status.rs:44",
  ["crates/forge-app/src/report/sources/mod.rs:217","crates/forge-app/src/apply/mod.rs:233"],
  "Assembled three times: status's extra_notes (launcher, hook notes, unknown ids, setup notes, OS notes), the report build (adds desired warnings and declined-include notes, dedups per 11.10), apply's print_notes (hook notes, desired warnings, setup notes, OS notes, no dedup).",
  "apply/mod.rs:237 `for w in a.prepared.built.warnings.iter().chain(&a.setup_notes) { ctx.out.note(…) }`; sources/mod.rs:223 `let mut said = forge_core::output::Output::default();`","drift")
f("DUP","apply-writing","a hook-manager block whose markers are gone","crates/forge-apply/src/diff/blocks.rs:83",
  ["crates/forge-apply/src/change.rs:229","crates/forge-app/src/writing.rs:68","crates/forge-app/src/apply/round.rs:301"],
  "stale_block pushes both a drift and a notice for the same file; apply's write round says the drift then the notice, so the person reads two differently worded lines for one fact.",
  "blocks.rs:83 `self.drift.push(Drift::BlockModified { file: file.clone(), state: BlockState::MarkersGone }); self.notices.push(Notice::BlockLeft(file.clone()));`","defect",
  "the record holds a block no longer wanted whose markers were deleted; `forge apply` prints `F: forge's block markers are gone; remove its lines by hand` and `F: forge's block markers are gone; the block is left in place, remove it by hand`.")
f("DUP","apply-writing","the stopped-write message","crates/forge-apply/src/write.rs:36",
  ["crates/forge-app/src/writing.rs:94"],
  "WriteError::Stopped's Display carries its own `forge: ` prefix and is never shown; writing.rs tells a copy without it. Shown through tell it would read `forge: forge: stopped…`.",
  "write.rs:36 `#[error(\"forge: stopped. Re-run with --force to overwrite, or move the files away.\")]`","smell")
f("DRIFT","cli-composition","help printed for a missing subcommand","crates/forge-cli/src/main.rs:161",
  [],
  "DisplayHelpOnMissingArgumentOrSubcommand goes to stderr in clap 4.6 (stream() is Stderr for every kind but DisplayHelp/DisplayVersion); e.print() writes the help there without `forge: ` (11.13).",
  "main.rs:162 `let _ = e.print();` then `if e.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand { 2 } else { 0 }`","defect",
  "`forge pack` (or bare `forge`): the full help on stderr, no line prefixed `forge: `, exit 2.")
f("DUP","guard-commands","which forge command an argv names","crates/forge-app/src/check.rs:56",
  ["crates/forge-cli/src/main.rs:48","crates/forge-cli/src/main.rs:122","crates/forge-launcher/src/command.rs:38","crates/forge-app/src/hook/decide/pre.rs:99"],
  "Four classifiers: clap, main::is_hook (first non-flag word), the launcher's classify (skips flags), agent_may_run (first word, flags not skipped). The agent refusal differs by entry point: the CLI refuses only parsed commands and lets statusline through; the hook refuses by first word.",
  "main.rs:122 `if parsed.is_ok() && let Err(e) = forge_app::check::refuse_agent(&ctx, &words)`; check.rs:57 `words.first().is_some_and(|w| AGENT_COMMANDS.contains(&w.as_ref()))`","smell",
  "`forge --version` from the agent: the hook denies it with the 11.30 text; run with CLAUDECODE set outside the hook it prints the version, exit 0. `forge chek`: hook refusal vs usage error.")
f("DOC","servers","forge serve's arguments","crates/forge-services/src/serve.rs:42",
  ["crates/forge-cli/src/cli.rs:56","crates/forge-cli/src/cli.rs:254"],
  "The help says `types [<unit>]`, `lsp <language> [--hub]`; the hand parser accepts exactly `types`, `lsp <language>`, `mcp <server>` and answers anything else with its own usage line (not clap's, not named as invoked, 11.15).",
  "cli.rs:254 `/// `types [<unit>]`, `lsp <language> [--hub]` or `mcp <server>`.`; serve.rs:48 `_ => Err(ServiceError::Name(\"usage: forge serve types | lsp <language> | mcp <server>\".to_owned())),`","defect",
  "`forge serve types pkg` -> `forge: usage: forge serve types | lsp <language> | mcp <server>`, exit 2, though its help lists it.")
f("ERR","cli-composition","forge internal's exit code","crates/forge-cli/src/internal.rs:22",
  ["crates/forge-cli/src/internal.rs:26"],
  "Documented `exit 0 with its answer, 2 when it could not answer`; download-forge's failure exits 1; an empty function name exits 2 with no line, and clap's external_subcommand always gives a word, so that arm is dead.",
  "internal.rs:22 `return u8::from(forge_launcher::background_download(ctx.world, version).is_err());`; internal.rs:26 `None => return 2,`","smell")
f("DUP","cli-composition","git not installed","crates/forge-app/src/pack/mod.rs:36",
  ["crates/forge-app/src/status.rs:132","crates/forge-app/src/capability.rs:30"],
  "pack commands treat NoGit like outside a repository (bundled packs); explain and use treat only NotInRepository so, and stop with `git is not installed`, exit 2.",
  "pack/mod.rs:36 `Err(AppError::NotInRepository | AppError::NoGit) => Ok((Inputs::bundled_only(), None)),`; status.rs:132 `Err(AppError::NotInRepository) => {`","smell",
  "no git on PATH: `forge pack test python/ruff` runs; `forge explain python/ruff` exits 2.")
f("GAP","apply-writing","Claude Code missing for forge apply","crates/forge-app/src/apply/ask.rs:40",
  ["crates/forge-app/src/apply/ask.rs:55","spec/11-outputs-and-cli.md:11.31"],
  "12.6/11.31: Claude Code missing refuses apply with exit 2. With no `claude` on PATH the check returns Ok and apply proceeds; only a `claude` whose --version is unreadable gets `Claude Code not found`.",
  "ask.rs:40 `let Some(claude) = … .find(|p| p.is_file()) else { // No `claude` on the search path: 12.6 refuses it, but nothing to compare here yet; see the crate README. return Ok(()); };`","defect",
  "PATH without claude: `forge apply` writes everything and exits 0.")
f("DR7","report-status","the setup-progress counts","crates/forge-app/src/report/sources/mod.rs:274",
  ["crates/forge-app/src/report/sources/mod.rs:275"],
  "The named states count open moves and unsatisfied audits by comparing the rendered strings of other sections.",
  "sources/mod.rs:274 `moves.iter().filter(|m| m.state == \"open\")`; :275 `audits.iter().filter(|a| a.status == \"unsatisfied\")`","smell")
f("DUP","notes-text-output","stdout of a use case","crates/forge-app/src/activate.rs:124",
  ["crates/forge-app/src/port.rs:1"],
  "forge-app's port doc says a use case never prints any other way than Out; activate writes stdout directly.",
  "activate.rs:124 `let _ = writeln!(std::io::stdout().lock(), \"{}\", lines.join(\"\\n\"));`","smell")
f("DUP","servers","servers switched off","crates/forge-services/src/serve.rs:90",
  ["crates/forge-services/src/start.rs:30","crates/forge-services/src/types/service/mod.rs:235","crates/forge-services/src/error.rs:13"],
  "FORGE_SERVERS=off is checked by serve() and by the starter's lifecycle refusal, said two ways (`servers are switched off` / `… (FORGE_SERVERS=off)`).",
  "types/service/mod.rs:235 `Refusal::Disabled => \"servers are switched off\".to_owned(),`","smell")
f("DUP","apply-writing","default reason of an off decision at apply","crates/forge-cli/src/tour.rs:30",
  ["crates/forge-app/src/forge_yaml.rs:13"],
  "The default off reason for rules and packs is a literal in the composition root (tour), the setup one in forge-app; forge-cli is meant to hold no logic.",
  "tour.rs:30 `const OFF: &str = \"off at forge apply\";`; forge_yaml.rs:13 `pub(crate) const DECLINED: &str = \"declined at forge apply\";`","smell")
f("LIT","other","Forge's repository URL","crates/forge-app/src/host/hooks.rs:119",
  ["crates/forge-core/src/world/env.rs:15","crates/forge-app/src/self_update.rs:14"],
  "Three literals of the repository URL; the not-installed install line ignores FORGE_DOWNLOAD_URL.",
  "hooks.rs:119 `const INSTALL: &str = \"curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh\";`","smell")
f("DR7","report-status","config note of a declined include setup","crates/forge-app/src/report/sources/machine.rs:131",
  ["crates/forge-app/src/report/mod.rs:401"],
  "The note names its setup and its kind in the text (`<setup>: declined, … (config)`) with no subject; explain finds it by text prefix.",
  "machine.rs:132 `\"{}: declined, so {}'s audit is unsatisfied for the rules that need {}'s include (config)\"`; report/mod.rs:401 `notes: keep(&s.notes, |x| x.starts_with(item)),`","smell")
f("DUP","tool-run","which item a rule run's note is about","crates/forge-check/src/run/finish.rs:46",
  ["crates/forge-check/src/exec/action.rs:174","crates/forge-check/src/exec/astgrep.rs:191","crates/forge-check/src/exec/shell.rs:100","crates/forge-check/src/exec/action/tool.rs:58","crates/forge-check/src/exec/keys.rs:103","crates/forge-check/src/exec/action/check.rs:145","crates/forge-check/src/exec/action/code.rs:190"],
  "finish overwrites every rule-run note's subject with its rule; each executor also sets it.",
  "finish.rs:46 `n.subject = Some(NoteSubject::Rule(job.rule.id.clone()));`","smell")
f("DUP","packs-loading-model","the packs did not load, as said","crates/forge-app/src/hook/runtime/planning.rs:79",
  ["crates/forge-app/src/exit.rs:57","crates/forge-cli/src/internal.rs:52"],
  "Three renderings: commands every issue a line, hooks the first three joined by `; ` under `the packs do not load:`, internal every issue joined by newlines.",
  "planning.rs:79 `HookError::Packs(issues.errors().take(3).map(ToString::to_string).collect::<Vec<_>>().join(\"; \"))`","smell")

items=[
 {"item":"Exit enum / AppError::exit","verdict":"fine","why":"one owner of 0/1/2/141; render() maps errors once"},
 {"item":"AppError::RunByAgent text","verdict":"fine","why":"the hook's command-line deny reuses AppError::RunByAgent.to_string()"},
 {"item":"hook response rendering (host/wire.rs render)","verdict":"fine","why":"matches spec 09 Formats Responses table row for row"},
 {"item":"Unavailable::note / next steps","verdict":"fine","why":"one owner of missing-tool notes and their next steps (11.40)"},
 {"item":"SelectorError::note, TypesError::note, ProvisionError::note","verdict":"fine","why":"typed failures to notes with kinds per spec (except apply's bypass, reported)"},
 {"item":"LauncherNote Display","verdict":"fine","why":"one text per 12.26-12.29; SessionStart passes it verbatim (09.30)"},
 {"item":"session_line","verdict":"fine","why":"11.42 form, not-applicable left out"},
 {"item":"git hook vs manager block when Forge is missing","verdict":"fine","why":"10.44 says only the git hook says it"},
 {"item":"forge status exit 0 / diff exit 1 on change or drift","verdict":"fine","why":"11.20, 11.24"},
 {"item":"pack validate exit 1 / pack test, dump load failure exit 2","verdict":"fine","why":"11.31 rows"},
 {"item":"unknown ids: status note vs apply/diff/check exit 2","verdict":"fine","why":"07.13"},
 {"item":"Stop texts 09.72/09.73","verdict":"fine","why":"text matches spec (kind reported separately)"},
 {"item":"forge use outside a project exit 1","verdict":"fine","why":"05.59"},
 {"item":"hook without a home exits 0 silently","verdict":"fine","why":"12.43 (main.rs is_hook)"},
 {"item":"statusline outside an applied project prints nothing","verdict":"fine","why":"11.43"},
 {"item":"forge exec 127 when nothing runs it","verdict":"fine","why":"06.102"},
 {"item":"confirm() without terminal: question + exit 1","verdict":"fine","why":"10.7, 11.31; shared by apply and remove"},
 {"item":"check accept suggestion","verdict":"fine","why":"11.29 forms"},
 {"item":"default off/declined reasons","verdict":"fine-by-spec","why":"10 and 05.77 name both texts; placement reported as smell"},
 {"item":"apply/remove dry-run output","verdict":"noted","why":"apply prints diffs+Drift, remove prints diffs only; remove has no drift to say beyond its notices"},
]
out={"modality":"user-visible outcomes: messages, exit codes, note kinds, status line, hook output; same outcome via different code, or different outcome by entry point","findings":F,"items":items}
json.dump(out,open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r1-0.json","w"),indent=1)
print(len(F),len(items))
