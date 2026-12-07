# R0: resolutions of the spec's open questions and conflicts

Decided by me (autonomous mandate), following PLAN.md and the owner's standing rules. Each line is binding for the
consistency pass and for the code. `NN.M` refer to the first draft's numbering.

## Cross-chapter conflicts (from spec-notes/01.md)

1. `forge.yaml` uses `decisions:` (not `enforce:`), `roles:` (not `files:`), pack settings keyed by pack id under
   `settings:` (each pack's `settings` is one shape). 02.58 and 03.43 follow 07.
2. Note kind `setup` is `config` everywhere (06, 05).
3. A server's home is `<cache>/servers/<tool>/home/` (12's layout wins over 06.678).
4. `forge test` is `forge pack test`; the agent-allowed command list is 11.31's.
5. "exits non-zero" is exit 1 (11.32) wherever 02 says it.

## Packs and facts (02, 03)

6. `tool_off` stays in `pack.yaml`: a pack's statement that a tool's codes are off where it is active (it names a
   tool, not a rule).
7. User-level packs: as 02 specifies (no rules, setups, roles, ecosystem, fact-using `when`).
8. Engine roles: none named by the engine. Roles carry **markers** (`prose: true`, `excluded: true`, …) declared in
   packs; the engine reads markers, never role names (04's approach; 03 updated). The list of markers is closed and in 03.
9. A bundled tool is overridden by a project pack's `tools/<tool>.yaml` (02.32).
10. A project rule under an inactive pack's directory is inactive; `forge status` says why (no warning).
11. `data/` merges every loaded pack's data (active or not), bundled then project; ecosystem code may need it before
    activation.
12. A setup's `when` is judged per unit, like every other item.
13. The host-pair rule (02.17) is global across the tree.

## Rules, policies, runs (04, 08)

14. `deprecated` is dropped; an unknown rule id in `forge.yaml` is reported (note kind `config`, exit 2 for commands that
    resolve decisions).
15. No shell helper library for pack scripts: values reach commands through placeholders; `pkg_deps`/`toml_get` uses
    become `keys` enforcements or pack extensions in R4.
16. pytest's testmon is a fact (`pytest.testmon`) in the pytest pack's ecosystem data; two `run` enforcements gated by it.
17. Scratch runs: lint only (no typecheck).
18. `commands/<cmd>.yaml`'s format is owned by 06; parsing and matching by 04.
19. Policy precedence: **deny wins over ask wins over allow**, whatever the order the policies are evaluated in
    (behaviours included). One precedence function.
20. Review (`--since`) drops advice (RunPolicy cell stands).
21. The full report restores rewrites and reports them as findings.

## Norms, capabilities, setups (05)

22. Delivery kinds: `inject` and `on-demand` only (no Claude Code skills written).
23. Capability tests run for real against the configured selector in the one test run (D5). Selector answers are
    cached on disk, keyed by the hash of the full request (digest, statements, selector configuration), under the
    cache root; a changed input makes a real call. This is a value with an owner, not a process-global cache.
24. Selector-based duplicate detection stays dropped; the `duplicate-relevant` lint remains.
25. Capabilities may be decided `personal` (delivered only in that person's sessions). Setups may not.
26. A declined include setup leaves the tool's audit unsatisfied; status says so with a `config` note naming the setup.
27. No separate `forge setup` command; apply proposes setups.
28. Apply does not provision a capability's `needs`; they are provisioned when used.
29. Norms files: one file per pack for the norms that hold in all of the pack's units; norms holding in a narrower
    unit set go to one file per distinct unit set (path frontmatter per file).

## Tools (06)

30. No cache root (no `HOME`, no `FORGE_HOME`): fatal at startup, exit 2, with a note; no `uvx` fallback.
31. `codes.renames`: entries `{code, since, earlier: [..]}`; no `until`, no `names`.
32. `FORGE_SERVERS=off` is the one switch for every server; env only (read at the root), no `forge.yaml` setting.
33. One supervision table (restart limit, idle timeout, retry) for every server kind.
34. The type service is per unit; its socket is `<cache>/types/<repo-id>-<unit>.sock` (12's layout lists it).
35. Tools that used a machine PATH copy list `[project, path]` explicitly (R4 decides per tool).
36. No per-package personal-layer hint.
37. Every supervised server is started by one hidden command: `forge serve <server>` (replaces `forge mcp`,
    `forge lsp`, `forge types serve|start`). `forge types` remains for type questions only.

## Session and apply (09, 10)

38. The include line is proposed as a setup and, once accepted, recorded as `included`: Forge owns that one line and
    `forge remove` removes it. Every other setup change is the project's after acceptance. PLAN §2's Setup row is
    amended accordingly.
39. Latency budgets (guard p99 etc.) leave the spec; they are benchmark targets in `design/benchmark.md`. Run budgets
    (45 s / 300 s / 1800 s) stay as policy.
40. PreToolUse non-Bash matcher: generated from the tool-kind table.
41. The user level writes no norms files.
42. `forge use`: behaviours move to 05, its CLI entry to 11.
43. The machine-wide reviewer definition is found by scanning records; no extra claims file.
44. `--settings-local`: only settings entries move to `settings.local.json`.
45. Hook-cache staleness inputs: the record, the whole of `forge.yaml` and the personal file, project packs and rules,
    packaging-role files.

## CLI and distribution (01, 11, 12)

46. `forge.yaml` has no `forge:` key (the record pins the version).
47. `forge self update` recognises the install through the install marker its installer writes
    (`<state>/install.toml`: method npm / pypi / script / cargo).
48. `forge internal <function>` stays, hidden: the one process entry for engine functions and pack extensions.

## After the consistency pass (R0-consistency.md §3)

49. The `setup-service` code kind is dropped (never used).
50. 03's sites table lists every condition site, including 06's (tool source `when`, substitutes, exposure) and the
    setup-action `when`.
51. The `rules` atom in 03 stays.
52. The selector configuration is a user configuration file: `<config>/selector.yaml`, where `<config>` is
    `$XDG_CONFIG_HOME/forge` or `~/.config/forge` (12's layout gains a config root); state keeps only consent and keys.
53. R14 applies to `packs` and `roles` in `forge.yaml` too: an unknown id exits 2.
54. `forge serve` goes through the version launcher like every other command.
55. A run's scratch directory is `<state>/<repo-id>/runs/<run-id>/`, removed when the run ends.
56. 09 references 11's environment table instead of repeating it.
57. Drift of a file where Forge owns only some keys is reported per key: the file, the owned key and its recorded vs
    actual value.

## From the launcher (R1)

58. `forge self …` is never launched by a pin (it manages the install itself).
59. `--user` commands and user-level hooks run the installed Forge, never a project's pin.
60. Outside a project the launcher runs the installed Forge; 09's "outside a project" note is emitted by that Forge.
61. Only `forge apply` and the session start download a pinned release; other commands use it if cached, else run the
    installed Forge with a note.
62. MSRV is 1.89 workspace-wide. `current_exe` joins the World (Env snapshot) — to do when forge-cli is built.

## From the pack migration (R4 groundwork)

63. Ids are per kind: a tool and a command model may share an id (02.33 amended).
64. The `files` atom takes `in: unit | project` (where its globs are matched: the unit being judged, or the repository
    root). A directory prefix is written in the glob itself.
65. A `tool` enforcement takes `options: {<code>: <value>}` for codes that have options (eslint, oxlint, biome); no
    `config.on`.
66. `serve.types` names its type-service code: `serve: {types: {code: <name>}}`.
67. Data tables are maps (key → entry) everywhere; 04.33 reads a map. Merging maps is the one data merge.
68. `files_via` may name a data key: `files_via: {data: <key>}`; `files_via: tool` means the tool selects its own
    files (jest/vitest `test-changed`), allowed only for `run` enforcements whose tool declares it.
69. Shell enforcements: exit 0 pass, 1 findings, 77 skip (with a reason on stdout); placeholders `{state_dir}` (the
    rule's own state directory) and `{setting.<key>}` (the pack's settings).
70. `keys` enforcements take `present: required | forbidden` for a presence check.
71. A `yaml` setup action may set a top-level key (path `/key`); `ignore.per` takes `file:` (where the ignore file goes).
72. 03 defines the data sections the engine reads: `locks`, `comments`, `config-formats`, `hook-managers`.
73. Role marker `formatter_config` is added to the closed marker list.
74. `ini` actions accept `section: ''` (keys before any header); `ignore` `unless` is a list of regexes.

## From forge-packs (R2)

75. forge-packs' choices stand: ranks are unique within an ecosystem; a tool run's `manager` is a value of its
    ecosystem's manager fact; a guard may hold a command and a decider (the decider judges commands the guard
    matches); a dotted tool version `2.16` reads as `2.16.0`; a `run` without `timeout` gets 300 s (08's table states it).
76. A pack id and a rule/policy/capability/setup id that are equal strings are a load error (decisions keys stay
    unambiguous).
77. Regexes are Rust `regex` syntax (03 states it); POSIX classes are rewritten (`\s`).
78. Markers are only ever written `true`; absent means not marked.
79. `files_via: {data: <name>}` names a data file under `data/`; checked at load.
80. Where the spec leaves a format detail open (`files` enforcement form, rule case `code`, ast-grep `where`, grep
    `table`/`records`/`unless`, `keys.key` as a list), the forge-packs wire types are the decision and the spec is
    written from them.

## From forge-sdk (R3)

81. forge-sdk's choices for the setup-action response, `Base` kinds with a `rev`, and `ToolSlot` stand; the spec is
    written from them.
82. Docker-socket lookup is an SDK helper (both ecosystems and extensions use it); opening a Unix socket is allowed in
    that one helper.
83. Type-service code (`ty`, `typescript`) is pack code on the SDK; forge-services provides the language-server client
    through an SDK port.

## From forge-model (R2)

84. forge-model's choices stand: a nested package's own files are those outside its nested units; a project-owned
    replacement applies wherever the item it replaces applies; dep atoms match package names as globs (`@scope/*`);
    a library atom may appear inside a library's `when`.
85. Role globs are relative to the unit; `in: project` (as for the `files` atom) makes them relative to the repo root.
86. A `Finding` has one primary location and `related: [Location]` (07.31's multi-path findings). forge-core changes.
87. Refusing a setup decided `personal` is a decision check in forge-model (where decisions are applied).
88. Whether a tool is configured, type-service `needs`, and stand-in choice are forge-tools' answers; forge-model
    asks through a port.

## From forge-guard (R2)

89. Command models express nested commands and interpreters (no `find`/`sh` literals in the engine):
    `nested: {after: <arg>, until: [<arg>…]}` (e.g. find's `-exec … ;`) and `interprets: stdin | argument` (shells,
    interpreters reading a script). A literal piped into a model that `interprets: stdin` is parsed as a script.
90. Deciders are the closed built-in set; no pack deciders. The guard's one port is `Surroundings`.
91. 04.95 is fixed: Grep/Glob permissions live in permission policies; a behaviour policy holds a behaviour alone.
92. `Bash(<prefix>:*)` settings permissions match the command's leading words as parsed by the command model.
93. Two sandbox entries setting one key: the deeper pack wins; equal depth is a load error.
94. A behaviour with neither `count` nor `decides` is a load error.
95. `stdin.plus` is dropped.
96. `typescript/node/no-ts-node-command` and `typescript/jest/no-test-path-pattern-command` tests are fixed in
    migrate.py (commands, not package.json contents).

## From forge-tools (R4 layer)

97. Undeclared operation placeholders (06.38) are a load error in forge-packs; the 16 tool files declare their params
    (fixed in migrate.py).
98. A tool whose codes rules can switch on declares where codes go (`audit.effective.at`, e.g. ruff's
    `extend-select`); a rule enabling codes of a tool without it is a load error.
99. A code's options (04.127) are written at the location the tool file declares: `config.options_at: <key path with
    {code}>`; the value is written as given.
100. Installer placeholders `{name}`, `{installer}`, `{tools}` are in 06's placeholder table.
101. Storage: project facts are not stored (recomputed per process); the tool table is resolved per process; the
     failure memory is `<state>/<repo-id>/tools/failures.json` (12's layout).
102. 06.29's pin-missing text is the one; 06.25 refers to it. The duplicate 06.143 is renumbered.
103. `eslint-flat` is a listed dialect; owned-key values are written in the file's own types (TOML numbers/bools
     unquoted); `include.dot` is specified in 06.
104. A project override of a pinned tool keeps the bundled pin unless it states its own.

## From forge-extensions (R3)

105. Code entries declare the data and roles they read in their pack (`data: [..]`, `roles: [..]` on the code entry);
     migrate.py adds them (squawk-alembic, compose-services, testcontainers-advice).
106. The SDK gives pack code: the unit's file listing (by role and glob), the pack's settings, and tool invocation
     through forge-tools' operations (pack code never builds a tool's argv or parses its output by hand: it names an
     operation and a reader).
107. `test-blocks` is engine data (03.56) read by the engine function `test-edits`.
108. `in: project` means the unit's **project root** (03's term: the unit whose workspace declaration names it) everywhere —
     the `files` atom, `pinned` and role globs alike; `in: unit` the unit. (Amended: an earlier wording said repository
     root; the project root is right for nested independent projects and their locks.)
109. Grep `column` is dropped (duplicates `field`).
110. pytest's `related` data is renamed so its file name matches its top key (via migrate.py).

## From forge-services (R4 layer)

111. forge-services' command shapes stand: `forge serve types [<unit>]`, `forge serve lsp <language> [--hub]`,
     `forge serve mcp <server>`; 11's CLI table lists them.
112. 12's layout lists `<state>/<repo-id>/<server>.supervision.json` and the `<server>.starting/` start lock.
113. A server's notes are part of its state and shown by `forge status` (servers section); no separate note store.
114. The type-service wire's `failure` and `status.unit` fields are specified in 06's formats.
115. forge-core gains `Proc::spawn_piped` (a long-lived child with piped stdio, killed with its process group).
116. forge-sdk gains a `LanguageClients` port; the `ty` and `typescript` type-service code lives in forge-ecosystems.
117. Tool source candidate paths may contain `*` globs (typescript-native); forge-tools' `choose` expands them.

## From forge-apply (R4 layer)

118. 10.13 (write as the project's formatter would) is done through forge-tools: a tool whose pack declares a
     `format` operation formats the bytes before forge-apply writes them; forge-apply asks forge-tools for it.
119. The machine record stores the reviewer path in `~/…` form (portable across HOME changes).
120. The record's `[tools]` holds the resolved version only; 06.103 is amended.
121. 10.39 (keep the machine-wide reviewer while another record lists it) and writing a declined setup's `off` into
     `forge.yaml` are forge-app's (use cases over the record and decisions).
122. Config dialects own include removal: forge-tools gains `remove_include` per dialect (YAML included); forge-apply
     calls it and no longer re-derives the original text.
123. Key paths are segment lists, never dotted strings (plugin ids may contain dots).
124. 09 states the matcher for other MCP-server tools: `mcp__<server>__.*`.

## From the behaviour-test authors

125. 03.54/02.44: a project pack's items (its ecosystem included) may name any bundled code entry, composing or not; the composition limit binds bundled packs only (forge-packs' `project_packs`).
126. 04.104: the word-taking option classes are `value`, `dir`, `requirements`, `with`, `interpreter`, `package`, `module`, `files_from` (06's list, forge-guard's `takes_value`); the rest take none unless also listed in one of those; `--x=v` always carries its value.
127. 04.94/04.126: a permission case is `Tool` or `Tool(<argument>)`; for `Bash` the argument is a command line (`Bash(<prefix>:*)` prefix match, `Bash(<text>)` exact, `Bash` any); file tools a path (04.96); others the specifier as written.
128. 04.119: reaching `limit` or `total` restarts every count whether or not the call is decided; only that call can be decided, when it matches `decides`.
129. 04.54/04.59/04.60/04.63: placeholder sets per `files` form are listed (forge-check's), and the setup advice reads `<file>: added <key> = <value>[, …].`.
130. 05.3: norms file names use the pack id with `/` → `-`; the unit-set hash is over each unit dir (root `""`), byte-sorted, each followed by `\n`.
131. 06.50/08.31: one timeout model — in a rule run an enforcement's own timeout is 08.31's finding (rule run `found`), a budget that ends first is 08.29's skip; outside rule runs a timeout is a `forge-failure` note; a signal is always a `forge-failure` note.
132. 06.51: `{op:<tool>/<op>}` expands to the resolved command line; the shell runs it, so output and status pass through; the operation's reader never applies there.
133. 06.53: "no snippet" means `unavailable` with the `code-too-new` text alone, no config text to add, in apply and status.
134. 06.119: the servers status lists are the plan's (`types-<unit id>`, `lsp-<language>`, `mcp-<server>`); `forge status` never starts one. The report's server lines gain `notes` (R113); forge-app adds the LSP and MCP lines and the notes.
135. 07.5: at user level nothing is undecided; each item's report `decision` is `user` (forge-app changes: it shows `undecided` today).
136. 08.30: no `timed-out` status; `only-forge-files` = every candidate under `.forge/` or `.claude/`, no note; `only-warnings` carries the `not-enforced` note `ok: only warnings`.
137. 08.33: a Forge failure in an action is a `forge-failure` note about the rule, the rule run `clean` (counted as checked); texts fixed.
138. 06.76: `json.items` path syntax (`key`, `key[]`, `[]`, `*`, `""`) and "has the shape" are forge-tools' `read::json`.
139. 06.83: `attribute.key` is a `{field}` template over reader fields plus `path`, `code`, `message` (never `line`); base findings remove change findings with equal keys, one for one.
140. 06.14/15/18/21: "installed in the project" is defined by files only (an executable in `<unit>/<env dir>/<env bin>/`, marker honoured), so tests arrange it by writing files; the manifest walk is specified (no manifest → `version-unreadable`); tool runs gain `runtime` (03 Formats), which selects 06.21's entry (forge-packs wire and the bun pack gain it in R4).
141. 09.22: no fallback to the record's policies (the hooks never had one): a plan fails on a pack load error, a refused `forge.yaml`/personal file, or git failing; the hook answers no opinion with a `forge-failure` (or 07.3's `config`) note.
142. 09.24: SessionStart's exact lines are specified (forge-hooks' text): `Git branch <b>, <n> changed file(s):` or `…, 0 changed files.`.
143. 09.53: `FORGE_SNAPSHOT_TIMEOUT` is whole decimal seconds (`0` allowed); any other value is ignored (3 s stays).
144. 09.75: a Stop run that cannot run lets the stop through with `The Stop check could not run: <error>`; budget overrun is judged by what finished; `not-run` lets through as passed.
145. 09.92: the 3rd refused answer ends the review (2 send-backs); the refusal texts are fixed.
146. 09.96: SendMessage's recipient is `tool_input.to`, else `recipient` (Claude Code documents no schema; `to` is the field its SendMessage takes), compared with reviewers' `agent_id`.
147. 10.35: plugin ids are `<plugin>@<marketplace>` as in the user's `enabledPlugins` (value `true`); `conflicts.plugins` names the part before `@`.
148. 10.73 (new): the drift lines' exact text, one per kind (forge-apply's `Drift` display).
149. 11.8: report commands (`check`, `status`, `explain`) print notes in the report on stdout (text `Notes:`, JSON `notes`); every other command prints `forge: note: <about>: <text>` on stderr. 11.25's note lines are indented two spaces.
150. 12.6: the Claude Code version is the first `x.y.z` of `claude --version`'s stdout; too old or not found are fixed texts, exit 2, only in `forge apply`.
151. 11 Formats gains "Report JSON": every section's exact JSON shape, written from forge-app's report model (plus R134's server `notes` and R135's `user` decision).

## From forge-app (R5 layer)

152. forge-apply gains a `release` of entries kept for other records; a record left empty is deleted.
153. forge-services exposes each server's notes in its state; status shows them (`servers[].notes`).
154. `forge check` starts the type service when a rule with a `where` (type-dependent) runs, as the hooks do.
155. Audits run in `forge status` through forge-tools' `audit::judge`; their results are the audit section.
156. `pack test` dependencies are written by ecosystem code (an SDK `write_deps` per ecosystem), never by forge-app.
157. A plain-text test case is allowed only when the rule's scope is one literal path (the case is that file);
     otherwise a case is a fixture `{files: {<path>: <text>}}`, which names the path. No `{text, path}` form.
     (Amended: the fixture form already says it.)
158. The Claude Code tool-input keys (Bash `command`, file `file_path`, …) live once, in forge-guard's `ToolCall`
     constructors; forge-hooks and forge-app use them.
159. Self update's "latest" is the text file `<download base>/latest` (one version line).
160. 11.13's `forge: ` prefix wins; 05.59 is aligned.
161. 10 specifies apply's "to commit" line.
162. A setup's `why` is rendered (the literal `{why}` is a forge-apply bug).
163. forge-model's ecosystem-code port is forge-sdk's contract itself; the adapter in forge-app goes.

## Owner direction: no real selector calls in tests (overrides 23)

164. Tests never call the real capability selector and never need a key (owner, 2026-12-05). Behaviour tests use a
     loopback selector run by the harness: it answers scripted values and records each request; tests point Forge at it
     through `<config>/selector.yaml` (`endpoint` on loopback, where plain http is allowed).
165. Pack capability cases replay recorded answers: `capabilities/<name>.answers.json`, keyed by the request hash.
     A missing or stale recording fails the case with "record again: forge pack test --record <id>". Only
     `--record` calls the real selector (needs the key); it is never run by the suite or CI. The cache-root answer cache
     of 23 is dropped.

## From triage of chapters 02–05 (test-runs/bugs-02-05.md, "Spec")

166. 04.82 wins over 02.60: a rule without `tests` is refused at load unless all its enforcements are `tool` without
     `settings` or its `when` reads a machine fact; 02.60 keeps only "a capability without tests" as a warning. The
     non-exempt bundled rules get tests (via migrate.py, from old/packs examples where they exist).
167. An issue about an undefined field points at the field itself (`/<field>`).
168. `forge status` lists inactive project packs and inactive children of active packs; inactive bundled root packs
     appear only in the full report and `forge explain`.
169. A role pattern starting with `@` is rejected (03.44).
170. `toml` setup action values are typed values (like `json`/`yaml`); the uv and bun setups are fixed to typed values.
171. The selector disclosure is always shown when consent is sought (05.37).

## From triage of chapters 09–12 (test-runs/bugs-09-12.md, "Spec")

172. 09.18 holds: the files an activation condition matched are recorded in the plan and are inputs of the hook-cache
     fingerprint (09.20), so a newly matching file rebuilds the plan.
173. Repository files are the files present in the working tree, tracked or untracked, not ignored (03.14).
174. An active tool (06 Definitions): a tool of an active pack whose server has a holding language (06.141), or a tool
     an active rule calls.
175. 93's same-depth sandbox conflict applies only between packs of the same plan (same level).
176. `serve.mcp` takes `runtime: [dir]` (runtime-state directories, 10.33); serena declares `.serena/cache`.
177. A server is set up only when at least one of its languages holds (10.32).
178. 11.30's refusal is written with the `forge: ` prefix (11.13).
179. 11.25's order is for the commit check and `--since`; advice appears there only when the run policy shows it.
180. A note's subject is `(kind, about, text)`: two different failures are two notes; repeating one adds none.
181. `--version` and `--help` go through the version launcher (they show what would run).
182. 11.5 states that the full report groups findings by file (11.28).
183. The harness can install a project-sourced npm tool into a fixture with the pinned bun (for 10.13 and any
     project-sourced formatter).

## From triage of chapters 06–08 (test-runs/bugs-06-08.md, "Spec")

184. 08.28: base-relative enforcements are `not-applicable` in the full report except `no-increase` patterns, which
     report as advice (08.6).
185. 06.112 applies to `tool` enforcements without `codes` (tools whose codes rules switch on must declare
     `effective.at`, 06.145).
186. The status `tools` section lists replaced tools (`replaced_tools: [{tool, file}]`).
187. The turn's advice ledger keys advice by rule and message without its location: one advice is said once per turn.
188. 02.35's reserved directory names apply to top-level packs too.
189. A settings shape object with `properties` may also say `type: object` and `description`; `type` is implied.

## From the pack-case triage (test-runs/bugs-packs.md)

190. `forge pack test` installs a case project's declared dependencies (`tests.deps`, written by ecosystem code, 156)
     with the ecosystem's pinned package manager before running, cached by content hash under the cache root; a
     project-sourced tool (eslint, knip, jscpd, …) is then found as in a real project.
191. Every tool a bundled rule runs has a pinned download source unless it is project-sourced (terraform gains one).

## From round 2 (s10_13: 03.16/03.52 vs 10.13)

192. 03.16 and 03.52 win over 10.13 (settled by the code: a formatter covers a file through its rule's scope, and no
     scope holds Forge's own trees or a hidden path it does not name). 10.13 formats the shared JSON and setups'
     edits in a scope (include lines in `biome.json`, `tsconfig.json`, …); `.claude/`, `.forge/` and unnamed hidden
     files are written as Forge writes them.

## From round 2 (s11_26 vs 08.20)

193. 08.20 wins over s11_26's single run (settled by the code: `RunPolicy.after_failure` is `stop` for commit,
     turn-end and pull-request runs, and the ratchets step comes before the patterns step, 08.19). 11.26 states only
     the JSON's shape; the behaviour test shows `related` and the other fields from two commit runs.
194. `forge pack test` reuses one case repository per (language, declared deps): each case's files are written, run
     and removed in turn, so one type service per language serves all its cases (cases of a language run in sequence;
     languages run in parallel). A case's own `forge.yaml` or packs make it run in a fresh repository instead.
195. No parsed-pack cache: loading the bundled packs takes ~1 s in a debug build. `packs/` leaves spec 12's cache
     layout and s12_41 changes its witness.
196. A pack condition reads declared dependencies, so a case project declares every package its rule needs; the
     runner installs only what the case's tools or type service read (never torch, apache-airflow, prefect-scale
     packages). A case never stays inactive for a package that's too large to install.
197. A launcher whose program is itself a Forge tool (uv, bun) runs from that tool's resolved path; nothing is put
     on PATH or exposed (06.18/06.102 stand). s05_90's ruff version is read through `uv run` that way.

## From round 4 (session start, triggers, facts)

198. A personal rule of a tool that is not configured in the unit is not in effect there (04.86), so apply writes no
     personal layer for it (06.68) and SessionStart has no variable or option for it (09.27). s09_27/s09_28 give the
     project a `ty.toml` so that ty is configured; the engine is unchanged.
199. The capability log has one decision line per capability decided (05.48), the bundled packs' active
     capabilities included: s09_40 counts the lines of `acme/bread`, one per prompt.

## From round 4 (include setups, tool resolution)

200. 06.61/10.31 stand (overturns the first draft that kept the code): a unit where a rule's run calls the tool and no
     config location exists gets the config file `config.create` names, holding only the include, recorded
     `created = true` — after that the tool is configured, so 04.47 holds. 04.47 is about the tool enforcement's
     effect, not about whether the include is written.
201. An include setup decided `off` is not open (05 "Open setup"): its change is dropped from the change set, so
     neither `apply --yes` nor status proposes it, and the audit reads the config without it (05.90).
202. 04.75 judges a bundled rule against bundled tools only: a project pack's tool (a driven `git` in a test pack)
     never refuses a bundled rule's shell.
203. Notes are per rule (11): two rules skipped for the same missing tool give two notes of the same text;
     `assert_one_note` counts the notes about its rule.
204. A package-manager tool a rule runs (yarn, pnpm) is a pinned tool like any other: when no copy in the repo or on
     the machine falls in its range, Forge installs its pin (06 resolution order), so an old yarn on PATH never stops
     a rule.

## From round 5 (pack cases with no finding)

205. 04.6 reads a language's `files` globs as the names of its files: a hidden name is judged by the name without
     its leading dot (`.gitlab-ci.yml` is a YAML file). Reaching a hidden path stays the scope's job (03.15/03.16:
     the scope names it literally). Without this, a rule scoped `{language: yaml, files: [.gitlab-ci.yml]}` judged
     nothing.
206. 04.62 `depends_on`: a set file asked because a `depends_on` file changed is attributed to that changed file
     (08 attribution), not to itself: an unchanged template whose sibling is no longer ignored after a `.gitignore`
     edit is the change's finding, not `not-the-change`.
207. 04.84/04.85 + 04.42: a rule whose enforcements are `tool` ones and stand-ins only is judged in `forge pack test`
     through the audit of its tools, as a tool-only rule: the case's tools are configured (their layer is written),
     so its stand-ins are not in effect there, and running the rule alone runs no tool.
208. 04.51 `no-new-entries` with `values_matching`: an entry is new when its value newly matches; an entry the base
     held with a value that did not match counts as new (a dependency changed from a registry range to a git URL).
209. 04.84: a turn-end run keeps a formatter's or fixer's rewrites (08.6), so a case of a `format` rule can show no
     finding; `forge pack test` counts a case file the run rewrote as a finding (08.35's text), for `match` and
     `no_match` cases alike.
210. 04.83 `write-deps`: a package the case's manifest already declares keeps the case's own range (the case may test
     that range); `tests.deps` only adds the packages it lacks (`package-json-deps`).
211. 04 `fail_on_warnings: true` counts warnings as errors: a run that exits 0 and prints nothing is clean, not an
     unread failure ("(it printed nothing)").
212. 06 diagnostics `lines[].header`: the header's regex names (`path`) the file of the `pattern` lines below it, until
     the next header (ESLint's stylish output), in the plain reading of 06.80 as well.
213. 08.43/06.83: the base tree's re-run of a function or extension action is given the change's files the base does
     not hold (they read the unit and see the file is absent: the same directories are judged, a manifest the change
     adds names its directory); a tool operation or shell gets only files that exist.
214. 06.83: with `attribute.rerun`, a finding of the change's run in an unchanged file that the base run (it ran) did
     not give is the change's (`caused-elsewhere`), not `not-the-change` (knip's file the change left unimported).
215. 06 reader `each: dir`: the operation runs from each directory, its files named from there, and the paths it prints
     are read relative to that directory (`terraform validate`, trivy's `.`).
216. 06 reader `copies`: the operation runs from a directory holding only Forge's copies of its files, at their
     unit-relative paths, with `neutralise`'s texts replaced; the project's own files there (`.gitleaksignore`,
     `.squawk.toml`) are not read. Paths it prints under the copies are the repository's.
217. 04.58: a need's role "holds no files here" when its patterns name nothing here (no config of that role); a
     configured role whose files do not exist yet (no `.changeset/*.md`) holds, so the pair asserts.
218. 04.129: `named` is matched against the file's name (`test_*.py` names `tests/test_total.py`), and against its
     unit-relative path for a glob with a `/`.
219. 06.15 is implemented for project tools: the manifest walk from the executable's real path, with each ecosystem's
     `installed` (JSON manifests).
220. 06.39 SDK: a tool call to a reader with `args: codes` is given the call's `codes` as its codes (the kube-linter
     checks `with` names); before, no code was kept and every finding dropped.
221. 06.73 the reader's `status` field is the run's exit status; a JSON field of that name is not readable under it
     (kubeconform's resource `status` is read as `result`).
222. An extension's action request carries the ids of the rules active in the run for its unit (08), a fact the
     engine already holds; an extension's `left_to: {rule: …}` steps aside when that rule is among them. The engine
     still never decides whether a rule applies (rules-are-structural): it only passes the list.
223. `pack dump` joins 11.30's exempt commands (read-only, like `pack validate` and `pack test`), so the docs site
     reads the dump as 11.38 says, from an agent's session too; the site never parses packs/ itself (one reader).
224. 02.50's `schemas/<kind>.schema.json` are generated by `cargo run -p forge-packs --example schemas` and committed;
     a behaviour test fails when a committed schema differs from the generated one.
225. The `packs` test binary runs `pack test` as a person on this machine does (PLAN §7: real tools; 06: machine copies
     are a source): with the machine's `PATH` (node, docker, … found as machine copies) and docker's `DOCKER_CONFIG`
     (its CLI plugins, Compose), while HOME, state and caches stay the sandbox's; uv's managed Pythons go to the shared
     test cache (`UV_PYTHON_INSTALL_DIR`), since the cached case installs' venvs link to them and outlive the sandbox. The `forge` binary keeps the
     sandbox `PATH`. Python's case install is `uv sync --quiet --managed-python --python 3.12` (the python
     environment's runtime version): the case's venv uses that Python as uv manages it (downloaded when missing),
     never a system one (macOS's 3.9) older than the case's packages need nor the newest (3.15, no torch or
     pydantic-core wheels yet); this holds the same on a CI runner, and no `requires-python` is written for the case.
226. `cargo t` builds the binary under test with the `forge-test` profile (every crate at opt-level 2, no debug
     info): the suite runs it thousands of times, and an optimised build halves the suite's time at the same
     incremental build cost. It builds the schema generator in the same step, so s02_50 runs it instead of compiling it.
227. The `packs` test binary lists its trials from `pack dump` (each rule's, policy's and capability's `match`,
     `no_match`, `selected`, `not_selected` cases) and starts the one `pack test --json` run in the background
     when listing, at the same priority as the behaviour tests (niced, its type services answered too late): the
     pack cases run beside the behaviour tests instead of before them; each trial waits for that run's kept result,
     and a case the run printed no line for fails.
228. The pack loader parses every YAML file at once on every core, compiles the ast-grep rules (04.22) in one
     parallel batch after the items are read (load issues are sorted, so the order they are found in changes
     nothing), and a process compiles each glob once.
229. A load trusts the bundled files except in `pack validate`, `pack test` and `pack dump`: it skips their schema
     check and their ast-grep compile check, work that can only find a load issue, and the bundled set has none
     (02.57, shown by `pack validate`, which keeps every check). Project files are always checked.
230. The build embeds each bundled YAML file with the JSON the loader's reader makes of it (the reader's own source,
     included by the build script); a run parses that JSON. A file the reader refuses gets no JSON, so its issue is
     reported at load as before. With 228–229, a command or hook spends about half the time and CPU loading packs.
231. Audits (06.104–06.113) run at once: every audited rule's audit, and within one, the tool on every case; each
     audit writes its case files under its own numbers. Results are read in the cases' order, so a status is the
     same as one run after another; `forge status` on a small Python project went from 14 s to under 4 s.
232. `forge pack test` judges a case by its rule, never by how busy the machine is: when the rule's `where` could
     not be answered because the repository's type service was still loading (or answered too late), the case
     waits for the service to finish loading (at most 180 s) and runs again, up to twice. Each case's tool specs
     are made once per `pack test`, not once per case.
233. Capabilities have no test cases (05.62): which prompts select one is the selector's judgement, an answer of a
     third-party service, and tests do not check third-party answers. The `tests` field, the recordings
     (`<name>.answers.json`), `forge pack test --record` and 02.70, 05.63, 05.64 are gone; the behaviour tests check
     what Forge sends its loopback selector and what it does with each kind of answer.
234. A tool whose file has no `versions` (one Forge finds and reports but does not drive) is never asked its version:
     its resolution has none. Asking `sh --version` made `sh` unavailable wherever `sh` is dash.
235. Two sandbox entries of packs at the same depth conflict only when they set different values (04.116).
236. Forge starts a program again when it is briefly "busy" (ETXTBSY): a child another thread started still holds
     the file it just wrote until that child execs.
237. CI installs the package managers the packs find on PATH (uv, bun) at the versions the packs verified; the pack
     cases run on Linux, where Docker is, and the behaviour tests on Linux and macOS.
238. Tool-file options no consumer read are removed with their spec text (06.130, 06.131, the type service's `check`
     request; `selects_files`: `files_via: tool` needs only a tool operation); a pack that relied on one says it in
     its rule (typeorm's runs the migrations first, oasdiff's has `accept_hint`).
239. `forge pack test` installs every declared ecosystem of a case whose rule runs a tool the project's environment
     can give (a `project` source), not only the ecosystems of tools that have no other source: such a tool is looked
     for in every environment, so a case of a rule running `python` gets its packages (django) on a machine whose own
     Python lacks them.
240. Resolution 116's `LanguageClients::start` takes the code's `Wire` (how messages are written and read): forge-services
     knows no server protocol. LSP's JSON-RPC (`JsonRpc`, in forge-sdk) answers a server's own requests as the hub
     does (06.135) for every LSP server; tsserver's wire and document sync are the typescript pack's code. The type
     service's code gets the unit's file listing in `ServerLaunch` instead of walking the repository.
241. A release mirror is a Forge setting, not a test knob: `<config>/downloads.yaml` (`mirror: <URL>`, the config root
     where the selector's configuration lives) sends every `https://<host>/<path>` release download, Forge's own and
     the tools' pins, to `<mirror>/<host>/<path>`, still checked against its sha256 (12.54). A proxy or an air-gapped
     machine needs it; one rule for every release, no per-tool URL. A bad configuration fails the downloads rather than
     going around the mirror. Package pins come from their installer's own index settings. The behaviour tests point
     every project at a loopback mirror that fetches each upstream file once into the shared test cache, and set uv's
     and Bun's own index and Python mirrors to it.
242. Pack test runs a case through `forge check`'s own path (D.18): the head is committed with the tool configs
     `forge apply` writes for that project, limited to the rule under test (other rules' include edits would rewrite
     the case's own files). With `--rules`, the engine functions' `only` is the set of rules that run, so a finding a
     function leaves to a `kept_by` rule that does not run is reported by the function itself.
243. Resolution 205's dot-stripping goes (ledger 7.10): a language's `files` are globs of names compiled in the dialect
     where wildcards match hidden segments, so `*.yml` takes `.gitlab-ci.yml` (03.39). No exception in the plan.
244. Special cases the test reviews found (ledger 8.11, 8.21, 9.7) go: a lock's reader resolves from the lock's own
     pack like every code reference (03.55); `accept_hint` goes, its rules give the text as `hint` (04.19 deleted);
     04.75 goes with its own shell tokenizer and the tool field `direct` (Bun only): a shell action has a tool on its
     PATH by naming it in `tools` (04.73) and nothing refuses a bare name; a tool server's paths are its input's
     fields under `serve.mcp.paths` (04.97), not a key list in the host adapter; `forge status` always renders
     `capabilities` (11.19).
245. A role's config values change through one pipeline of data steps (ledger 7.3, the owner's option a): `capture`,
     `replace` and `keep`, on a value's items and on a source's value. They replace `regex`, `extract`, `split`,
     `skip_empty`, `matches`, `strip_prefix`, `module_path`, `here`, `dirname_if`, `list` and `unless`. `split` is
     not a step: a `capture` of every match tokenises (`'\S+'`, `'[^,\s](?:[^,]*[^,\s])?'`). Alembic's
     `version_locations` splits at any separator `path_separator` may choose; `nearest` and `each` stay.
246. A rule of `tool` enforcements run alone (`forge check --rules`, its pack test cases) runs the `whole` action of
     the first rule whose `run` runs its tool in the unit (not a `format` run: a fixer's `files` action never judges it), and the
     diagnostics of its codes switched on
     there are its findings; a run that takes a rule running the tool leaves them to that rule as before (04.48,
     ledger 4.11). Pack test judges every case by that one run (04.84): the audit no longer hands it cases (06.104:
     the audit never runs in a run).
