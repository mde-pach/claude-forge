# manual decisions for multi-implementation concepts of g06 (read from code and verified ledgers)
A='crates/forge-app/src/'; C='crates/forge-check/src/'; CO='crates/forge-core/src/'; T='crates/forge-tests/'
D={}
def d(c,**k): D[c]=k
d('Out port',status='single',owner_now=A+'port.rs:20',owner_should='forge_app::port',kinds={'crates/forge-cli/src/terminal.rs:58':'delegate'},
  enforce="Out is the only writer of stdout/stderr: clippy disallowed-methods std::io::stdout/stderr and print!/eprintln! (disallowed-macros) outside forge-cli terminal.rs")
d('a change as forge diff shows it',status='multi-differ',owner_now=A+'report/sources/mod.rs:177',owner_should='forge_app::report::sources',
  kinds={A+'report/mod.rs:312':'glue',A+'writing.rs:25':'delegate',A+'apply/round.rs:140':'copy'},
  diffs=[("a setup change to a machine-only file",[A+"report/sources/mod.rs:177: header '<path> (this machine, not committed)'",A+"apply/round.rs:140: header '<path>' alone (calls report::unified directly)"])],
  enforce="make report::unified pub(in crate::report) so apply's setup preview must call change_lines")
d('a line told to the person',status='multi-differ',owner_now='crates/forge-cli/src/terminal.rs:52',owner_should='forge_app::port (one person_line used by forge-cli Std/Console and the hook ask reason)',
  kinds={'crates/forge-cli/src/terminal.rs:69':'delegate','crates/forge-cli/src/main.rs:52':'copy','crates/forge-cli/src/terminal.rs:88':'copy','crates/forge-app/src/hook/decide/ask.rs:47':'copy','crates/forge-app/src/hook/decide/ask.rs:53':'copy'},
  diffs=[("a multi-line question",["crates/forge-cli/src/terminal.rs:88 Console::show: 'forge: ' on the first line only","crates/forge-cli/src/terminal.rs:52 person_lines: 'forge: ' on every line"]),
         ("a line said while the tour holds lines",["crates/forge-cli/src/main.rs:52 say: printed at once to stderr","crates/forge-cli/src/terminal.rs:69 Std::tell: held until the tour releases the terminal"])],
  enforce="one person_line fn; CI pattern refusing the literal \"forge: \" outside it")
d('a note as the notes file holds it',status='multi-differ',owner_now=CO+'output.rs:273',owner_should='forge_core::output (Note: Serialize + Deserialize, subject typed)',
  kinds={A+'hook/notes.rs:20':'copy',A+'hook/notes.rs:63':'local',A+'check.rs:432':'copy'},
  diffs=[("hook records Note(NotEnforced, about rule r, 'x'), then forge status --json",[A+"hook/notes.rs:63: {\"about\": null, \"text\": \"r: x\"} (subject folded into text)",CO+"output.rs:273: {\"about\": \"r\", \"text\": \"x\"}"]),
         ("forge check --json of a run with a note about rule r",[A+"check.rs:432: {kind, rule, text}",CO+"output.rs:273 (every other note JSON): {kind, about, text, next}"])],
  enforce="delete StoredNote; NoteStore stores forge_core Note through its serde form; json_report serialises Note")
d('advice shown this turn',status='single',owner_now=C+'settle.rs:20',owner_should='forge_check::settle (AdviceLedger)',
  kinds={A+'hook/turn.rs:204':'delegate',A+'hook/turn.rs:227':'delegate'},enforce="AdviceLedger fields private; Turn only stores and returns it")
d('agent hint text of a removed public API',status='multi-same',owner_now='none',owner_should='forge_extensions::support (one const)',
  kinds={'crates/forge-extensions/src/python/public_api.rs:23':'copy','crates/forge-extensions/src/typescript/public_api.rs:18':'copy'},
  enforce="one pub(crate) const in forge-extensions support; CI pattern on the hint text outside it")
d('area of an after-edit run',status='single',owner_now='crates/forge-sdk/src/action.rs:58',owner_should='forge_sdk::action (Area)',drop=[C+'policy.rs:13'],
  note="forge-check policy.rs:13 PhaseMode answers whether phases run as after an edit, not where its files are: removed from this concept",enforce="single type; forge-check re-exports it")
d('attribution key of a finding',status='multi-same',owner_now=C+'exec/action/once.rs:187',owner_should='forge_check::exec (one Keys type built by attribution_key)',
  kinds={C+'exec/mod.rs:336':'copy',C+'exec/action.rs:84':'copy'},
  diffs=[],enforce="one struct for the keys of a run's candidates (Vec<Option<String>>), built only by attribution_key")
d('audit status text',status='multi-same',owner_now='none (AuditStatus::line is dead; the report renders word and text itself)',owner_should='forge_tools::audit (AuditStatus word + text, one IntoStaticStr for every variant)',
  kinds={A+'report/sources/rules.rs:195':'copy','crates/forge-tools/src/audit.rs:40':'dead',A+'report/mod.rs:201':'glue',A+'report/text.rs:109':'local',A+'report/sources/mod.rs:266':'local'},
  enforce="AuditLine carries the AuditStatus (not &'static str); report text calls AuditStatus::line; progress matches the enum")
d('candidate at a location',status='single',owner_now='crates/forge-extensions/src/support/mod.rs:241',owner_should='forge_extensions::support (pack code), over forge_sdk Location',
  kinds={C+'exec/action/check.rs:79':'local','crates/forge-extensions/src/docker/compose/advice.rs:63':'local'},
  note="Judge::about_run (forge-check) builds an engine Candidate for a run as a whole: a different input type; it is the 'origin of a candidate' choice, not a second builder of pack candidates",
  enforce="sdk Candidate constructors private to forge-sdk/support; pack code builds candidates only through Call::at_line/at_file/candidate")
d("cap of a rule run's findings",status='multi-differ',owner_now=C+'settle.rs:210',owner_should='forge_check::settle (cap from RunPolicy, count as a typed field)',
  kinds={C+'policy.rs:152':'glue'},add=[('crates/forge-extensions/src/typescript/snapshot_stale.rs:60','copy')],
  diffs=[("snapshot-stale finds 15 stale snapshots in one run",["crates/forge-extensions/src/typescript/snapshot_stale.rs:60: keeps the first 10 (MAX_SHOWN) before the run sees them",C+"settle.rs:210: the run's own cap and '... and <n> more' count apply to the 15 candidates"])],
  enforce="extensions return every candidate (no MAX_SHOWN); the cap lives only in RunPolicy and settle")
d('capabilities section',status='single',owner_now=A+'report/sources/machine.rs:59',owner_should='forge_app::report::sources::machine',kinds={A+'report/sources/machine.rs:59':'owner',A+'report/mod.rs:147':'glue'},
  enforce="single builder; the selector state it shows comes from the one SelectorHere (see 'whether the capability selector is on here')")
d('catalogue entry line',status='single',owner_now=A+'report/mod.rs:158',owner_should='forge_app::report',drop=[C+'catalogue.rs:27'],
  note="forge-check catalogue.rs:27 Entry::line_text is the line of one catalogue entry in a listing, not the report's catalogue line (reach and count): removed",enforce="single type built by Sources::catalogues")
d("command line shown from a unit's directory",status='multi-differ',owner_now=C+'exec/action.rs:215',owner_should='forge_core::shell (shown_in(dir, line), quoting the directory)',
  kinds={A+'apply/round.rs:135':'copy'},
  diffs=[("tool ruff, operation lint, unit pkg",[C+"exec/action.rs:215: '(cd pkg && ruff check ...)'",A+"apply/round.rs:135: 'ruff lint (in pkg)'"]),
         ("unit directory 'my pkg'",[C+"exec/action.rs:215: '(cd my pkg && ...)' unquoted, not pasteable",A+"apply/round.rs:135: 'ruff lint (in my pkg)'"])],
  enforce="one fn in forge_core::shell; CI pattern refusing format!(\"(cd {\" elsewhere")
d('counts of the report',status='single',owner_now=A+'report/mod.rs:30',owner_should='forge_app::report')
d('decision text of a binding',status='single',owner_now=A+'report/sources/rules.rs:24',owner_should='forge_app::report::sources::rules',drop=[A+'apply/tour.rs:17'],
  note="M61 refuted: tour maps the same ProjectSays to its Bind widget enum, a different edge, not a copy")
d('dependency role words',status='single',owner_now='crates/forge-packs/src/model/items.rs:1182',owner_should='forge_apply::setup (edge text) or pack data',kinds={'crates/forge-apply/src/setup/propose.rs:264':'delegate'},
  note="M65 refuted: propose.rs calls NeedRole::words")
d('drift lines told to the person',status='single',owner_now='crates/forge-apply/src/change.rs:215',owner_should='forge_apply::change (Drift Display)',kinds={A+'apply/mod.rs:195':'delegate'})
d('enforcement line',status='single',owner_now=A+'report/sources/rules.rs:86',owner_should='forge_app::report::sources::rules',kinds={A+'report/mod.rs:72':'glue'})
d('exit code of a run status',status='multi-same',owner_now='none (RunStatus::exit_code and forge check\'s own match to Exit)',owner_should='forge_check::policy (RunStatus maps to one exit enum forge-app\'s Exit is built from)',
  kinds={C+'policy.rs:175':'owner',A+'check.rs:118':'copy',C+'run.rs:103':'delegate'},drop=[A+'exit.rs:24'],
  note="Exit::code (exit.rs:24) is the process code of an Exit, concept 'exit status of a command'; hook/turn.rs:302 RunVerdict answers what Stop does (M0 implementation refuted)",
  diffs=[],enforce="delete RunStatus::exit_code; RunStatus -> Exit in one From impl; JSON 'exit' written from Exit::code")
d('exit of an error',status='multi-same',owner_now=A+'exit.rs:105',owner_should='forge_app::exit (AppError::exit)',kinds={'crates/forge-cli/src/main.rs:175':'copy'},
  enforce="render asks AppError::exit (or a typed StdoutClosed outcome) instead of matching the variant again")
d('exit status of a command',status='single',owner_now=A+'exit.rs:11',owner_should='forge_app::exit',drop=[C+'exec/shell.rs:98'],
  note="exec/shell.rs:98 is the shell action's failure note (its exit status as text), a different concept; g12 M45's spec difference (04.130 vs 08.33) belongs to that note and is kept as a difference here because the ledger merged it",
  diffs=[("shell action exiting 3 with stderr 'boom'",["spec 04.130: 'r: the shell command exited 3'","spec 08.33 and "+C+"exec/shell.rs:98: 'r: the shell command exited 3 (boom)'"])])
d('findings of a rule (test support)',status='single',owner_now=T+'src/run.rs:385',owner_should='forge_tests::run (Run)',kinds={T+'src/report.rs:35':'test'},
  drop=[T+'tests/forge/s04_rules/rules/patterns.rs:30',T+'tests/forge/s07_decisions/personal_accept_settings.rs:201'],note="M71 refuted: the inline uses are one-finding assertions; sorted_messages delegates")
d("forge diff's text",status='single',owner_now=A+'report/text.rs:27',owner_should='forge_app::report::text')
d('forge section',status='single',owner_now=A+'report/mod.rs:17',owner_should='forge_app::report')
d('forge-failure note',status='multi-differ',owner_now='none (hook decide::failed and forge-check action::failure)',owner_should='forge_core::output (Note::failure(what, err), .about(rule) for rule runs)',
  kinds={A+'hook/decide/mod.rs:465':'owner',C+'exec/action.rs:173':'owner',A+'hook/runtime/mod.rs:431':'copy',A+'hook/mod.rs:124':'copy',A+'hook/runtime/mod.rs:376':'copy',A+'hook/turn.rs:294':'copy'},
  drop=['spec/01-principles.md:36','spec/08-runs.md:276','spec/05-norms-capabilities-setups.md:293','spec/11-outputs-and-cli.md:49'],
  add=[(C+'run/steps.rs:136','copy'),(A+'hook/mod.rs:130','copy'),(A+'hook/turn.rs:401','copy')],
  diffs=[("a shell action of rule r exits 3 with stderr 'boom' vs a function action of rule r fails with 'boom'",[C+"exec/shell.rs:96 (and run/steps.rs:136): text 'r: the shell command exited 3 (boom)' about r",C+"exec/action.rs:173 via action/code.rs:63: text 'boom' about r, no '<rule>: ' prefix"])],
  enforce="NoteKind::ForgeFailure notes made only by Note::failure: Note::new refuses the kind (a separate NoteKind for new()), or a CI pattern on Note::new(NoteKind::ForgeFailure")
d('heading and list as text',status='multi-differ',owner_now=A+'report/text.rs:10',owner_should='forge_app::report::text (heading_list)',kinds={A+'check.rs:298':'copy',A+'report/text.rs:221':'delegate'},
  diffs=[("a run with no notes",[A+"report/text.rs:10: 'Notes: none'",A+"check.rs:298: no Notes line"]),("a note whose text has two lines",[A+"report/text.rs:10: continuation indented by 4",A+"check.rs:298: continuation not indented"])],
  enforce="heading_list pub(crate) in report::text and used by forge check's notes_text; delete notes_text")
d('how a report is printed',status='multi-same',owner_now=A+'status.rs:21',owner_should='forge_app::status (Render)',kinds={'crates/forge-cli/src/terminal.rs:61':'delegate'},add=[(A+'check.rs:43','copy')],
  note="forge check and forge pack test carry the same text/JSON choice as json: bool",enforce="Render is the only form type; clap maps --json to Render in forge-cli")
d('how notes name the type service',status='single',owner_now='crates/forge-services/src/types/client.rs:252',owner_should='forge_services::types (one const label)',kinds={A+'hook/runtime/types.rs:124':'delegate'})
d('identifier at the start of a text',status='single',owner_now='crates/forge-extensions/src/docs/mentions.rs:259',owner_should='forge_extensions::docs::mentions',
  drop=['crates/forge-extensions/src/support/text.rs:6','crates/forge-ecosystems/src/lsp.rs:264',C+'exec/files/related.rs:44'],
  note="M59 refuted: the word-character tests belong to 'whether a name occurs as a whole word'; lsp.rs word_at_index takes '$' as a parameter")
d('identity of a note',status='multi-same',owner_now=CO+'output.rs:306',owner_should='forge_core::output (Note::identity)',kinds={A+'hook/notes.rs:32':'copy'},
  enforce="StoredNote removed (see 'a note as the notes file holds it'); NoteStore compares Note::identity")
d('item and reason',status='single',owner_now=A+'report/mod.rs:123',owner_should='forge_app::report')
d('key path joined for display',status='multi-same',owner_now='crates/forge-apply/src/place.rs:134',owner_should='forge_apply::place (KeyPath Display)',kinds={'crates/forge-apply/src/change.rs:92':'copy'},
  enforce="KeyPath segments private; Edit::fmt writes the KeyPath through Display")
d('line number of a byte offset',status='multi-differ',owner_now='none',owner_should='forge_core::lines (line_of(text, offset), 1-based, plus a 0-based form)',
  kinds={'crates/forge-extensions/src/support/text.rs:25':'copy','crates/forge-packs/src/model/files.rs:492':'copy',C+'exec/records.rs:21':'copy',C+'exec/pattern.rs:130':'copy','crates/forge-tools/src/read/lines.rs:57':'copy','crates/forge-extensions/src/supply_chain/new_deps/mod.rs:176':'copy','crates/forge-extensions/src/typescript/public_api.rs:292':'copy','crates/forge-extensions/src/python/alembic/fk_index.rs:37':'copy'},
  diffs=[("a byte offset on the third line",["crates/forge-extensions/src/support/text.rs:25 (and the four u32::try_from(i + 1) copies): 3","crates/forge-extensions/src/typescript/public_api.rs:292 line_at: 2 (0-based)"])],
  enforce="one helper in forge_core re-exported by forge_sdk; CI pattern on 'try_from(i + 1)'")
d('line of a key in a config text',status='multi-differ',owner_now=C+'exec/keys/doc.rs:47',owner_should='forge_core document parsers (key spans per format), exposed to pack code through forge_sdk',
  kinds={'crates/forge-extensions/src/supply_chain/new_deps/mod.rs:176':'copy','crates/forge-extensions/src/supply_chain/new_deps/npm.rs:144':'copy'},
  diffs=[("package.json with '\"keywords\": [\"react\"]' above '\"dependencies\": {\"react\": ...}'",["crates/forge-extensions/src/supply_chain/new_deps/npm.rs:144: the keywords line (first line containing '\"react\"')",C+"exec/keys/doc.rs:47: the dependencies line ('\"react\"\\s*:')"])],
  enforce="key line offered by forge_sdk; extensions do not scan lines for keys (CI pattern on contains(\"\\\"{name}\\\"\"))")
d('list of names for a person (a, b and c)',status='multi-differ',owner_now='none',owner_should='forge_core::text (and_list)',
  kinds={'crates/forge-extensions/src/support/text.rs:30':'copy','crates/forge-guard/src/decider/package.rs:152':'copy','crates/forge-guard/src/guard.rs:225':'local'},
  add=[(A+'hook/decide/post.rs:244','copy'),(A+'catalogue.rs:151','copy')],
  diffs=[("names [a, b]",["crates/forge-extensions/src/support/text.rs:30 and_list, crates/forge-guard/src/decider/package.rs:152 list, "+A+"hook/decide/post.rs:244: 'a and b'",A+"catalogue.rs:151: 'a, b'"])],
  enforce="one and_list in forge_core::text (forge-guard and pack code can reach forge-core); CI pattern on join(\", \") in person texts")
d('list shortened with a count of the rest',status='multi-differ',owner_now='none',owner_should='forge_core::text (Shown {items, rest}; each surface renders its tail)',
  kinds={A+'hook/review.rs:243':'copy',A+'hook/decide/events.rs:46':'copy',A+'catalogue.rs:158':'copy','crates/forge-model/src/plan.rs:161':'copy','crates/forge-extensions/src/docs/mentions.rs:113':'copy',C+'exec/files/sets.rs:230':'copy',C+'settle.rs:216':'copy',A+'hook/decide/events.rs:104':'copy'},
  diffs=[("8 items over a cap of 3",[C+"exec/files/sets.rs:230 few: 'a, b, c and 5 more'",A+"hook/review.rs:243 listed: '  a\\n  b\\n  c\\n  (5 more)'",C+"settle.rs:216: '...\\n... and 5 more'","crates/forge-extensions/src/docs/mentions.rs:113: '(and 5 more)'",'crates/forge-model/src/plan.rs:161: \' (and 5 more)\''])],
  enforce="one fn returning the shown items and the rest count; caps from Budgets/RunPolicy; CI pattern on 'more)' literals")
d('missing tool line',status='single',owner_now=A+'report/mod.rs:215',owner_should='forge_app::report')
d('move line',status='single',owner_now=A+'report/sources/machine.rs:43',owner_should='forge_app::report::sources::machine',kinds={A+'report/mod.rs:287':'glue'})
d('name a capability is used by',status='multi-differ',owner_now='crates/forge-capabilities/src/gates.rs:51',owner_should='forge_capabilities::gates (ActiveCapability.name)',kinds={A+'report/text.rs:176':'copy'},
  drop=[A+'apply/tour.rs:147'],note="apply/tour.rs:147 names a tool from a setup id (M25 implementation refuted)",
  diffs=[("active move python/migrate-uv plus a project capability .forge/capabilities/migrate-uv.md",["crates/forge-capabilities/src/gates.rs:51: 'python/migrate-uv' (last segment is not unique)",A+"report/text.rs:176: 'claude-forge use migrate-uv', which names the project capability"])],
  enforce="MoveLine carries the gathered name; report text never splits ids (CI pattern on rsplit('/') in report)")
d('name of a run status in the check report',status='single',owner_now=A+'check.rs:432',owner_should='forge_check::policy (RunStatus names, 11.26: advice-only written pass)',kinds={C+'policy.rs:162':'dead',A+'check.rs:432':'owner'},
  note="RunStatus's serde kebab-case names are never emitted (dead derive); json_report's match is the only live answer",
  enforce="remove the Serialize derive or make it the one name (with AdviceOnly renamed pass) and serialise it")
d('next step of a note',status='multi-differ',owner_now=CO+'output.rs:255',owner_should='forge_core::output (Note::lines(): note line and next-step line)',
  kinds={A+'check.rs:291':'copy',A+'check.rs:397':'copy',A+'port.rs:26':'copy',A+'report/text.rs:224':'copy',A+'hook/decide/events.rs:99':'copy',A+'remove.rs:92':'copy',A+'report/text.rs:38':'local',CO+'output.rs:263':'owner',CO+'output.rs:293':'owner',CO+'output.rs:313':'owner',CO+'output.rs:246':'owner'},
  diffs=[("note 'x' with next step 'next: run y'",[A+"check.rs:291 / report text: '  x\\n    next: run y'",A+"port.rs:26 Out::note: 'forge: note: x\\nforge:   next: run y'",A+"hook/decide/events.rs:99 session line: 'Forge: x\\n  next: run y'"]),
         ("forge remove leaves the machine record",[A+"remove.rs:92: 'note: ...' told by hand, no Note, not in status notes or JSON",CO+"output.rs:273: a Note with a kind"])],
  enforce="Note fields private behind accessors; renderers call one Note::lines; CI pattern on '\"note: ' literals")
d('norms defaults line',status='single',owner_now='crates/forge-apply/src/desired/norms.rs:14',owner_should='forge_apply::desired::norms',kinds={T+'tests/forge/s05_norms_capabilities_setups.rs:41':'test'},
  note="the test pins the spec text by design (M73 refuted as a defect)")
d('not-enforced rules line',status='single',owner_now=A+'hook/decide/post.rs:130',owner_should='forge_app::hook::decide::post',kinds={A+'hook/store.rs:270':'delegate'})
d('note',status='multi-differ',owner_now=CO+'output.rs:273',owner_should='forge_core::output (Note; forge_sdk re-exports it)',
  kinds={'crates/forge-extensions/src/support/mod.rs:246':'delegate','crates/forge-sdk/src/action.rs:517':'copy',CO+'output.rs:288':'owner'},
  diffs=[("pack code wants a note about rule r with a next step",[CO+"output.rs:273: kind, subject, text, next","crates/forge-sdk/src/action.rs:517: kind and text only; forge-check finish re-stamps the subject to the rule and no next step can be given"])],
  enforce="forge_sdk `pub use forge_core::output::Note` (serde form shared); delete the sdk struct")
d('note kinds',status='multi-same',owner_now=CO+'output.rs:191',owner_should='forge_core::output (NoteKind, re-exported by forge_sdk)',
  kinds={'crates/forge-sdk/src/action.rs:487':'copy','crates/forge-sdk/src/action.rs:503':'glue','crates/forge-tools/src/sdk.rs:219':'glue'},
  note="M12/F105 refuted as drift: both conversions are exhaustive matches, so the compiler keeps the enums equal; the duplicate enum stays (DUP smell)",
  dropfind=[('DRIFT','spec/11-outputs-and-cli.md')],
  addfind=[dict(code='DUP',at='crates/forge-sdk/src/action.rs:487',others=[CO+'output.rs:191','crates/forge-sdk/src/action.rs:503','crates/forge-tools/src/sdk.rs:219'],what="forge-sdk keeps its own NoteKind with the same six variants as forge-core's and two hand conversions; the exhaustive matches keep them equal, but the second enum and both conversions are redundant (spec 11.6 defines one list).",evidence="crates/forge-sdk/src/action.rs:487 `pub enum NoteKind`; :503 `impl From<NoteKind> for forge_core::NoteKind`",severity='smell',src='fam/g06:M12')],
  enforce="forge_sdk re-exports forge_core::output::NoteKind (JsonSchema behind the sdk feature); delete the copy and both conversions")
d('note of a check that did not check',status='multi-differ',owner_now=C+'outcome.rs:76',owner_should='forge_check::outcome (Skip::note)',kinds={C+'exec/astgrep.rs:190':'copy'},
  diffs=[("a rule whose pattern does not compile vs an ast-grep match the type service cannot settle",[C+"outcome.rs:76: 'not checked: ..' as ForgeFailure (status line 'forge ⚠ failed')",C+"exec/astgrep.rs:190: 'not checked: ..' as NotEnforced (status line '◐ not checked here')"])],
  enforce="astgrep returns a Skip; only Skip::note builds 'not checked:' notes")
d('notes a hook recorded',status='multi-same',owner_now=T+'src/project.rs:472',owner_should='forge_tests::project (Project::take_notes, through forge status)',
  kinds={T+'src/state.rs:196':'delegate',T+'tests/forge/s07_decisions/file_and_decisions.rs:44':'copy',T+'tests/forge/s07_decisions/file_and_decisions.rs:215':'copy'},
  drop=['spec/09-session.md:401','spec/11-outputs-and-cli.md:57'],enforce="tests read notes only through the binary (CI pattern on 'notes' paths under the state dir in tests/)")
d('notes meaning a rule is not covered here',status='multi-differ',owner_now='none',owner_should='forge_core::output (NoteKind::uncovered())',
  kinds={A+'check.rs:391':'copy',A+'hook/statusline.rs:33':'copy'},
  diffs=[("a ForgeFailure note (a pattern that does not compile)",[A+"check.rs:391: listed under 'Not covered'",A+"hook/statusline.rs:33: not counted as not checked; shown as 'forge ⚠ failed'"])],
  enforce="one NoteKind method; DR7: no inline NoteKind lists (CI pattern on matches!(.., NoteKind::MissingTool | NoteKind::NotEnforced")
d('notes of a kind in a report',status='multi-differ',owner_now=T+'src/report.rs:10',owner_should='forge_tests::report (note_texts over any report value)',
  kinds={T+'src/report.rs:10':'test',T+'src/state.rs:190':'copy',T+'tests/forge/s05_norms_capabilities_setups/capabilities.rs:76':'copy',T+'tests/forge/s04_rules/rules.rs:47':'copy'},
  diffs=[("notes [NotEnforced 'a', MissingTool 'b']",[T+"tests/forge/s04_rules/rules.rs:47 notes_text: every kind joined",T+"src/report.rs:10 note_texts(kind): only that kind"]),
         ("a selector note reworded so it no longer contains 'selector'",[T+"tests/forge/s05_norms_capabilities_setups/capabilities.rs:76 selector_notes: finds nothing (filters by text), s05_34/36/42 pass with a call made",T+"src/report.rs:10: filters by kind, still finds it"])],
  enforce="one harness helper; tests filter notes only through it")
d('notes of a level shown to the person',status='multi-same',owner_now=A+'status.rs:44',owner_should='forge_app::status (extra_notes, used by apply)',kinds={A+'apply/mod.rs:233':'copy'},
  note="M5 refuted: the three stated differences do not happen (apply stops on unknown ids, status shows desired warnings in build, apply's launcher note is printed by the CLI); the two assemblies agree today",
  enforce="apply calls extra_notes with its HookNotes mode")
d('notes the person is told are waiting',status='multi-differ',owner_now='none',owner_should='forge_app::hook::notes (one Waiting summary: notes to mention, count, failed/unchecked flags)',
  kinds={A+'hook/decide/events.rs:93':'copy',A+'hook/statusline.rs:16':'copy'},
  diffs=[("waiting notes [ForgeFailure]",[A+"hook/decide/events.rs:93 session line: names the note",A+"hook/statusline.rs:16: 'forge ⚠ failed'"]),
         ("two NotEnforced notes about rule r with different texts",[A+"hook/decide/events.rs:93: shows both",A+"hook/statusline.rs:16: '2 not checked' (subject is None after NoteStore::read)"])],
  enforce="both surfaces render one Waiting value computed in hook::notes")
d('notes without repeats',status='multi-differ',owner_now=CO+'output.rs:337',owner_should='forge_core::output (Output::note / one push_once by Note::identity)',
  kinds={A+'hook/notes.rs:81':'copy','crates/forge-services/src/lifecycle.rs:172':'copy','crates/forge-services/src/start.rs:206':'copy','crates/forge-services/src/types/service/connections.rs:121':'copy',A+'servers.rs:124':'copy'},
  diffs=[("the same note given twice",["crates/forge-services/src/lifecycle.rs:172: newest kept, moved to the end",A+"servers.rs:124: first kept in place",CO+"output.rs:337 Output::note: replaced in place (11.10)"])],
  enforce="Vec<Note> never pushed directly outside Output (an Output/Notes type only forge-core mutates)")
d('origin of a candidate',status='multi-differ',owner_now=C+'exec/mod.rs:136',owner_should='forge_check::exec (one attribution function, rewritten files passed in)',
  kinds={C+'outcome.rs:10':'glue',C+'exec/action/check.rs:105':'owner',C+'exec/mod.rs:147':'owner',C+'run/base.rs:242':'local',C+'run/finish.rs:125':'copy',C+'exec/action/check.rs:79':'local',C+'exec/files.rs:229':'local'},
  diffs=[("after-edit run; lint finding located in unchanged a.py with a related location in edited b.py",[C+"exec/mod.rs:136 origin_by_file: InUnchangedFile (dropped with a note)",C+"run/finish.rs:125 attribute: InChangedFile (blocks)"])],
  enforce="Origin constructors private to exec; finish passes the rewritten files to origin_by_file")
d('pack line',status='single',owner_now=A+'report/mod.rs:42',owner_should='forge_app::report')
d('pin line',status='single',owner_now=A+'report/mod.rs:226',owner_should='forge_app::report',drop=['crates/forge-tools/src/provision.rs:286'],
  note="ProvisionReport::installed_line is the 'installed <tool> <version>' line after provisioning, a different question")
d('position of the bracket closing an opening one',status='single',owner_now='crates/forge-extensions/src/python/alembic/fk_index.rs:124',owner_should='forge_extensions::python::alembic',
  kinds={'crates/forge-extensions/src/python/alembic/fk_index.rs:124':'owner'},drop=['crates/forge-ecosystems/src/python/imports.rs:15','crates/forge-ecosystems/src/typescript/tsscan/mod.rs:86'],
  note="M41/F78 refuted (close/c05-unsure-b): imports.rs line_end finds the end of a Python logical line and tsscan skip_group matches TypeScript groups; one question in two grammars is not a copy")
d('pretty JSON text',status='multi-differ',owner_now=A+'status.rs:84',owner_should='forge_app::status (pretty, pub(crate))',kinds={A+'status.rs:84':'owner',A+'hook/review.rs:256':'copy'},
  diffs=[("a value whose serialisation fails",[A+"status.rs:84: prints an empty text",A+"hook/review.rs:256: falls back to compact JSON"])],enforce="one helper; CI pattern on to_string_pretty outside it")
d('product texts restated in tests',status='multi-same',owner_now='the product constants (forge-app hook/review.rs, decide/pre.rs, turn.rs, capabilities deliver.rs, forge-apply desired/norms.rs)',owner_should='forge_tests::fixtures (each spec text written once in the harness)',
  note="M73 refuted as a defect: tests pin the spec text by design; the harness-internal repeats (g10 M102) stay",
  diffs=[("TODO_MSG/NOTE_MSG/SHIPIT_REASON in fixtures.rs",[T+"src/fixtures.rs:260/272/286: repeat the TODO_RULE/NOTE_RULE/SHIPIT_DENY texts by hand",T+"src/fixtures.rs:173: the rule texts"]),("the const name NOT_INSTALLED",[T+"tests/forge/s10_apply/entries.rs:226: one text","managers.rs NOT_INSTALLED: another text"])],
  enforce="one const per spec text in forge-tests fixtures; test files import it")
d('program name in output text',status='multi-same',owner_now=CO+'lib.rs:38',owner_should='forge_core (PROGRAM)',
  kinds={A+'report/sources/machine.rs:248':'copy',A+'apply/tour.rs:151':'copy',A+'apply/round.rs:87':'copy',A+'catalogue.rs:158':'copy',A+'servers.rs:413':'copy'},
  add=[(A+'self_update.rs:78','copy'),(A+'self_update.rs:89','copy'),('crates/forge-apply/src/desired/commit.rs:12','copy'),('crates/forge-apply/src/desired/commit.rs:18','copy'),('crates/forge-apply/src/desired/mod.rs:119','copy'),('crates/forge-apply/src/diff/blocks.rs:10','copy'),(A+'report/text.rs:178','copy'),('crates/forge-packs/src/load/migrations.rs:168','copy')],
  enforce="CI pattern refusing the literal 'claude-forge' in crates/*/src outside forge-core lib.rs and Cargo metadata")
d('progress states',status='single',owner_now=A+'report/sources/mod.rs:266',owner_should='forge_app::report::sources',kinds={A+'report/mod.rs:275':'glue'})
d('regex escaping of a text',status='multi-differ',owner_now='none',owner_should='forge_core (one wrapper over fancy_regex::escape)',
  kinds={C+'exec/pattern.rs:52':'copy',C+'exec/keys/doc.rs:51':'delegate',CO+'glob.rs:346':'copy'},
  diffs=[("a pack pattern '[{key}]' with key 'a-z'",[C+"exec/pattern.rs:52 regex_escape: 'a\\-z', a literal class of a, -, z",C+"exec/keys/doc.rs:51 fancy_regex::escape: 'a-z', a range"])],
  enforce="clippy disallowed-methods fancy_regex::escape outside the forge-core wrapper; delete regex_escape")
d('report as JSON',status='single',owner_now=A+'report/mod.rs:438',owner_should='forge_app::report',kinds={A+'check.rs:432':'local'},
  note="check.rs json_report renders the run report (forge check), Report::json the level report (status/explain/diff): two different reports, not copies")
d('report as text',status='single',owner_now=A+'report/text.rs:155',owner_should='forge_app::report::text',kinds={A+'check.rs:374':'local',A+'report/text.rs:1':'owner'},
  note="check.rs full_report renders the run report of forge check --all, a different report from the level report")
d('report of one level',status='single',owner_now=A+'report/sources/mod.rs:198',owner_should='forge_app::report::sources',kinds={A+'report/mod.rs:376':'glue'})
d('report section',status='single',owner_now=A+'report/mod.rs:327',owner_should='forge_app::report')
d('response for a tool call the runner skipped',status='multi-differ',owner_now='none',owner_should='forge_sdk::action (one ActionResponse for ToolAnswer::Skipped)',
  kinds={'crates/forge-extensions/src/support/mod.rs:72':'copy',C+'functions/locks.rs:88':'copy'},
  diffs=[("the tool runner answers Skipped",["crates/forge-extensions/src/support/mod.rs:72: ran (no candidates) with a note: the rule counts as checked",C+"functions/locks.rs:88: ActionResponse::skipped: the rule counts as skipped (not checked)"])],
  enforce="ToolAnswer::Skipped converts to ActionResponse only through one From impl in forge-sdk")
d('result of a run',status='single',owner_now=C+'run.rs:75',owner_should='forge_check::run',kinds={C+'run/finish.rs:19':'owner'})
d('role pattern line',status='single',owner_now=A+'report/mod.rs:178',owner_should='forge_app::report')
d('rule or policy line',status='single',owner_now=A+'report/mod.rs:87',owner_should='forge_app::report')
d('run result as the session reads it',status='single',owner_now=A+'hook/runtime/checks.rs:84',owner_should='forge_app::hook::runtime::checks',kinds={A+'hook/turn.rs:313':'glue'})
d('run status',status='multi-differ',owner_now=C+'policy.rs:162',owner_should='forge_check::policy (RunStatus)',
  kinds={C+'policy.rs:236':'owner',C+'settle.rs:112':'delegate',A+'hook/turn.rs:302':'copy'},
  diffs=[("RunStatus::NotRun (staged changes could not be put back, run.rs:184)",[C+"policy.rs:162: not-run, exit 2",A+"hook/turn.rs:302 via hook/runtime/checks.rs:85: RunVerdict::Passes, recorded StopOutcome::Passed (not reachable from hooks today: only commit runs give Ok(NotRun))"])],
  enforce="the session keeps RunStatus (no RunVerdict); Stop matches RunStatus exhaustively")
d('separator of parts',status='multi-differ',owner_now='none',owner_should='forge_core::text (one join of parts by a blank line)',
  kinds={'crates/forge-capabilities/src/triggers.rs:273':'copy','crates/forge-capabilities/src/triggers.rs:19':'copy','crates/forge-capabilities/src/deliver.rs:19':'copy','crates/forge-capabilities/src/session.rs:54':'copy',A+'hook/decide/events.rs:32':'copy'},
  diffs=[("parts ['a', '  ']",[A+"hook/decide/events.rs:32 join: 'a'","crates/forge-capabilities/src/triggers.rs:273 join: 'a\\n\\n  '",A+"hook/decide/events.rs:231 join_lines: 'a\\n  '"])],
  note="same implementations as 'texts joined by a blank line'",enforce="one join helper; CI pattern on bare \"\\n\\n\" joins in forge-capabilities and hook decide")
d('server as forge status shows it',status='single',owner_now='crates/forge-services/src/start.rs:197',owner_should='forge_services::start (Starter::status), rendered by forge_app::report',
  kinds={'crates/forge-services/src/start.rs:51':'glue',A+'report/mod.rs:261':'glue',A+'report/text.rs:130':'local'})
d('setups section',status='single',owner_now=A+'report/sources/machine.rs:112',owner_should='forge_app::report::sources::machine',kinds={A+'report/mod.rs:169':'glue'})
d('severity of a finding',status='multi-same',owner_now=CO+'output.rs:17',owner_should='forge_core::output (Severity, re-exported by forge_sdk; rule severity mapped in one function)',
  kinds={C+'exec/mod.rs:370':'local','crates/forge-sdk/src/action.rs:27':'copy',C+'exec/action/code.rs:170':'glue','crates/forge-tools/src/sdk.rs:156':'glue'},drop=['crates/forge-packs/src/model/items.rs:126'],
  note="forge-packs items.rs:126 is the rule severity (Error, Advice, AdviceInTurn), a different concept",enforce="forge_sdk re-exports forge_core Severity; delete the mirror and the three hand conversions")
d('short form of a commit id',status='multi-differ',owner_now='none',owner_should='forge_core::world::git (short_rev, length in policy)',
  kinds={'crates/forge-sdk/src/action.rs:117':'copy',A+'hook/snapshot.rs:144':'copy'},
  diffs=[("rev abcdef1234567890",["crates/forge-sdk/src/action.rs:117 Base::label: 'HEAD (abcdef123456)' (12)",A+"hook/snapshot.rs:144: '(detached at abcdef1)' (7)"])],enforce="one fn; CI pattern on [..7]/[..12] slicing of revs")
d('status entry by id',status='multi-differ',owner_now=T+'src/report.rs:63',owner_should='forge_tests::report (entry exact, find_id deep, distinct names)',
  kinds={T+'src/fixtures.rs:156':'delegate',T+'src/report.rs:63':'owner',T+'src/report.rs:72':'test',T+'tests/forge/s05_norms_capabilities_setups/capabilities.rs:70':'copy',T+'tests/forge/s06_tools/audit.rs:31':'copy',T+'tests/forge/s04_rules/rules/tool_keys.rs:27':'copy',T+'tests/forge/s04_rules/rules/fix_tests.rs:124':'copy'},
  diffs=[("an id nested in another entry's JSON",[T+"tests/forge/s05_norms_capabilities_setups/capabilities.rs:70 capability_status (find_id): matches anywhere",T+"src/fixtures.rs:156 status_entry (report::entry): the section only"])],enforce="tests use fixtures::status_entry; find_id private")
d('stopped write message',status='multi-same',owner_now='crates/forge-apply/src/write.rs:34',owner_should="forge_apply::write (WriteError::Stopped Display, without the 'forge: ' prefix the edge adds)",
  kinds={A+'writing.rs:93':'copy',T+'src/fixtures.rs:246':'test'},enforce="forge-app renders the WriteError instead of re-spelling it")
d('summary of what a process printed',status='multi-differ',owner_now=CO+'failure.rs:11',owner_should='forge_core::failure (reason, excerpt length a parameter, one empty text)',
  kinds={CO+'failure.rs:4':'glue',CO+'failure.rs:6':'glue','crates/forge-tools/src/audit.rs:63':'copy','crates/forge-tools/src/provided.rs:70':'copy','crates/forge-tools/src/provision.rs:562':'copy'},
  note="exec/action/check.rs:15 excerpt answers the text of a finding made from an unattributed failure's output (08.47), a different question (M10 implementation refuted)",
  diffs=[("output 'banner\\nerr1\\nerr2', nothing declared",[CO+"failure.rs:11 reason: 'banner | err1 | err2'","crates/forge-tools/src/audit.rs:63 unreadable: 'banner / err1 / err2'","crates/forge-tools/src/provided.rs:70 and provision.rs:562: 'err2'"]),
         ("empty output",[CO+"failure.rs:11: 'it printed nothing'","crates/forge-tools/src/audit.rs:63: 'no output'","crates/forge-tools/src/provision.rs:562: 'no error message'"])],
  enforce="forge-tools calls failure::reason; CI pattern on lines().filter(non-empty).take/last in forge-tools")
d('template with named values filled',status='multi-differ',owner_now=CO+'template.rs:83',owner_should='forge_core::template (fill)',
  kinds={'crates/forge-services/src/launch.rs:102':'copy',A+'servers.rs:388':'copy',A+'servers.rs:405':'copy',A+'servers.rs:421':'copy','crates/forge-tools/src/served.rs:247':'copy','crates/forge-services/src/types/config.rs:230':'copy',C+'exec/files/sets.rs:240':'local',C+'exec/keys/ops.rs:150':'local',C+'exec/keys/ops.rs:154':'local',C+'exec/pattern.rs:34':'local'},
  diffs=[("template '{{x}}' with x=1",[CO+"template.rs:83: '{x}' (escaped braces kept)",A+"servers.rs:405 mcp_entry (str::replace): '{1}'"]),
         ("a runtime value holding '{package}'",[A+"servers.rs:388 fold-replace: filled again by the next placeholder",CO+"template.rs:83: filled once"]),
         ("'{a b}'",["crates/forge-services/src/types/config.rs:230 lone_placeholder and crates/forge-tools/src/served.rs:247: a lone placeholder",CO+"template.rs parts: literal text"])],
  enforce="clippy disallowed-methods str::replace on templates is not expressible; CI pattern on .replace(\"{\" in product crates; launch::fill deleted")
d('text cut to a character cap',status='multi-differ',owner_now=A+'hook/budgets.rs:17',owner_should='forge_core::text (cut(text, chars, marker), counting chars; TextCap uses it)',
  kinds={A+'hook/budgets.rs:8':'glue',A+'hook/turn.rs:264':'copy','crates/forge-capabilities/src/digest.rs:156':'copy','crates/forge-cli/src/tour.rs:774':'copy','crates/forge-tools/src/audit.rs:95':'copy',A+'hook/decide/events.rs:216':'copy',A+'hook/snapshot.rs:144':'copy'},
  diffs=[("text 'é' x 4000 under a 6000-character cap",[A+"hook/budgets.rs:17 TextCap::apply: counts 8000 bytes, cuts to about 3000 characters",A+"hook/turn.rs:264 keep_prompt: keeps all 4000"]),
         ("one line of 7000 bytes under a 6000 cap",[A+"hook/budgets.rs:17: '\\n(1 more lines)', nothing of the text",A+"hook/turn.rs:264: the first 6000 characters"]),
         ("a 70-character text",["crates/forge-tools/src/audit.rs:95 cut: 57 characters + '...'","crates/forge-cli/src/tour.rs:774 fit(.., 60): 59 characters + '…'"])],
  enforce="one cut fn in forge-core; CI pattern on chars().take( in product crates")
d('text given after an edit adds a catalogue entry',status='single')
d('text of a skipped rule run',status='multi-differ',owner_now=C+'outcome.rs:59',owner_should='forge_check::outcome (Skip::note, total over every Skip)',
  kinds={A+'pack/judge.rs:234':'copy',C+'outcome.rs:37':'glue',C+'run/finish.rs:64':'copy'},add=[(C+'run/base.rs:69','copy')],
  diffs=[("Skip::NeedsTypeService('down')",[C+"outcome.rs:59: 'not enforced: the type service is not available (down)' about the rule",C+"run/finish.rs:64: '...(down); the rules whose matches need it are not checked: r1, r2' with no subject"]),
         ("Skip::Unmet(None)",[C+"outcome.rs:59: no note",A+"pack/judge.rs:234: 'skipped: its condition does not hold'",C+"run/base.rs:69: 'it did not run there'"])],
  enforce="Skip::note total (no Option); pack test and base read it")
d('text of a unit',status='multi-differ',owner_now='crates/forge-model/src/units.rs:90',owner_should='forge_model::units (Unit Display)',kinds={'crates/forge-services/src/types/service/host.rs:256':'copy'},
  diffs=[("the root unit (empty directory)",["crates/forge-model/src/units.rs:90: 'the root'","crates/forge-services/src/types/service/host.rs:256: 'the repository'"])],
  enforce="forge-services names units through a Display given by the unit type (forge-services cannot depend on forge-model: move the text to a forge-core unit-dir newtype)")
d('text of a version',status='multi-differ',owner_now='none',owner_should='forge_sdk::version (DepVersion, used by forge-model)',
  kinds={'crates/forge-core/src/version.rs:67':'glue','crates/forge-core/src/version.rs:80':'glue','crates/forge-model/src/deps.rs:39':'copy','crates/forge-model/src/deps.rs:58':'delegate','crates/forge-model/src/ports.rs:203':'copy','crates/forge-sdk/src/version.rs:44':'copy'},
  diffs=[("an unreadable dependency version",["crates/forge-model/src/deps.rs:39 and ports.rs:203: 'an unreadable version'","crates/forge-sdk/src/version.rs:44: 'unknown'"])],
  enforce="one DepVersion type (forge-sdk) with one Display; forge-model uses it")
d('text of an open include setup',status='multi-same',owner_now='none',owner_should='forge_apply::setup (the proposal\'s question text)',
  kinds={A+'report/sources/machine.rs:120':'copy',A+'apply/round.rs:91':'copy'},enforce="the include setup carries its text; report and apply print it")
d('text without surrounding quotes',status='single',owner_now=C+'functions/tests.rs:94',owner_should='forge_check::functions::tests',drop=['crates/forge-extensions/src/typescript/prisma_drops.rs:199'],
  kinds={C+'functions/tests.rs:94':'owner'},note="M58 refuted: prisma_drops deletes every quote, ';', backtick and space ('a b' -> 'ab'): a different question")
d('texts joined by a blank line',status='multi-differ',owner_now='none',owner_should='forge_core::text (one join of parts)',
  kinds={A+'hook/decide/events.rs:32':'copy',A+'hook/decide/events.rs:231':'copy','crates/forge-capabilities/src/deliver.rs:19':'copy','crates/forge-capabilities/src/triggers.rs:19':'copy','crates/forge-capabilities/src/triggers.rs:273':'copy','crates/forge-capabilities/src/session.rs:54':'copy','crates/forge-capabilities/src/session.rs:127':'copy'},
  diffs=[("parts ['a', '  ']",[A+"hook/decide/events.rs:32 join: 'a'","crates/forge-capabilities/src/triggers.rs:273 join: 'a\\n\\n  '",A+"hook/decide/events.rs:231 join_lines: 'a\\n  '"])],
  enforce="one join helper; CI pattern on bare \"\\n\\n\" joins")
d('tools section',status='single',owner_now=A+'report/sources/tools.rs:15',owner_should='forge_app::report::sources::tools',kinds={A+'report/mod.rs:237':'glue'})
d('what becomes of findings only in unchanged files',status='single',owner_now=C+'run/finish.rs:164',owner_should='forge_check::run::finish',kinds={C+'policy.rs:128':'glue'})
d('what keeps a tool release from an operation (text)',status='multi-differ',owner_now='crates/forge-tools/src/ops.rs:95',owner_should="forge_tools (Refusal/Unavailable: one Display and a prefix-free reason() for the report)",
  kinds={A+'report/sources/tools.rs:70':'copy',A+'report/sources/tools.rs:90':'copy','crates/forge-model/src/plan.rs:158':'copy','crates/forge-tools/src/resolve.rs:190':'owner','crates/forge-tools/src/resolve.rs:682':'copy'},
  diffs=[("NotCovered{ruff, 0.1, Some(0.4)}",["crates/forge-tools/src/resolve.rs:190 note: 'not enforced: no Forge tool file covers ruff 0.1 (Forge drives ruff 0.4 and later)'",A+"report/sources/tools.rs:90: 'ruff 0.1: no Forge tool file covers it (Forge drives ruff 0.4 and later)'"]),
         ("VersionUnreadable for ruff",["crates/forge-tools/src/resolve.rs:682 version_lines: 'ruff: its version could not be read'","Display: 'skipped: the version of ruff could not be read'"])],
  enforce="report calls reason(); CI pattern on 'no Forge tool file covers' outside forge-tools")
d('where a finding is (location)',status='multi-same',owner_now=CO+'output.rs:36',owner_should='forge_core::output (Location); the SDK candidate location stays a wire shape converted once',
  kinds={C+'exec/files.rs:219':'copy',C+'exec/mod.rs:361':'owner',C+'exec/files.rs:184':'local','crates/forge-sdk/src/action.rs:429':'glue',C+'exec/keys.rs:214':'copy','crates/forge-extensions/src/support/mod.rs:226':'delegate',C+'functions/mod.rs:134':'copy'},
  enforce="Location built only by finding_at/Location::line|file; files.rs and keys.rs call finding_at")
d("whether a finding's path is in its rule's scope",status='multi-differ',owner_now='none',owner_should='forge_model::plan (one in_scope(rule, path))',
  kinds={C+'run/steps.rs:224':'copy',C+'run/plan.rs:93':'copy','crates/forge-model/src/plan.rs:270':'delegate'},
  diffs=[("rule active at the root only, file in member pkg (its own unit)",[C+"run/steps.rs:224 settle in_scope: in scope (at_path None -> is_none_or)",C+"run/plan.rs:93 files_in_scope: not given to the rule"]),
         ("an absolute path",[C+"run/steps.rs:224: in any unit's scope",C+"run/plan.rs:93: root unit only"])],
  enforce="settle and run plan call the plan's in_scope")
d('whether a name occurs as a whole word',status='multi-differ',owner_now='none',owner_should='forge_core::text (whole-word test, word characters a parameter), re-exported by forge_sdk',
  kinds={C+'exec/files/related.rs:44':'copy','crates/forge-extensions/src/support/text.rs:11':'copy','crates/forge-extensions/src/support/text.rs:20':'copy','crates/forge-extensions/src/support/text.rs:1':'glue','crates/forge-extensions/src/support/text.rs:6':'copy','crates/forge-ecosystems/src/lsp.rs:264':'copy','crates/forge-packs/src/load/items/catalogue.rs:18':'copy'},
  diffs=[("text '$foo', name 'foo'",[C+"exec/files/related.rs:44: a whole word","crates/forge-extensions/src/support/text.rs:20: not a whole word ('$' is a word character)","crates/forge-ecosystems/src/lsp.rs:264: depends on its dollar parameter"])],
  enforce="one fn; CI pattern on is_alphanumeric() || b == b'_' word tests")
d('whether a rule run counts as checked',status='multi-same',owner_now=C+'outcome.rs:114',owner_should='forge_check (RunResult.checked)',kinds={A+'check.rs:286':'copy',C+'run/finish.rs:78':'delegate'},
  enforce="forge-app reads RunResult.checked; RuleRun variants not matched outside forge-check (pub(crate) variants or #[non_exhaustive] plus accessor)")
d("whether a run's candidates are only in unchanged files",status='multi-same',owner_now='none',owner_should='forge_check::run (one only_elsewhere method on the candidates)',
  kinds={C+'run/finish.rs:167':'copy',C+'run/base.rs:56':'copy'},enforce="one method; both callers use it")
d('whether an accept entry holds a finding',status='multi-differ',owner_now='crates/forge-model/src/decisions.rs:181',owner_should='forge_model::decisions (holds, plus Accept::for_finding producing an entry holds accepts)',
  kinds={'crates/forge-model/src/decisions.rs:174':'delegate',A+'check.rs:412':'copy'},
  diffs=[("finding at app/[slug]/page.tsx",[A+"check.rs:412 suggestion: file: \"app/[slug]/page.tsx\" (an unescaped glob whose [slug] is a class)","crates/forge-model/src/decisions.rs:181 holds: that entry does not hold the finding"]),
         ("finding with a related location in another file",[A+"check.rs:412: names only the location's path","crates/forge-model/src/decisions.rs:181: needs every path to match"])],
  enforce="the suggestion is built by forge-model Accept::for_finding")
d('whether an id is within an item (subtree)',status='multi-differ',owner_now=CO+'ids.rs:253',owner_should='forge_core::ids (is_within with the / boundary)',
  kinds={A+'report/mod.rs:467':'copy',A+'report/mod.rs:387':'copy',A+'report/mod.rs:401':'copy',A+'pack/test.rs:42':'copy','crates/forge-packs/src/load/checks.rs:364':'copy'},
  diffs=[("setups python/ruff and python/ruff-include both declined; forge explain python/ruff",[A+"report/mod.rs:401: lists python/ruff-include's notes (starts_with, no '/' boundary)",CO+"ids.rs:253 and the other copies: python/ruff-include is not within python/ruff"])],
  enforce="ids compared only through is_within; CI pattern on starts_with(&format!(\"{}/\" and starts_with(item)")
d('whether status lists a pack as active',status='single',owner_now=T+'src/fixtures.rs:165',owner_should='forge_tests::fixtures',drop=['spec/02-packs.md:53','spec/03-conditions-and-facts.md:50'])
d('whether the capability selector is on here',status='multi-differ',owner_now='none',owner_should='forge_capabilities (one SelectorHere from config, consent and switch)',
  kinds={A+'report/sources/machine.rs:62':'copy',A+'hook/runtime/mod.rs:149':'copy',A+'apply/ask.rs:82':'copy'},
  diffs=[("an unreadable selector configuration",[A+"report/sources/machine.rs:62: status shows its error",A+"hook/runtime/mod.rs:149: Off(NoConsent)"])],
  enforce="forge-capabilities exposes SelectorHere::of(config, consent, switch); its parts are private")
d('whitespace collapsed',status='multi-same',owner_now='none',owner_should='forge_core::text',kinds={A+'hook/review.rs:60':'copy',C+'exec/files/sets.rs:146':'copy'},enforce="one helper; CI pattern on split_whitespace().collect::<Vec<_>>().join(\" \")")
d('why an enforcement is not in effect',status='multi-differ',owner_now='crates/forge-model/src/plan.rs:125',owner_should='forge_model::plan (one reason from the Enforcement and the ToolTable)',
  kinds={A+'report/sources/rules.rs:41':'copy',A+'report/sources/rules.rs:73':'copy',A+'pack/project.rs:75':'copy',A+'report/sources/rules.rs:86':'copy'},
  diffs=[("an unsatisfied audit whose tool spec has no audit text",[A+"report/sources/rules.rs:86: 'not active here'","crates/forge-tools AuditStatus::Unsatisfied: its own reason"])],
  enforce="report reads the reason from the plan; no text built from tool specs in report")
d('why an item is inactive (text)',status='multi-differ',owner_now='none',owner_should='forge_model::activation (Inactivity Display with the failing branch)',
  kinds={A+'pack/judge.rs:36':'copy',A+'report/sources/rules.rs:239':'copy',A+'report/sources/machine.rs:94':'copy',A+'report/sources/mod.rs:131':'copy'},
  diffs=[("Inactivity::PackInactive(p)",[A+"pack/judge.rs:36: 'its pack p is not active'",A+"report/sources/rules.rs:239: 'pack p is not active'",A+"report/sources/machine.rs:94: omitted"]),
         ("Inactivity::Condition",[A+"pack/judge.rs:36: 'its pack's condition holds in no unit' (wrong: the item's own when)",A+"report/sources/rules.rs:239 / machine.rs:94: the failing branch via because()"]),
         ("Inactivity::Replaced",[A+"pack/judge.rs:36: 'items replacing it cover every unit'",A+"report/sources/machine.rs:94: 'replaced by X, Y'"])],
  enforce="one Display on Inactivity; CI pattern on match ... Inactivity:: in forge-app")
d('{file} placeholder of files forms',status='multi-differ',owner_now='none',owner_should='forge_check::exec::files (one vars(f): {file} the repository path)',
  kinds={C+'exec/files/forbidden.rs:110':'copy',C+'exec/files/related.rs:167':'copy',C+'exec/files/immutable.rs:26':'copy',C+'exec/files/pair.rs:154':'copy',C+'exec/files/pair.rs:200':'copy'},
  diffs=[("rule placed in unit web, file web/a.ts",[C+"exec/files/immutable.rs:26: 'a.ts was modified'",C+"exec/files/forbidden.rs:110: 'web/a.ts ...'"])],
  enforce="one vars() in exec::files; forms do not insert 'file' themselves")
d('{name} template of a pack',status='single',owner_now='crates/forge-packs/src/model/values.rs:210',owner_should='forge_packs::model::values (Template, parsed parts at load)',kinds={CO+'template.rs:1':'delegate'})
# no-code concepts located by spec citations
d('additional context of selected capabilities',status='single',owner_now='crates/forge-capabilities/src/session.rs:118',owner_should='forge_capabilities::deliver',add=[('crates/forge-capabilities/src/session.rs:118','owner'),('crates/forge-capabilities/src/deliver.rs:1','owner')])
d('advice after an applied fix',status='single',owner_now=C+'exec/action/fix.rs:12',owner_should='forge_check::exec::action::fix',add=[(C+'exec/action/fix.rs:12','owner')])
d('apply next line',status='single',owner_now=A+'apply/mod.rs:133',owner_should='forge_app::apply',add=[(A+'apply/mod.rs:133','owner')])
d('cached binary that cannot start',status='single',owner_now='crates/forge-launcher/src/note.rs:36',owner_should='forge_launcher::note',add=[('crates/forge-launcher/src/note.rs:36','owner')])
d('cached binary with a wrong version',status='single',owner_now='crates/forge-launcher/src/note.rs:29',owner_should='forge_launcher::note',add=[('crates/forge-launcher/src/note.rs:29','owner')])
d('unreadable lock in the launcher',status='single',owner_now='crates/forge-launcher/src/note.rs:43',owner_should='forge_launcher::note',add=[('crates/forge-launcher/src/note.rs:43','owner'),('crates/forge-launcher/src/pin.rs:18','owner')])
d('display of a deferred condition',status='single',owner_now=A+'report/sources/rules.rs:164',owner_should='forge_app::report::sources::rules',add=[(A+'report/sources/rules.rs:164','owner'),(A+'report/mod.rs:107','glue')])
d('full reason tree of an item',status='single',owner_now=A+'status.rs:130',owner_should='forge_app::status (explain)',add=[(A+'status.rs:130','owner'),(A+'report/sources/mod.rs:47','local')])
d('held finding dropped',status='single',owner_now=C+'settle.rs:57',owner_should='forge_check::settle',add=[(C+'settle.rs:57','owner'),('crates/forge-model/src/decisions.rs:174','delegate')])
d('order of catalogues in additional context',status='single',owner_now=A+'hook/decide/post.rs:169',owner_should='forge_app::hook::decide::post',add=[(A+'hook/decide/post.rs:169','owner')])
d('pack test report',status='single',owner_now=A+'pack/test.rs:107',owner_should='forge_app::pack::test',add=[(A+'pack/test.rs:107','owner')])
d('ratchet finding message and location',status='single',owner_now=C+'exec/pattern.rs:205',owner_should='forge_check::exec::pattern',add=[(C+'exec/pattern.rs:205','owner')])
d('recommended setup states',status='single',owner_now=A+'report/sources/mod.rs:266',owner_should='forge_app::report::sources',add=[(A+'report/sources/mod.rs:266','owner'),(A+'report/mod.rs:275','glue')],note="same code as 'progress states' (11.45)")
d('rules that did not run',status='single',owner_now=A+'check.rs:286',owner_should='forge_check (RunResult.checked)',add=[(A+'check.rs:286','owner')])
d('skipped rule run',status='single',owner_now=C+'outcome.rs:103',owner_should='forge_check::outcome',add=[(C+'outcome.rs:103','owner')])
d('text of a keys finding',status='single',owner_now=C+'exec/keys.rs:230',owner_should='forge_check::exec::keys',add=[(C+'exec/keys.rs:230','owner')])
d('whether a norm holds',status='single',owner_now='crates/forge-model/src/plan.rs:296',owner_should='forge_model::plan (PlannedNorm.placement)',add=[('crates/forge-model/src/plan.rs:296','owner')])
d('notes kept from the agent',status='single',owner_now=CO+'output.rs:273',owner_should='forge_core::output (Note never converts to agent text)',add=[(CO+'output.rs:273','owner')],
  enforce="Note has no Display used by hook responses; host renders only Findings and capability/catalogue texts to the agent")
d('channels findings reach the agent',status='no-owner',owner_now='none',owner_should='forge_app::host (hook responses are the only channel)',note="definitional spec item 11.4; no single function decides it",enforce="INV7: Claude Code's hook JSON is written only in host")
d('internals kept out of agent text',status='no-owner',owner_now='none',owner_should='forge_app::host (one check of agent text before it is written)',note="principle 01.25/09.54/11.3; enforced by wording at each site, no function owns it",enforce="a test over every agent-text constant, or a host-side guard refusing rule ids in agent text")
d('description of a rule',status='single',owner_now='crates/forge-packs/src/model/items.rs:636',owner_should='forge_packs::model::items (Rule.description)',add=[('crates/forge-packs/src/model/items.rs:636','owner')])
d('location line of tool output',status='multi-differ',owner_now='crates/forge-tools/src/read/diagnostics.rs:13',owner_should='forge_tools::read::diagnostics (the 06.80 location form)',
  add=[('crates/forge-tools/src/read/diagnostics.rs:13','owner'),(C+'exec/shell.rs:107','copy')],
  diffs=[("tool output line 'Makefile:3: missing tab'",[C+"exec/shell.rs:107 location_line: path Makefile, line 3","crates/forge-tools/src/read/diagnostics.rs:13 location_form: no match (the path needs name.ext)"]),
         ("tool output line 'my dir/a.py:3: x'",[C+"exec/shell.rs:107: path 'my dir/a.py'","crates/forge-tools/src/read/diagnostics.rs:13: no match (no spaces)"])],
  enforce="shell output read through forge-tools' reader; one location regex")
d("message of a migration's squawk hits",status='single',owner_now='crates/forge-extensions/src/python/alembic/squawk.rs:54',owner_should='forge_extensions::python::alembic::squawk',add=[('crates/forge-extensions/src/python/alembic/squawk.rs:54','owner')])
d('report line fields',status='single',owner_now=A+'report/mod.rs:42',owner_should='forge_app::report',add=[(A+'report/mod.rs:42','owner')])
d('advice texts of test-edits',status='single',owner_now=C+'functions/tests.rs:226',owner_should='pack data (the test-edits function\'s texts in the pack)',add=[(C+'functions/tests.rs:226','owner')])
d("audit's files in the working tree",status='single',owner_now=A+'audit.rs:226',owner_should='forge_check::scratch (audit files in the run scratch)',add=[(A+'audit.rs:226','owner')])
d('load issue as text',status='multi-same',owner_now='crates/forge-packs/src/issues.rs:73',owner_should='forge_packs::issues (Issue Display, 02.52)',
  add=[('crates/forge-model/src/error.rs:21','copy'),(A+'project.rs:203','delegate'),(A+'hook/runtime/planning.rs:93','delegate')],
  enforce="DecisionError::PersonalSetup carries an Issue (file, pointer, message) rendered by Issue's Display; CI pattern on 'forge.yaml: /' literals")
d('notes of a report',status='multi-differ',owner_now=T+'src/run.rs:314',owner_should='forge_tests::report (note_texts)',kinds={T+'src/run.rs:314':'owner'},add=[(T+'src/report.rs:10','copy')],
  diffs=[("a run whose report has notes [NotEnforced 'a', MissingTool 'b']",[T+"tests/forge/s04_rules/rules.rs:47 notes_text: 'a' and 'b' joined (every kind)",T+"src/report.rs:10 note_texts(run, kind): only the notes of kind"])],
  enforce="tests read notes through report::note_texts only")
d('whole days of a cooldown in a message',status='multi-differ',owner_now='none',owner_should='forge_extensions::supply_chain::new_deps (one rounding of whole days)',
  kinds={'crates/forge-extensions/src/supply_chain/new_deps/mod.rs:189':'copy','crates/forge-extensions/src/supply_chain/new_deps/mod.rs:199':'copy'},
  add=[('crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:193','delegate'),('crates/forge-extensions/src/supply_chain/new_deps/npm.rs:171','delegate')],
  diffs=[("a cooldown of 2.5 days (216000 s)",["crates/forge-extensions/src/supply_chain/new_deps/mod.rs:189 days_half_even (PyPI message): 2 days","crates/forge-extensions/src/supply_chain/new_deps/mod.rs:199 days_half_up (npm message): 3 days"])],
  enforce="one days() fn used by both messages")
d('words of a network policy',status='single',owner_now='crates/forge-tools/src/provision.rs:723',owner_should='none (dead: delete)',enforce="delete the dead function (DR16)")
