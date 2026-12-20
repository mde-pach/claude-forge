import csv, json, sys

ROOT = "/private/tmp/claude-503/s/086674814698/scratchpad/inv"
T = "crates/forge-tests/tests/forge/"
P = T + "s04_rules/policies"
R = T + "s04_rules/rules"
S = T + "s05_norms_capabilities_setups"
H = "crates/forge-tests/src/"

READY = H + "fixtures.rs:368"
TH = "test-harness"
TS = "tests"

# id -> (concept, family, kind, same_as, rules, note)
E = {}
def e(i, concept, family=TS, kind="test", same=(), rules=(), note=""):
    E[i] = (concept, family, kind, list(same), list(rules), note)

# ---- policies.rs
e(4571, "guard policy item of a test (one guard entry, description, tests)", TH, "local",
  [H + "fixtures.rs:112"], [],
  "generalises fixtures::deny_policy; its tests are fixed to match 'deploy prod' whatever `command` is, so the release/prisma/git-push/shipit/curl/any guards built with it carry false cases")
e(4572, "deploy-deny guard policy of the parsing tests", TH, "local", [P + ".rs:17"], [], "delegates to guard(); deploy text repeated in file.rs s04_88/s04_91 inline")
e(4573, "decider guard policy item of a test", TH, "local", [P + ".rs:17"], [],
  "tests fixed to match 'npx cowsay': false case when used with package-add (guards.rs s04_113, s04_113_b)")
e(4574, "behaviour policy item of a test", TH, "local", [P + "/behaviours.rs:121", P + "/behaviours.rs:158", P + "/behaviours.rs:271"], [],
  "its description string is re-written inline 3 times where a test needs other `tests` instead of a parameter")
e(4575, "parsed JSON file of the project", TH, "copy", [H + "fixtures.rs:384", H + "fixtures.rs:390"], [],
  "copy of fixtures::json_at; differs: an absent file is Null instead of a panic")
e(4576, "this machine's OS as policies name it", TH, "copy", ["crates/forge-app/src/pipeline.rs:108"], [],
  "re-derives product this_os from std::env::consts::OS; differs on an OS other than linux/macos (product: Linux; test: the raw name)")
e(4577, "strings of a JSON array", TH, "copy", [H + "fixtures.rs:402"], [],
  "copy of fixtures::strings_at (dotted path form); same filter_map/unwrap_or_default body")

# ---- behaviours.rs
e(4578, "committed applied project holding one behaviour policy", TH, "copy", [READY, P + "/guards.rs:13", P + "/guards.rs:22"], [],
  "variant of fixtures::ready (app.txt instead of README.txt, apply output not committed); third copy of this shape in the policies tests")
e(4579, "counted call kind of `make` for a behaviour", TH, "local")
e(4580, "sandbox policy item of a test", TH, "local", [], [], "no tests field: sandbox-only policies need none (04.125)")
e(4581, "04.116 no bundled pack sets sandbox `enabled`", note="reads the file with read_to_string().unwrap_or_default(): an absent settings.local.json passes vacuously; only checks the text \"enabled\", not settings.json")
e(4582, "04.116 sandbox entries merge lists, deeper pack wins, os filter, same-depth conflict refused", note="two projects in one test; assert_refused_at given path without pack prefix")
e(4583, "04.118 a behaviour counts per agent and a call counts for its first kind")
e(4584, "04.119 the call reaching a limit or the total is decided and counts restart")
e(4585, "04.120 a reset call or a gap restarts the counts", note="re-writes behaviour_policy's description inline to change `tests`")
e(4586, "04.121 without count a behaviour decides every matching call; count or decides required")
e(4587, "04.122 after deciding a behaviour is quiet (session and seconds)", note="re-writes behaviour_policy's description inline to change `tests`")
e(4588, "04.123 call matcher files hold when the call names a matching file")
e(4589, "04.124 a call matching no kind changes nothing")
e(4590, "04.125 tests required except for sandbox-only policies")
e(4591, "04.126 permission, guard and behaviour cases judged each their way", rules=["SIZE"],
  note="64 lines, five inline policies; re-writes behaviour_policy description; permission pack-test overlaps s04_94")

# ---- file.rs
e(4592, "04.87 a policy holds a decision kind or a behaviour alone", note="first part only checks explain succeeds")
e(4593, "04.88 a policy is active where its pack and when hold and is decided as a rule", note="same Project/pack/commit/apply/session setup written three times")
e(4594, "04.90 deny wins over ask; reason is the first policy in id order")
e(4595, "04.91 reason is the entry reason else description with decider detail", same=[P + "/guards.rs:268"],
  note="third part (pre-turn-changes discard of a.txt) pins the same behaviour as s04_115 with the same policy JSON")
e(4596, "04.92 review needs an ask and goes to the reviewer")
e(4597, "04.93 os notes of this machine are said by apply and status")

# ---- guards.rs
e(4598, "committed applied project holding the deploy guard", TH, "copy", [READY, P + "/behaviours.rs:10"], [], "variant of fixtures::ready")
e(4599, "committed applied project holding an ephemeral-exec ask policy", TH, "copy", [READY, P + "/behaviours.rs:10"], [], "variant of fixtures::ready with extra files")
e(4600, "04.98 the guard matches parsed simple commands, never raw text")
e(4601, "04.99 the guard follows what runs")
e(4602, "04.100 command positions follow the command models", note="guard() fixture gives this prisma guard a 'deploy prod' match case")
e(4603, "04.101 cd moves the directory of later commands")
e(4604, "04.102 each simple command is read through its model else the shell grammar")
e(4605, "04.103 the longest sub selects and versioned names match")
e(4606, "04.104 value options take the next word")
e(4607, "04.105 run makes a command position and exec fetches unless installed")
e(4608, "04.106 scripts, stdin and arguments a command interprets are parsed")
e(4609, "04.107 an interpreter given no program reads it from stdin")
e(4610, "04.108 a line with a syntax error is still judged")
e(4611, "04.109 a guard with command and decider decides the matched commands only; neither refused")
e(4612, "04.110 an empty matcher holds for any command")
e(4613, "04.112 ephemeral-exec finds launchers that would fetch")
e(4614, "04.113 package-add finds installs naming a package", note="decider_policy gives package-add an 'npx cowsay' match case (false)")
e(4615, "04.113 package-add judges an edit adding a package to a manifest")
e(4616, "04.114 package-manager finds packages put in around the manager; fact rules refused")
e(4617, "04.115 pre-turn-changes finds discards of the person's work", same=[P + "/file.rs:87"], note="same discard policy and assertion as s04_91's third part")

# ---- permissions.rs
e(4618, "04.94 a settings permission is a settings entry judged by command position", same=[P + "/behaviours.rs:239"])
e(4619, "04.95 a hook permission gives its reason on file tools only; bash hook and settings reason refused")
e(4620, "04.96 a hook permission matches as Claude Code reads the rule", note="one call; the forms are pinned in crates/forge-guard/tests/guard.rs (INV8)")
e(4621, "04.97 a tool server's reads and edits are matched on their paths")

# ---- rules.rs
e(4622, "rule item of a test with one enforcement and a match case", TH, "local", [H + "gg.rs:147", H + "fixtures.rs:76"], [],
  "one of several rule builders (gg::shell_rule, grep_rule_in, files_rule, keys_rule, grep_entry_rule) each re-writing description/enforce/tests")
e(4623, "run enforcement of phase lint whose whole action is a shell command", TH, "local", [H + "gg.rs:147"], [], "gg::shell_rule embeds the same run JSON")
e(4624, "shell command reporting each line holding a word as located lines", TH, "local")
e(4625, "commit of the base of a commit check", TH, "delegate", [H + "project.rs:363"], [], "one-line alias of Project::commit(\"base\")")
e(4626, "texts of a run report's notes", TH, "copy", [H + "report.rs:10"], [], "copy of report::note_texts without the kind filter, joined by newlines")

# ---- file_scope.rs
e(4627, "04.1 rule id is pack and stem; id fields refused")
e(4628, "04.2 description is one line and the finding text")
e(4629, "04.5 without scope every file of the unit is judged")
e(4630, "04.6 scope language judges only that language; unknown refused")
e(4631, "04.7 scope globs per unit with exclusions and roles")
e(4632, "04.8 an anchored glob matches from the root and never outside")
e(4633, "04.9 scratch files judged only with scope scratch")
e(4634, "04.132 an unformatted scope leaves out the files a formatter judges")
e(4635, "04.10 a finding out of scope is dropped")
e(4636, "04.11 a rule is active where its pack is and its when holds")
e(4637, "pack declaring the machine fact acme.mode with a rule needing it", TH, "copy", [H + "fixtures.rs:30"], [],
  "re-declares fixtures::facts_pack's acme.mode fact and ACME_MODE signal verbatim (description differs) instead of adding facts_pack")
e(4638, "04.12 a machine-fact when is judged when the rule runs; unmet note")
e(4639, "04.14 the default severity is error")
e(4640, "04.15 an advice rule gives only advice")
e(4641, "04.16 advice-in-turn is advice in the turn and an error elsewhere", same=[R + "/file_scope.rs:241"], note="second half re-pins s04_14 (error in the full report)")
e(4642, "04.17 advice reads with the advice prefix; advice description linted")
e(4643, "04.18 the hint is read once after the findings")

# ---- files_run.rs
e(4644, "rule item of a test with one files enforcement and a fixture case", TH, "local", [T + "s08_runs.rs:63", R + ".rs:18"], [], "same name as s08_runs::files_rule with another contract (run files action)")
e(4645, "rule running one shell command as its whole action", TH, "copy", [H + "gg.rs:147"], [],
  "same name and concept as gg::shell_rule; differs: unscoped, phase fixed to lint, match case src/a.txt instead of a.txt BROKEN")
e(4646, "04.57 compare says what counts as a change")
e(4647, "04.58 a pair needs a changed file in each set")
e(4648, "04.59 a companion is the first existing one holding the line", note="sorts finding_messages inline (sorted_messages copy)")
e(4649, "04.60 report once gives one finding for all")
e(4650, "04.61 immutable reports modified and deleted base files", note="sorts finding_messages inline (sorted_messages copy)")
e(4651, "04.62 forbidden reports each changed file of the set")
e(4652, "04.63 related files name what a file declares")
e(4653, "04.64 data placeholders read the entry the fact names")
e(4654, "04.66 a forbidden path is placed once under its directory")
e(4655, "04.67 a run enforcement has a phase and a whole action")
e(4656, "04.70 a tool operation is read by the tool's reader")
e(4657, "04.73 a shell runs from the unit with quoted placeholders")
e(4658, "04.74 shell output is read as located lines")
e(4659, "04.130 shell exit statuses (1 finding, 77 skip note, other failure note)", note="filters notes by kind by hand instead of report::assert_one_note/note_texts")
e(4660, "04.76 when_changed makes a run due; timeout bounded", note="bound pinned by literals 0 and 601")
e(4661, "04.77 base branch refuses fixes")
e(4662, "04.129 files_via maps files through related data")
e(4663, "04.131 a rule keeps its own state directory")

# ---- fix_tests.rs
e(4664, "fixable MARK rule with a given fix", TH, "local")
e(4665, "04.78 a fix without check applies before the rules run")
e(4666, "04.80 applied advice after a fix", note="name says nothing of the behaviour (NAME); same project setup as s04_78")
e(4667, "04.83 a fixture case commits head then writes the change", same=[R + "/fix_tests.rs:89"])
e(4668, "04.83 a fails case passes when the failure says what it expects")
e(4669, "04.84 a case passes by its expectation")
e(4670, "04.84 a case project adds only the packs its rule needs")
e(4671, "04.86 status says why an enforcement is not in effect", same=[R + "/tool_keys.rs:27"], note="reads status_entry(..)[\"enforcements\"][0] inline, as first_enforced does")

# ---- patterns.rs
e(4672, "ast-grep print rule of a test", TH, "local")
e(4673, "grep rule item over txt files with a given grep entry", TH, "local", [H + "fixtures.rs:87"], [], "fixtures::grep_rule_at builds the same rule for a plain pattern")
e(4674, "sorted messages of a rule's findings", TH, "copy", [H + "run.rs:385", H + "run.rs:394", R + "/files_run.rs:87", R + "/files_run.rs:125"], [],
  "Run::finding_paths sorts paths but finding_messages does not; this sorter is local while files_run sorts inline twice")
e(4675, "04.23 forbid reports each match at its first line")
e(4676, "04.24 a ratchet counts matches over the change")
e(4677, "04.25 a ratchet finding names both counts and the files that moved")
e(4678, "04.26 an ast-grep ignore comment suppresses its match")
e(4679, "04.28 where without the type service is skipped with a note")
e(4680, "04.30 grep matches each line with patterns and ignore_case")
e(4681, "04.31 grep never reads a binary file")
e(4682, "04.32 grep skips prose files unless it says prose")
e(4683, "04.33 a table renders each selected record escaped; table with records refused")
e(4684, "04.34 rows select records by field")
e(4685, "04.35 says gives the message with groups once per distinct message")
e(4686, "04.36 unless drops a match by its group")
e(4687, "pack with a record syntax and a script grep rule", TH, "local")
e(4688, "04.38 records read logical records")
e(4689, "04.39 records keep keys after a record of the stage")
e(4690, "04.40 records report installs as the guard reads them")
e(4691, "04.42 a stand-in applies only where the tool enforcement is not in effect", same=[R + "/tool_keys.rs:9"], note="inline ruff S307 rule duplicates tool_keys::ruff_rule (same description)")

# ---- tool_keys.rs
e(4692, "ruff S307 rule item of a test", TH, "copy", [T + "s06_tools/support.rs:17", R + "/patterns.rs:336"], [],
  "copy of s06 support::ruff_rule; differs: unscoped (support's comment says an unscoped ruff rule counts as formatter of every file, 10.13)")
e(4693, "keys rule item of a test", TH, "local")
e(4694, "whether a rule's first enforcement is in effect", TH, "local", [R + "/fix_tests.rs:124"], [])
e(4695, "04.45 apply writes codes and settings into Forge's layer")
e(4696, "04.47 a tool enforcement is in effect where its tool is configured and not switched off")
e(4697, "04.48 diagnostics belong to the rule that runs the tool")
e(4698, "04.48 a tool rule run alone runs its tool")
e(4699, "04.49 keys assert values by format")
e(4700, "04.50 pick first asserts only the first place that holds")
e(4701, "04.51 comparisons pair each file with its base copy")
e(4702, "04.52 a config ratchet refuses loosening only")
e(4703, "04.53 a requirement the base already failed is not the change's")
e(4704, "04.54 a created file gets the setup edit before it is asserted")
e(4705, "04.55 key findings read at the key or the file")
e(4706, "04.128 presence checks are requirements and exclude op")

# ---- capabilities.rs
e(4708, "pack acme with the on-demand capability alpha", TH, "local")
e(4709, "project holding the alpha pack", TH, "local")
e(4710, "`claude-forge use <name>` as the agent runs it", TH, "copy", [S + "/migrations.rs:9", S + "/catalogues.rs:46"], [],
  "identical body to migrations::use_guide; catalogues::use_from adds a cwd; no harness helper")
e(4711, "assertion that use refuses a name with 05.59's message", TH, "local", [S + "/catalogues.rs:66"], [], "catalogues s05_94 re-writes the message inline; migrations asserts its prefix")
e(4712, "selector configuration pointing at an endpoint", TH, "delegate", [H + "selector.rs:185", H + "selector.rs:226"], [],
  "timeout 500 ms here vs 3000 in Selector::configure: two literals for one test timeout")
e(4713, "apply --user with consent and key options", TH, "copy", [H + "project.rs:433", H + "selector.rs:194"], [],
  "re-builds Project::apply_user and Selector::consent (consent flag + key env) with options instead of extending them")
e(4714, "status entry of a capability", TH, "copy", [H + "fixtures.rs:156", S + "/catalogues.rs:290"], [],
  "copy of fixtures::status_entry; differs: find_id (deep search) instead of report::entry")
e(4715, "recorded notes mentioning the selector", TH, "local", [H + "state.rs:190"], [], "filters by text contains \"selector\" rather than kind; consumes notes via take_notes")
e(4716, "applied project consenting to an unreachable selector with a key", TH, "local", [H + "selector.rs:209"], [], "parallel to Selector::project with an unreachable endpoint")
e(4717, "05.15 a capability is active where its pack and when hold and it is not off")
e(4718, "05.16 an active capability is in the shared record")
e(4719, "05.34 FORGE_CAPABILITIES=off makes no selector call", note="re-writes `session(); session_start(\"startup\")` (selection::started)")
e(4720, "05.36 without consent the selector is never asked")
e(4721, "05.37 apply --user shows the disclosure and consents only when told")
e(4722, "05.38 a changed disclosure asks for consent again")
e(4723, "05.39 the key is read from the variable and replaced by a later one")
e(4724, "05.40 consent and key are private files of the state root")
e(4725, "05.41 the key never appears in logs, notes or the record")
e(4726, "05.42 hooks never read the key from the session environment")
e(4727, "05.43 an unreachable selector selects nothing and leaves one machine note")
e(4728, "05.46 a selector failure never reaches the agent nor delays the hook", same=[S + "/capabilities.rs:367"], note="prompt.no_opinion() on unreachable_selector also pinned by s05_61; 10 s literal bound")
e(4729, "05.47 a selector configuration file replaces the shipped one")
e(4730, "05.49 status lists each active capability with its delivery")
e(4731, "05.57 use prints the capability text and nothing else", same=[S + "/capabilities.rs:92"])
e(4732, "05.58 use writes nothing and finds the project from the working directory")
e(4733, "05.59 use refuses a name that is not available here")
e(4734, "05.60 a Bash call running use logs a load", note="parses the capability log's tab columns inline; selector::decisions is the harness reader of that file")
e(4735, "05.61 capabilities never block, ask or fail a hook", same=[S + "/capabilities.rs:275"])
e(4736, "05.65 two capabilities with one statement fail the duplicate-relevant lint")

# ---- catalogues.rs
e(4737, "catalogue item of shared.py functions with a reach", TH, "local")
e(4738, "python source defining functions returning 1", TH, "local")
e(4739, "project with helper files at several depths", TH, "local")
e(4740, "`claude-forge use <args>` from a directory as the agent runs it", TH, "copy", [S + "/capabilities.rs:38", S + "/migrations.rs:9"], [], "adds cwd to the same command")
e(4741, "entry lines a catalogue's use prints from a directory", TH, "local")
e(4742, "05.94 a catalogue is active where its pack and when hold and it is not off")
e(4743, "05.95 an entry is a named match once")
e(4744, "05.96 a catalogue that cannot read entries is refused", note="runs `forge pack validate` by hand and joins stdout+stderr instead of pack_validate/assert_refused_saying/Run::output")
e(4745, "05.97 entries are listed nearest first")
e(4746, "05.98 inherited lists only the directory and those above")
e(4747, "05.99 use prints the description and the entries in reach of a path")
e(4748, "05.100 names and capabilities first; same name in one pack refused", note="hand-rolled validate run and stdout+stderr join")
e(4749, "applied session-ready project with the shared catalogue", TH, "delegate", [READY], [])
e(4750, "end of a turn (Stop and the continuing Stop)", TH, "local", [H + "session.rs:210", H + "session.rs:215"], [])
e(4751, "text 05.101 gives for an edit adding names", TH, "local", ["crates/forge-app/src/catalogue.rs:137"], [], "test-side expectation of product given_text")
e(4752, "05.101 an edit that adds an entry gives the entries in reach", note="40-line cap and 45 helpers pinned by literals")
e(4753, "05.102 a catalogue is given once per turn")
e(4754, "05.103 catalogues follow in id order")
e(4755, "05.104 a catalogue that cannot be read leaves a note")
e(4756, "05.105 status lists each active catalogue", note="find_id inline, as capability_status does")
e(4757, "05.106 a catalogue's cases list its entries", note="second half: any non-zero validate exit passes, the reason (no tests) is not checked")

# ---- migrations.rs
e(4758, "`claude-forge use <name>` as the agent runs it", TH, "copy", [S + "/capabilities.rs:38"], [], "identical body to capabilities::use_cap")
e(4759, "package.json text with devDependencies", TH, "local")
e(4760, "gg tool with an npm package", TH, "local", [H + "gg.rs:53"], [])
e(4761, "05.107 a tool's preferred tool is named where the project uses the old one", same=[S + "/migrations.rs:466"])
e(4762, "05.107 a release before the last range is pointed to the last one")
e(4763, "05.107 a pack's migration holds where its condition does")
e(4764, "05.107 an eslint 8 project is pointed to the current eslint; flat-config rules step aside")
e(4765, "05.107 a mypy project type-checks with its mypy and is pointed to ty")
e(4766, "05.107 a declared range is on an old release only where it allows nothing newer")
e(4767, "05.107 the language range is read as a whole like any dependency")
e(4768, "05.107 a prisma rc of the next major gets no prisma 7 norm; prisma 6 gets the move")
e(4769, "05.107 a react 18 project gets the version-neutral items and the upgrade to 19")
e(4770, "05.107 a pip-tools project adds dependencies to its .in file and compiles")
e(4771, "05.107 bundled packs hold for older releases and give their move", rules=["SIZE"],
  note="161 lines; two tables of ~65 bundled migrations pinned by URL fragments: pack data pinned in the behaviour suite")
e(4772, "05.107 a move keyed on a detected fact or a file line reaches only the projects that have it")
e(4773, "05.107 status lists each move open or declined", same=[S + "/migrations.rs:25"], note="re-builds the old->gg preferred project of s05_107_a")

# ---- norms.rs
e(4774, "shape of a unit-set norms file name", TH, "copy", ["crates/forge-apply/src/desired/norms.rs:47", "crates/forge-apply/src/desired/norms.rs:101"], [], "re-states product Written::texts_of's is_file_of (stem + 8 hex digits, SET_HASH) as a test oracle")
e(4775, "project with units svc and web holding a pack", TH, "local")
e(4776, "pack with a packaging role over root manifests", TH, "local")
e(4777, "added context of a write's PostToolUse and PostToolBatch", TH, "copy", [H + "session.rs:437"], [],
  "copy of session::contexts over a Cycle's post+batch (could be a Cycle method)")
e(4778, "05.1 a norm without when holds wherever its pack is active")
e(4779, "05.2 a norm with when holds only where its condition holds")
e(4780, "05.2 a norm naming a rule holds while the rule binds the project")
e(4781, "05.3 one norms file per pack and unit set")
e(4782, "05.4 a norms file holds its norms in order one blank line apart")
e(4783, "05.5 a norm already written by an earlier pack is left out")
e(4784, "05.6 a norms file without the root unit starts with paths frontmatter")
e(4785, "05.7 the first norms file without frontmatter starts with the defaults line")
e(4786, "05.8 machines with the same committed files write identical norms files")
e(4787, "05.9 a norms file no longer wanted is deleted by the next apply")
e(4788, "05.10 the user level writes no norms file", note="lists ~/.claude/rules by hand; the parent module's norms_files does the same for the project")
e(4789, "05.11 a pack that became active in the session tells its norms once")
e(4790, "05.12 norms that stopped holding are retracted once")
e(4791, "05.13 retractions come before newly active packs")
e(4792, "05.14 no hook writes a norms file")

# ---- selection.rs
e(4793, "inject capability bread of the selection tests", TH, "local")
e(4794, "on-demand capability orbit of the selection tests", TH, "local")
e(4795, "pack acme with bread and orbit", TH, "local")
e(4796, "loopback selector scripted for bread and Jupiter", TH, "local")
e(4797, "started session (SessionStart startup)", TH, "local", [S + "/capabilities.rs:132", S + "/norms.rs:210"], [],
  "11 other s05 tests write `p.session(); s.session_start(\"startup\")` inline")
e(4798, "capability-log decisions of one session", TH, "delegate", [H + "selector.rs:242"])
e(4799, "last decision of a capability", TH, "local")
e(4800, "value of a decision's statement", TH, "local")
e(4801, "added context of a dispatched PostToolUse", TH, "delegate", [H + "session.rs:437", H + "session.rs:372"])
e(4802, "applied project consenting to a recording loopback selector", TH, "delegate", [H + "selector.rs:209"])
e(4803, "transcript record of a user text", TH, "local", [], [], "only transcript record builders of the suite; Claude Code's transcript shape known here and in forge-app host")
e(4804, "transcript record of an assistant text", TH, "local")
e(4805, "transcript record of a tool use", TH, "local")
e(4806, "transcript record of a tool result", TH, "local")
e(4807, "05.19 a capability is selected when a statement reaches its threshold", note="pins the default threshold 0.7 as a literal (forge-capabilities select.rs DEFAULT_THRESHOLD)")
e(4808, "05.20 a statement left out or out of range does not hold")
e(4809, "05.21 a prompt requests with the prompt")
e(4810, "05.22 Claude Code's own messages are not triggers")
e(4811, "05.23 TaskCreated keeps its text and asks nothing")
e(4812, "05.24 task started requests with its text or the kept one, once per task")
e(4813, "05.25 todo started requests once per item; several items in one request")
e(4814, "05.26 plan approved requests with the plan")
e(4815, "05.27 subagent started requests with its task and gives to the caller")
e(4816, "05.28 command failed requests with the description, never the output")
e(4817, "05.29 the digest: request, last answer, newest 30 calls, each cut")
e(4818, "05.30 a call's target is its path or program and subcommand, never more")
e(4819, "05.31 on a first prompt the digest is the request alone")
e(4820, "05.32 subagent, meta and summary records are not read")
e(4821, "05.35 one call carries the digest and every candidate's statements")
e(4822, "05.33 with no candidate left the selector is not asked")
e(4823, "05.44 a refused key selects nothing and leaves one config note")
e(4824, "05.45 an answer that does not parse leaves one forge-failure note")
e(4825, "05.48 each decision is one capability log line", note="re-parses the log's tab fields by hand beside selector::decisions (second reader of the same file in tests)")
e(4826, "05.50 injected texts in pack order then the on-demand lines")
e(4827, "05.51 an on-demand line names the command")
e(4828, "05.52 a capability yielding to one selected is not given but logged selected")
e(4829, "05.53 a capability is given at most once per session")
e(4830, "05.54 after a compaction the turn's capabilities are given again")
e(4831, "05.55 injected texts over 8000 characters become on-demand lines with a note")
e(4832, "05.56 an on-demand line that does not fit is left out, named, and not given")

# ---- setups.rs
e(4833, "pack acme with the ignore-build setup", TH, "local")
e(4834, "committed project holding the ignore pack", TH, "local")
e(4835, "setups section of status as text", TH, "copy", [H + "report.rs:50", S + "/setups.rs:722", T + "s06_tools/versions.rs:344"], [],
  "report::section_has does the contains check; s05_67_e and s06 versions.rs re-write status_json()[\"setups\"].to_string() inline")
e(4836, "committed uv-managed Python project with uv on PATH", TH, "local", [S + "/setups.rs:705"], [], "s05_67_e re-writes the same [tool.uv] pyproject inline")
e(4837, "executable of Forge's uv pin", TH, "copy", [H + "uv.rs:28"], [],
  "second way to get the uv pin: installs it through a throwaway forge check; uv::pinned_uv reads Forge's copy else downloads, and ignores the read-only tool cache installed_pin reads")
e(4838, "committed Python project configuring and declaring ruff", TH, "local", [S + "/setups.rs:520"], [], "s05_87_b re-writes the same pyproject inline")
e(4839, "05.66 setups are proposed only by apply")
e(4840, "05.67 a setup is open where it holds and shows only actions with something to do")
e(4841, "05.67 a setup holding at the root writes only in the units where it holds")
e(4842, "05.67 a setup for a tool configured above the unit is not open there", same=[S + "/setups.rs:678"], note="gg tool + gg-config setup pack copy-pasted in s05_67_f")
e(4843, "05.68 a personal rule counts as not active in a setup when")
e(4844, "05.69 setups run in order each on what earlier ones left")
e(4845, "05.71 --yes accepts every open setup without asking")
e(4846, "05.72 without a terminal or --yes an open setup writes nothing")
e(4847, "05.73 status lists open setups or says complete")
e(4848, "05.74 actions run in order each on the file as it is")
e(4849, "05.74 setups that edit one file each edit it as the one before left it", note="joins stdout+stderr by hand (Run::output)")
e(4850, "05.75 a failing action puts back every file of its setup")
e(4851, "05.76 files an accepted setup changed are to commit and never recorded")
e(4852, "05.77 a declined setup is not proposed while the decision stands")
e(4853, "05.78 what an accepted setup changed is the project's")
e(4854, "05.79 an accepted setup is proposed again only when it has something to do")
e(4855, "05.80 a setup that changes the facts makes apply plan again")
e(4856, "05.81 an edit adds only what the file lacks and keeps its formatting")
e(4857, "Python project whose setup adds ruff then sets a key", TH, "local")
e(4858, "05.82 a setup waits for undeclared packages and Forge installs none")
e(4859, "05.83 add a tool needs its package at the oldest driven release")
e(4860, "05.84 a setup that adds a package declares what it needs")
e(4861, "05.85 a template never overwrites an existing file")
e(4862, "05.86 an operation with creates has nothing to do when the file exists")
e(4863, "05.87 an include setup adds the include to the tool's config")
e(4864, "05.87 an include Forge cannot write is said once however many rounds apply takes", note="re-writes ruff_project's pyproject inline; joins stdout+stderr by hand")
e(4865, "05.89 remove takes out the include line and nothing else")
e(4866, "05.90 a declined include setup leaves the audit unsatisfied with a config note")
e(4867, "05.91 setups never run in hooks")
e(4868, "05.92 a yaml action adds a key to list items or the top level")
e(4869, "05.92 a yaml list item with nested lists and block text gets the key once")
e(4870, "05.93 an ignore action per role edits one file per role file")
e(4871, "05.93 generated files and Forge's own are marked generated by the first apply", note="pins bundled rule git/editorconfig and protobuf pattern")
e(4872, "05.67 a setup open in a unit and one under it is proposed in the top one first", same=[S + "/setups.rs:137"], note="copy-pasted gg pack of s05_67_d")
e(4873, "05.67 a setup's run atoms are judged on this machine", same=[S + "/setups.rs:34", H + "fixtures.rs:343"], note="re-writes uv_project's pyproject and python_shop's ty project inline; status sections read inline")
e(4874, "type-checker setup recommended from the most specific pack; declaring one closes them", note="named 05.83 but pins bundled python/django pack setups (05.83 only names django-stubs)")
e(4875, "setup extension reads which packs are active together (docker/compose testcontainers)", note="named 05.67 but pins the docker/compose pack's extension")
e(4876, "05.82 pytest's setup waits for its plugins then writes their settings")

rows = []
with open(ROOT + "/lists/t19.tsv") as f:
    r = csv.DictReader(f, delimiter="\t")
    for row in r:
        i = int(row["id"])
        if i not in E:
            print("MISSING", i, row["label"], file=sys.stderr)
            continue
        c, fam, k, same, rules, note = E[i]
        rows.append({"id": i, "label": row["label"], "file": row["file"], "line": int(row["line"]),
                     "concept": c, "family": fam, "kind": k, "same_as": same, "rules": rules, "note": note[:200]})

types = [
 ("REASON", P + "/behaviours.rs", 7, "expected reason prefix of the builds behaviour", "copy of behaviour_policy's description prefix"),
 ("DENIED", P + "/guards.rs", 9, "expected reason of the deploy guard", "copy of deploy_guard's description prefix"),
 ("FETCH", P + "/guards.rs", 10, "description of the ephemeral-exec policy", "same text inline in behaviours.rs s04_126"),
 ("SED_FIX", R + "/fix_tests.rs", 20, "shell fix replacing MARK by done", ""),
 ("UNREACHABLE", S + "/capabilities.rs", 19, "selector endpoint nothing listens on", ""),
 ("ALPHA_TEXT", S + "/capabilities.rs", 21, "text of capability acme/alpha", ""),
 ("DISCLOSURE", S + "/capabilities.rs", 23, "opening of the selector disclosure", "product owner crates/forge-capabilities/src/config.rs:109"),
 ("HELPERS_SAYS", S + "/catalogues.rs", 12, "description of the shared catalogue", ""),
 ("NORMS", S + "/migrations.rs", 7, "norms file of pack t", ""),
 ("BREAD_TEXT", S + "/selection.rs", 11, "text of capability bread", ""),
 ("BREAD_STATEMENT", S + "/selection.rs", 12, "relevant statement of bread", ""),
 ("ORBIT_STATEMENT", S + "/selection.rs", 13, "relevant statement of orbit", ""),
 ("ORBIT_LINE", S + "/selection.rs", 14, "expected on-demand line of orbit", "product format crates/forge-capabilities/src/deliver.rs:31"),
 ("BREAD_PROMPT", S + "/selection.rs", 16, "prompt selecting bread", ""),
 ("ORBIT_PROMPT", S + "/selection.rs", 17, "prompt selecting orbit", ""),
 ("NEUTRAL_PROMPT", S + "/selection.rs", 18, "prompt selecting nothing", ""),
 ("HEADING", S + "/selection.rs", 21, "on-demand heading", "copy of product ON_DEMAND_HEADING crates/forge-capabilities/src/deliver.rs:15 (spec text)"),
 ("HOLDS", S + "/selection.rs", 40, "a selector value at or above the default threshold", "s05_19 still writes the threshold 0.7 inline"),
 ("PASTRY", S + "/selection.rs", 135, "second statement of bread in s05_20", "same text inline in s05_48"),
 ("RYE_TEXT", S + "/selection.rs", 487, "text of capability rye", ""),
 ("ANY_TEXT", S + "/selection.rs", 518, "text of capability any-bread", ""),
 ("RUFF_INCLUDE", S + "/setups.rs", 70, "id of ruff's include setup", "bundled pack id pinned"),
 ("PYPROJECT", S + "/setups.rs", 427, "minimal pyproject of the add-ruff tests", ""),
]
for name, f, line, concept, note in types:
    same = []
    if name == "HEADING":
        same = ["crates/forge-capabilities/src/deliver.rs:15"]
    rows.append({"type": name, "file": f, "line": line, "concept": concept, "family": TH, "kind": "test",
                 "same_as": same, "note": note})

with open(ROOT + "/p1/t19.jsonl", "w") as out:
    for r in rows:
        out.write(json.dumps(r, ensure_ascii=False) + "\n")
print(len(rows))
