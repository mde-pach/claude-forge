import json, shutil
LP = '../ledger.jsonl'
L = [json.loads(l) for l in open(LP)]
idx = {r['concept']: i for i, r in enumerate(L)}
fresh = []
VERD = []

def F(code, family, at, others, what, evidence, severity, inp, gap, src):
    return {"code": code, "family": family, "concept": "", "at": at, "others": others, "what": what, "evidence": evidence,
            "severity": severity, "input": inp, "verdict": "confirmed", "gap": gap, "src": [src]}

def add_to(concept, f, impls=(), diffs=()):
    r = L[idx[concept]]
    have = {i['at'] for i in r['implementations']}
    for im in impls:
        if im['at'] not in have:
            r['implementations'].append(im)
    r['differences'] += list(diffs)
    if len(r['implementations']) > 1 and r['status'] == 'single':
        r['status'] = 'multi-differ' if r['differences'] else 'multi-same'
    if r['differences'] and r['status'] == 'multi-same':
        r['status'] = 'multi-differ'
    f['concept'] = r['concept']
    r['findings'].append(f)
    r.setdefault('sources', []).append(f['src'][0])
    fresh.append(f)

def new(rec, f):
    assert rec['concept'] not in idx, rec['concept']
    rec.setdefault('sources', []).append(f['src'][0])
    rec['findings'] = [f]
    f['concept'] = rec['concept']
    L.append(rec)
    idx[rec['concept']] = len(L) - 1
    fresh.append(f)

G = "user-visible-outcomes"
# a03
new({"concept": "the launcher's note in a report command", "definition": "where the version launcher's note is shown when the command renders a report (11.8)",
     "family": "report-status",
     "implementations": [{"at": "crates/forge-cli/src/main.rs:141", "kind": "owner"}, {"at": "crates/forge-app/src/status.rs:45", "kind": "delegate"},
                         {"at": "crates/forge-app/src/report/mod.rs:405", "kind": "local"}],
     "owner_now": "crates/forge-cli/src/main.rs:141", "owner_should": "forge_app::status (the report carries the launcher note; explain keeps notes about no item)",
     "status": "multi-differ",
     "differences": [{"input": "forge.lock pins a version that is not cached; a report command runs", "answers": [
         "crates/forge-app/src/status.rs:45 (status, check): the note is in the report", "crates/forge-app/src/report/mod.rs:405 (explain): dropped, its subject is None; main.rs does not print it either"]}],
     "enforce": "renders_a_report and the report's note filter decided by one owner; a test of explain with a launcher note"},
    F("DRIFT", "report-status", "crates/forge-app/src/report/mod.rs:405", ["crates/forge-cli/src/main.rs:141", "crates/forge-app/src/status.rs:45", "crates/forge-launcher/src/note.rs:85"],
      "11.8: a report command shows the launcher's note in its report, so main does not print it for check/status/explain. explain filters the report to notes whose subject is the item; the launcher note (LauncherNote::to_note, subject None) is dropped there, so `forge explain` shows it nowhere.",
      "main.rs:141 `let reports = parsed.as_ref().is_ok_and(|c| c.command.renders_a_report());` then `&& !reports`; report/mod.rs:405 `Section::Notes(v) => Section::Notes(keep(v, |n| n.subject.as_ref().is_some_and(|s| is(s.as_str()))))`; note.rs:86 `Note::new(self.kind(), self.to_string())`",
      "defect", "forge.lock pins a release not in the cache: `forge status` and `forge check` show the launcher's note; `forge explain python/ruff` runs the installed version and says nothing of it.", G, "final/sweep-r1-0:F3"))
# a10
add_to("notes meaning a rule is not covered here",
    F("DRIFT", "report-status", "crates/forge-check/src/exec/action/check.rs:144", ["crates/forge-app/src/check.rs:391", "crates/forge-app/src/hook/statusline.rs:35", "spec/08-runs.md:175", "crates/forge-core/src/output.rs:194"],
      "A rule whose reader exited 0 with only warnings passes, with a not-enforced note `ok: only warnings` (spec 08 says so). NoteKind::NotEnforced means 'an active rule cannot be enforced here', so its consumers misreport a passed rule: the full report lists it under `Not covered (install what is missing, then run it again)` while also listing it as passed, and the statusline counts it as not checked.",
      "check.rs:144 `Note::new(NoteKind::NotEnforced, \"ok: only warnings\")` with `RuleRun::Ran(Ran::OnlyWarnings)`; output.rs:194 `/// An active rule cannot be enforced here`; check.rs:391 `let uncovered = [NoteKind::MissingTool, NoteKind::NotEnforced, NoteKind::ForgeFailure];`",
      "smell", "ruff exits 0 printing warnings only: `forge check --all` shows `Ran: … passed: R` and under `Not covered`: `R: ok: only warnings`.", G, "final/sweep-r1-0:F10"),
    impls=[{"at": "crates/forge-check/src/exec/action/check.rs:144", "kind": "local"}])
# a11
new({"concept": "kind of the stop let-through notes", "definition": "the note kind recorded when a Stop is let through with findings left (09.72, 09.73)",
     "family": "hooks-session",
     "implementations": [{"at": "crates/forge-app/src/hook/turn.rs:396", "kind": "owner"}, {"at": "crates/forge-app/src/hook/statusline.rs:33", "kind": "local"}],
     "owner_now": "crates/forge-app/src/hook/turn.rs:396", "owner_should": "forge_app::hook::turn (a kind that means findings left, not 'cannot be enforced')",
     "status": "single", "differences": [],
     "enforce": "the statusline's unchecked count reads only notes about rules that could not run; a test pins a let-through followed by a clear stop"},
    F("DRIFT", "hooks-session", "crates/forge-app/src/hook/turn.rs:396", ["crates/forge-app/src/hook/turn.rs:341", "crates/forge-app/src/hook/statusline.rs:33", "crates/forge-core/src/output.rs:194"],
      "The 09.72/09.73 notes (findings left after being shown once; stop blocks budget spent) are recorded as NotEnforced, the kind meaning 'an active rule cannot be enforced here'. They stay in the notes file, so after a later clear Stop the statusline counts them as unchecked items.",
      "turn.rs:396 `notes.extend(note.map(|n| Note::new(NoteKind::NotEnforced, n)));`; statusline.rs:35 `.filter(|n| matches!(n.kind, NoteKind::MissingTool | NoteKind::NotEnforced))`",
      "defect", "turn 1: the Stop is let through per 09.72; turn 2: the Stop passes. The statusline prints `forge ◐ 1 not checked here` though every rule ran.", G, "final/sweep-r1-0:F11"))
# a12
new({"concept": "note for a refused forge.yaml in a hook", "definition": "the note a hook records when forge.yaml or the personal file is refused (09.22, 07.3)",
     "family": "hooks-session",
     "implementations": [{"at": "crates/forge-app/src/hook/runtime/planning.rs:93", "kind": "local"}, {"at": "crates/forge-app/src/hook/runtime/planning.rs:49", "kind": "local"},
                         {"at": "crates/forge-app/src/hook/decide/mod.rs:465", "kind": "local"}],
     "owner_now": None, "owner_should": "forge_app::hook (HookError::Config becomes the config note of 07.3)", "status": "single", "differences": [],
     "enforce": "kept() keeps the typed HookError; failed() maps Config to NoteKind::Config; a test of a refused forge.yaml in a hook"},
    F("DRIFT", "hooks-session", "crates/forge-app/src/hook/runtime/planning.rs:49", ["crates/forge-app/src/hook/runtime/planning.rs:93", "crates/forge-app/src/hook/decide/mod.rs:465", "crates/forge-app/src/hook/decide/pre.rs:223", "crates/forge-app/src/hook/decide/events.rs:131", "spec/09-session.md:118"],
      "09.22: a refused forge.yaml or personal file records the `config` note of 07.3. The planning builds HookError::Config, but kept() stores every planning failure as a String and returns HookError::Plan, and failed() always makes a forge-failure note; no path turns HookError::Config into a config note.",
      "planning.rs:49 `cell.get_or_init(|| make().map_err(|e| e.to_string())).as_ref().map_err(|e| HookError::Plan(e.clone()))`; decide/mod.rs:466 `Effect::Note(Note::new(NoteKind::ForgeFailure, format!(\"{what}: {e}\")))`",
      "defect", "forge.yaml with an unknown key: PreToolUse records the forge-failure note `The policies could not be judged: forge.yaml: …`; the statusline shows `forge ⚠ failed (forge status)` instead of a config note.", G, "final/sweep-r1-0:F12"))
# a15
add_to("launcher note",
    F("DUP", "tool-resolution-provision", "crates/forge-app/src/apply/mod.rs:206", ["crates/forge-app/src/self_update.rs:70", "crates/forge-tools/src/provision.rs:128", "crates/forge-launcher/src/note.rs:59"],
      "A fourth wording of 'downloads are off': forge apply's provision step says `Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)` as a literal (spec 06 text), beside the launcher's NoDownload, self_update's literal and ProvisionError::Offline.",
      "apply/mod.rs:206 `\"Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)\"`",
      "smell", "", G, "final/sweep-r1-0:F15"),
    impls=[{"at": "crates/forge-app/src/apply/mod.rs:206", "kind": "copy", "same_as": ["crates/forge-launcher/src/note.rs:59"]}])
# a21
add_to("notes of a level shown to the person",
    F("DUP", "report-status", "crates/forge-app/src/apply/mod.rs:233", ["crates/forge-app/src/status.rs:44", "crates/forge-app/src/report/sources/mod.rs:217"],
      "The notes a command shows beside its run's are assembled three times: status's extra_notes (launcher, hook notes, unknown ids, setup notes, OS notes), the report build (adds the desired state's warnings and declined-include notes, then de-duplicates per 11.10), and apply's print_notes (hook notes, desired warnings, setup notes, OS notes, each told at once with no de-duplication). The record had no finding; nothing keeps the three lists together.",
      "apply/mod.rs:237 `for w in a.prepared.built.warnings.iter().chain(&a.setup_notes) { ctx.out.note(&Note::new(NoteKind::Config, w.clone())); }`; sources/mod.rs:223 `let mut said = forge_core::output::Output::default(); notes.into_iter().for_each(|n| said.note(n));`",
      "drift", "", G, "final/sweep-r1-0:F21"),
    impls=[{"at": "crates/forge-app/src/report/sources/mod.rs:217", "kind": "copy", "same_as": ["crates/forge-app/src/status.rs:44"]}])
# a22
add_to("block drift",
    F("DUP", "apply-writing", "crates/forge-apply/src/diff/blocks.rs:83", ["crates/forge-apply/src/diff/blocks.rs:84", "crates/forge-apply/src/change.rs:229", "crates/forge-app/src/writing.rs:68", "crates/forge-app/src/apply/mod.rs:195", "crates/forge-app/src/apply/round.rs:301"],
      "stale_block records one fact twice, a Drift::BlockModified{MarkersGone} and a Notice::BlockLeft for the same file; apply's round tells the drift (say_drift) then the notice (notice_lines), so the person reads two differently worded lines for one block.",
      "blocks.rs:83 `self.drift.push(Drift::BlockModified { file: file.clone(), state: BlockState::MarkersGone }); self.notices.push(Notice::BlockLeft(file.clone()));`; change.rs:230 `\"{file}: forge's block markers are gone; remove its lines by hand\"`; writing.rs:69 `\"{file}: forge's block markers are gone; the block is left in place, remove it by hand\"`",
      "defect", "the record holds a block no longer wanted whose markers were deleted by hand: `forge apply` prints `F: forge's block markers are gone; remove its lines by hand` and then `F: forge's block markers are gone; the block is left in place, remove it by hand`.", G, "final/sweep-r1-0:F22"),
    impls=[{"at": "crates/forge-apply/src/diff/blocks.rs:83", "kind": "local"}, {"at": "crates/forge-app/src/writing.rs:68", "kind": "copy", "same_as": ["crates/forge-apply/src/change.rs:229"]}])
# a24
new({"concept": "help printed for a missing subcommand", "definition": "where and how `forge` without its subcommand prints its help (11.13, 11.14)",
     "family": "cli-composition",
     "implementations": [{"at": "crates/forge-cli/src/main.rs:158", "kind": "owner"}],
     "owner_now": "crates/forge-cli/src/main.rs:158", "owner_should": "forge_cli::main::usage", "status": "single", "differences": [],
     "enforce": "a test runs `forge pack` and checks every stderr line starts `forge: `"},
    F("DRIFT", "cli-composition", "crates/forge-cli/src/main.rs:161", ["crates/forge-cli/src/cli.rs:14", "spec/11-outputs-and-cli.md:82"],
      "usage() prints DisplayHelpOnMissingArgumentOrSubcommand with e.print() like --help, under a doc saying help goes to stdout. clap 4.6.7 sends every kind but DisplayHelp/DisplayVersion to stderr, so the whole help lands on stderr without `forge: ` (11.13), exit 2.",
      "main.rs:161 `ErrorKind::DisplayHelp | ErrorKind::DisplayVersion | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => { let _ = e.print(); … }`; clap_builder 4.6.7 error/mod.rs:224 `ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => Stream::Stdout, _ => Stream::Stderr`",
      "defect", "`forge pack` (or bare `forge`, arg_required_else_help): the full help on stderr, no line prefixed `forge: `, exit 2.", G, "final/sweep-r1-0:F24"))
# a25
add_to("forge commands the agent may run",
    F("DUP", "guard-commands", "crates/forge-cli/src/main.rs:122", ["crates/forge-app/src/check.rs:56", "crates/forge-app/src/hook/decide/pre.rs:99"],
      "The agent refusal differs by entry point: the CLI refuses only when clap parsed the line (`parsed.is_ok() && refuse_agent`), the PreToolUse hook refuses by agent_may_run on the first word after forge. A line clap answers itself (--version, --help, a misspelt command) is refused by the hook but run by the CLI.",
      "main.rs:122 `if parsed.is_ok() && let Err(e) = forge_app::check::refuse_agent(&ctx, &words)`; pre.rs:99 `!crate::check::agent_may_run(&rest)`",
      "smell", "`forge --version` from the agent: the hook denies it with the 11.30 text; run with CLAUDECODE set outside the hook it prints the version, exit 0. `forge chek`: hook refusal vs usage error.", G, "final/sweep-r1-0:F25"),
    diffs=[{"input": "`forge --version` run by the agent", "answers": ["crates/forge-app/src/hook/decide/pre.rs:99 (hook): refused, `--version` is no agent command", "crates/forge-cli/src/main.rs:122 (CLI with CLAUDECODE): not refused, clap prints the version"]}],
    impls=[{"at": "crates/forge-cli/src/main.rs:122", "kind": "delegate"}, {"at": "crates/forge-app/src/hook/decide/pre.rs:99", "kind": "delegate"}])
# a36
new({"concept": "which item a rule run's note is about", "definition": "the subject given to each note a rule run produces (06.30, 08.33)",
     "family": "tool-run",
     "implementations": [{"at": "crates/forge-check/src/run/finish.rs:46", "kind": "owner"}, {"at": "crates/forge-check/src/exec/action.rs:174", "kind": "copy", "same_as": ["crates/forge-check/src/run/finish.rs:46"]},
                         {"at": "crates/forge-check/src/exec/action/check.rs:145", "kind": "copy", "same_as": ["crates/forge-check/src/run/finish.rs:46"]},
                         {"at": "crates/forge-check/src/exec/shell.rs:100", "kind": "copy", "same_as": ["crates/forge-check/src/run/finish.rs:46"]},
                         {"at": "crates/forge-check/src/run/steps.rs:136", "kind": "copy", "same_as": ["crates/forge-check/src/run/finish.rs:46"]}],
     "owner_now": "crates/forge-check/src/run/finish.rs:46", "owner_should": "forge_check::run::finish (executors give subject-less notes)", "status": "multi-same", "differences": [],
     "enforce": "executors return note texts; finish alone sets the subject"},
    F("DUP", "tool-run", "crates/forge-check/src/run/finish.rs:46", ["crates/forge-check/src/exec/action.rs:174", "crates/forge-check/src/exec/astgrep.rs:191", "crates/forge-check/src/exec/shell.rs:100", "crates/forge-check/src/exec/action/tool.rs:58", "crates/forge-check/src/exec/keys.rs:103", "crates/forge-check/src/exec/action/check.rs:145", "crates/forge-check/src/exec/action/code.rs:190", "crates/forge-check/src/run/steps.rs:136"],
      "finish overwrites every rule-run note's subject with its rule ('whatever its action named'); each executor also sets the same subject with .about(NoteSubject::Rule(job.rule.id)), work that finish discards.",
      "finish.rs:46 `n.subject = Some(NoteSubject::Rule(job.rule.id.clone()));`; action.rs:174 `Note::new(NoteKind::ForgeFailure, text).about(NoteSubject::Rule(job.rule.id.clone()))`",
      "smell", "", G, "final/sweep-r1-0:F36"))
# b24
add_to("with of an extension",
    F("DR1", "packs-loading-model", "crates/forge-packs/src/load/items/rule.rs:23", ["crates/forge-sdk/src/action.rs:410", "crates/forge-check/src/functions/locks.rs:56", "crates/forge-packs/src/model/code.rs:207"],
      "A rule's `with` stays a raw JSON map in the Catalog (Action::Function/Extension { with }) and is deserialised by each engine function or extension at every call; Builtin::Function declares no shape, so nothing checks it at load and a wrong `with` shows only at run as a forge-failure note.",
      "rule.rs:23 `Some(function) => Some(Action::Function { function, with: f.with.clone().unwrap_or_default() })`; locks.rs:56 `let with: SyncWith = match request.with() { Ok(w) => w, Err(e) => return failed(format!(\"{}: lock-sync: {e}\", request.rule.id)) };`",
      "smell", "python/uv/lock-sync written with `with: {tol: uv}`: `forge pack validate` passes; every check run reports a forge-failure `…: lock-sync: missing field tool`.", "G1", "final/sweep-r1-1:C24"),
    impls=[{"at": "crates/forge-packs/src/load/items/rule.rs:23", "kind": "local"}, {"at": "crates/forge-check/src/functions/locks.rs:56", "kind": "local"}])
# b29
add_to("lines of a YAML key's block",
    F("DUP", "documents-config", "crates/forge-tools/src/config/dialect.rs:439", ["crates/forge-services/src/mcp/mod.rs:142", "crates/forge-app/src/forge_yaml.rs:54", "crates/forge-apply/src/edit/block.rs:75", "crates/forge-core/src/yaml.rs:118"],
      "A fourth hand-written YAML text writer: YamlDialect::include appends `key: <json>` to the text after its own block-mapping test (`!text.trim_start().starts_with('{')`), beside block.rs, forge_yaml.rs and mcp/mod.rs; forge-core's yaml module offers reading only, so each writer decides where a top-level key goes.",
      "dialect.rs:452 `let block_root = doc.is_object() && !text.trim_start().starts_with('{');` then `IncludeEdit::Edited(format!(\"{text}{sep}{key}: {}\\n\", json_text(…)))`",
      "smell", "", "G1", "final/sweep-r1-1:C29"),
    impls=[{"at": "crates/forge-tools/src/config/dialect.rs:439", "kind": "copy", "same_as": ["crates/forge-apply/src/edit/block.rs:75"]}])
# b36
new({"concept": "Claude Code systemMessage output", "definition": "the hook output JSON carrying a message shown to the person",
     "family": "hooks-session",
     "implementations": [{"at": "crates/forge-app/src/host/wire.rs:286", "kind": "owner"}, {"at": "crates/forge-app/src/host/hooks.rs:129", "kind": "copy", "same_as": ["crates/forge-app/src/host/wire.rs:286"]}],
     "owner_now": "crates/forge-app/src/host/wire.rs:286", "owner_should": "forge_app::host::wire (render a Response::Start for the wrapper's text too)", "status": "multi-same", "differences": [],
     "enforce": "the wrapper's not-installed JSON is rendered by wire::render"},
    F("DUP", "hooks-session", "crates/forge-app/src/host/hooks.rs:129", ["crates/forge-app/src/host/wire.rs:286"],
      "The SessionStart `systemMessage` output is produced by wire::render (Response::Start) and again inside the hook wrapper's shell text for the not-installed case, each spelling the key.",
      "hooks.rs:129 `let json = json!({ \"systemMessage\": message }).to_string();`; wire.rs:286 `out.insert(\"systemMessage\".into(), Value::String(m.clone()));`",
      "smell", "", "G1", "final/sweep-r1-1:C36"))
# c02
new({"concept": "tools a shell script names by {op:<tool>/<op>}", "definition": "the tool operations a shell action's `{op:<tool>/<op>}` placeholders name",
     "family": "tool-run",
     "implementations": [{"at": "crates/forge-check/src/exec/shell.rs:210", "kind": "local"}, {"at": "crates/forge-packs/src/load/checks.rs:275", "kind": "local"},
                         {"at": "crates/forge-app/src/pack/project.rs:89", "kind": "local"}],
     "owner_now": None, "owner_should": "forge_packs model (Action::Shell holds its parsed OpCalls, checked at load)", "status": "multi-differ",
     "differences": [{"input": "shell `echo '{{op:ruff/check}}'` (a literal kept by forge_core::template)", "answers": ["crates/forge-app/src/pack/project.rs:89 split(\"{op:\"): ruff counted as run by the rule", "crates/forge-packs/src/load/checks.rs:275 and crates/forge-check/src/exec/shell.rs:210 (template placeholders): no op named"]},
                     {"input": "shell `{op:nosuch/check}`", "answers": ["crates/forge-packs/src/load/checks.rs:275: accepted (only served-ness is checked)", "crates/forge-check/src/exec/shell.rs:210: at run, Skip::DoesNotCompile / Unavailable"]}],
     "enforce": "the loader parses `{op:}` once into typed OpCalls (existence checked), and every reader uses them"},
    F("DR1", "tool-run", "crates/forge-check/src/exec/shell.rs:210", ["crates/forge-packs/src/load/checks.rs:275", "crates/forge-app/src/pack/project.rs:89"],
      "The `{op:}` references of a shell action stay unparsed text in the model (Action::Shell{script:String}); three readers parse them: the load check through template::placeholders (served-ness only, not that the tool and operation exist), pack/project.rs by split(\"{op:\"), and shell.rs at run time. A reference to a missing operation passes load and fails each run.",
      "project.rs:89 `script.split(\"{op:\").skip(1).filter_map(|s| s.split_once('/')…)`; checks.rs:275 `for named in placeholders(&sh.shell).into_iter().filter_map(|n| n.strip_prefix(\"op:\"))` (served check only); shell.rs:212 `text.split_once('/').ok_or_else(|| Skip::DoesNotCompile(…))`",
      "defect", "a rule's shell `{op:ruff/chek} .`: `forge pack validate` passes; every run skips the rule with `{op:ruff/chek}` not compiling; and `echo '{{op:ruff/check}}'` makes pack test count ruff as a tool the rule runs.", "G1", "final/sweep-r1-2:F2"))
# c04
add_to("placeholders of a template",
    F("DUP", "documents-config", "crates/forge-services/src/types/config.rs:230", ["crates/forge-tools/src/served.rs:249", "crates/forge-tools/src/ops.rs:320", "crates/forge-tools/src/launch.rs:114", "crates/forge-core/src/template.rs:16"],
      "Four strip_prefix('{')/strip_suffix('}') copies decide that a word is one whole placeholder (lone_placeholder, served filled, ops value_words, launch flagged) outside forge_core::template, whose grammar refuses a name holding whitespace; the copies accept it.",
      "config.rs:231 `s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))`; ops.rs:320 `let inner = word.strip_prefix('{')?.strip_suffix('}')?;`; template.rs:26 `after.find(['}', '{', ' ', '\\n', '\\t'])`",
      "drift", "", "G1", "final/sweep-r1-2:F4"),
    diffs=[{"input": "the word `{a b}`", "answers": ["crates/forge-core/src/template.rs:16 parts: text, no placeholder", "crates/forge-services/src/types/config.rs:230, crates/forge-tools/src/served.rs:249, crates/forge-tools/src/ops.rs:320: a placeholder named `a b`"]}],
    impls=[{"at": "crates/forge-tools/src/ops.rs:320", "kind": "copy", "same_as": ["crates/forge-services/src/types/config.rs:230"]}, {"at": "crates/forge-tools/src/launch.rs:114", "kind": "copy", "same_as": ["crates/forge-tools/src/ops.rs:320"]}])
# c07
new({"concept": "extensions a language's type server re-reads", "definition": "`languages.<l>.types.edits`: the extensions the type service type-checks after an edit (spec 03 Formats)",
     "family": "packs-loading-model",
     "implementations": [{"at": "crates/forge-packs/src/load/eco.rs:459", "kind": "dead"}, {"at": "packs/python/ecosystem.yaml:129", "kind": "dead"}, {"at": "packs/typescript/ecosystem.yaml:94", "kind": "dead"},
                         {"at": "packs/typescript/tools/typescript-native.yaml:23", "kind": "owner"}],
     "owner_now": "packs/typescript/tools/typescript-native.yaml:23", "owner_should": "the tool's serve.types.watch (drop languages.<l>.types.edits from spec 03 and the model)", "status": "multi-differ",
     "differences": [{"input": "a .ts file edited in a unit of language tsx", "answers": ["packs/typescript/ecosystem.yaml:94 types.edits: [tsx]: not re-read", "packs/typescript/tools/typescript-native.yaml:23 watch: re-read (ts is watched)"]}],
     "enforce": "one field says which edits a type server re-reads; a load check refuses the other"},
    F("DEAD", "packs-loading-model", "crates/forge-packs/src/load/eco.rs:459", ["crates/forge-packs/src/model/ecosystem.rs:212", "packs/python/ecosystem.yaml:129", "packs/typescript/ecosystem.yaml:94", "packs/typescript/tools/typescript-native.yaml:23", "spec/03-conditions-and-facts.md:325"],
      "languages.<l>.types.edits is loaded into Language.types.1 and never read: every reader destructures `(tool, _)`. Spec 03 documents it as the extensions type-checked after an edit; the live answer is the tool's serve.types.watch, and for TypeScript the two lists disagree.",
      "eco.rs:459 `Some((tool, t.edits.clone()))`; jobs.rs:159 `.and_then(|(tool, _)| self.catalog().tool(tool))`; typescript ecosystem `types: {tool: tsc, edits: [tsx]}` vs typescript-native.yaml `watch: [ts, tsx, mts, cts, js, jsx, mjs, cjs]`",
      "drift", "", "G1", "final/sweep-r1-2:F7"))
# c10
add_to("how a call touches a path",
    F("DUP", "guard-commands", "crates/forge-app/src/hook/decide/pre.rs:58", ["crates/forge-app/src/hook/decide/pre.rs:122", "crates/forge-app/src/hook/decide/agents.rs:93", "crates/forge-app/src/hook/cache.rs:101"],
      "For a server tool that is neither a read nor an edit tool (ServerTool::Other) the hook answers three ways: touched() (the internals refusal) treats it as changing its path fields, act() (the policy guard) as touching no file (Act::Other(None)), the reviewer gate denies it as a change. A file-scoped policy therefore never sees a server tool that writes.",
      "pre.rs:58 `let how = if ctx.server_tool(call) == ServerTool::Read { Touch::Reads } else { Touch::Changes };`; pre.rs:124 `ServerTool::Edit => Act::Files(FileTool::Edit, …), _ => Act::Other(None)`; agents.rs:94 `Tool::Server { .. } => Some(deny(texts::NO_CHANGES))`",
      "defect", "an MCP server with `paths: [path]` whose tool `move_file` is in neither its read nor edit list, called with path `.env`: the internals refusal treats .env as changed, while a policy denying edits of .env answers no opinion.", "G1", "final/sweep-r1-2:F10"),
    diffs=[{"input": "server tool in neither read nor edit list, path `.env`", "answers": ["crates/forge-app/src/hook/decide/pre.rs:58 touched: changes .env", "crates/forge-app/src/hook/decide/pre.rs:122 act: touches no file", "crates/forge-app/src/hook/decide/agents.rs:93: a change (denied to a reviewer)"]}],
    impls=[{"at": "crates/forge-app/src/hook/decide/pre.rs:117", "kind": "copy", "same_as": ["crates/forge-app/src/hook/decide/pre.rs:54"]}, {"at": "crates/forge-app/src/hook/decide/agents.rs:93", "kind": "copy", "same_as": ["crates/forge-app/src/hook/decide/pre.rs:54"]}])
# c26
new({"concept": "reading of an on/off environment switch", "definition": "how a FORGE_* variable that switches a feature off is read",
     "family": "paths-files",
     "implementations": [{"at": "crates/forge-core/src/world/env.rs:204", "kind": "local"}, {"at": "crates/forge-core/src/world/env.rs:218", "kind": "local"}, {"at": "crates/forge-core/src/world/env.rs:242", "kind": "local"}],
     "owner_now": "crates/forge-core/src/world/env.rs:218", "owner_should": "forge_core::world::env (one switch grammar, an EnvError for any other value)", "status": "multi-differ",
     "differences": [{"input": "FORGE_SERVERS=0 / FORGE_NO_DOWNLOAD=0", "answers": ["crates/forge-core/src/world/env.rs:218 switch: anything but `off` is on, silently", "crates/forge-core/src/world/env.rs:204 downloads: any non-empty value is off", "crates/forge-core/src/world/env.rs:242 forced: other words are an EnvError"]}],
     "enforce": "one reader per switch grammar; spec 11's variable table states it once"},
    F("DUP", "paths-files", "crates/forge-core/src/world/env.rs:218", ["crates/forge-core/src/world/env.rs:204", "crates/forge-core/src/world/env.rs:242", "spec/11-outputs-and-cli.md:326"],
      "Three conventions to read a switch in one owner: FORGE_NO_DOWNLOAD by presence, FORGE_CAPABILITIES/FORGE_SERVERS only the exact word `off` (any other value silently on), FORGE_ASK_REVIEW-style strict words with an EnvError. The spec states each, so no single rule tells a user what turns a feature off.",
      "env.rs:205 `if self.get(\"FORGE_NO_DOWNLOAD\").is_some() { Switch::Off }`; env.rs:219 `if self.get(name) == Some(\"off\") { Switch::Off } else { Switch::On }`",
      "smell", "FORGE_SERVERS=OFF or 0: servers stay on with no word; FORGE_NO_DOWNLOAD=0 turns downloads off.", "G1", "final/sweep-r1-2:F26"))

shutil.copy(LP, 'ledger.before-apply.jsonl')
with open(LP, 'w') as o:
    for r in L:
        o.write(json.dumps(r, ensure_ascii=False) + '\n')
with open('../fresh-r1.jsonl', 'w') as o:
    for f in fresh:
        o.write(json.dumps(f, ensure_ascii=False) + '\n')
print(len(L), len(fresh))
