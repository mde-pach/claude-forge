# Audit 1: Forge's concept model and user-facing documentation

Scope: the concept model and the user- and author-facing documentation of `claude-forge` at `3525c260` (main, 2026-12-05). Read-only audit; no repository file was changed.

Sources read: `README.md`, `CONTRIBUTING.md`, `SPECS.md`; `spec/01`–`spec/20` (01–12, 19 and 20 in full; 13–18 by section; `spec/13-packs-and-rules/README.md` and the pack listing); the `spec/notes/*` headings plus `enforcement-proposal.md` §1–2; `lifecycle/moments.yaml`; every page under `docs/src/content/docs/` (the guide and lifecycle pages in full, the contributing pages by section); `docs/astro.config.ts` (the sidebar); the clap definitions in `crates/forge-cli/src/{lib.rs,project/mod.rs,check.rs,test_cmd.rs,hook.rs}`; the top-level keys of `schemas/*.json`; and a sample of pack files (`packs/python/uv/`, `packs/python/sqlalchemy/alembic/rules/check.yaml`, `packs/android/capabilities/run-on-device.yaml`). Claims were spot-checked against the code and the `insta` snapshots with `rg`. All mention counts below come from `rg -c -i`.

---

## 0. Executive summary

1. **Size.** The spec runs to about 81,000 words across 19 chapters, plus 53 generated pack pages. Single "paragraphs" reach 848 words (`spec/03-forge-cli.md:74`), 603 (`spec/05-inputs.md:83`) and 584 (`spec/07-generated-output.md:35`). The docs site adds about 23,000 words. The `schemas/` show how wide the surface is: the adapter schema has 33 top-level keys and 106 definitions (132 KB); the rule schema has 11 top-level keys, 63 definitions and 12 target kinds (88 KB).
2. **No glossary and no top-level taxonomy.** Nothing in the repository names "the kinds of things a pack provides" (rules, capabilities, context, offers, roles, adapters, …). A newcomer meets about 80 nouns with no map. The owner's own word for these, "kinds", is not used anywhere in the repository.
3. **Eight or more core words are overloaded.** *local* has 7 meanings, *check* 9, *builtin* 6, *engine* 5, *launcher* 3, *runner* 3, *rule(s)* 5, *audit* 4, *stage* 4, *moment/lifecycle* 2 each, *place* 3, *examples* 4. These are the words a newcomer must learn first (§2.1).
4. **At least seven condition languages.** `detect`, context `when`, rule `when`, capability `when`, offer `when`, adapter `pick`/`session_path`, and ecosystem signal `any`. Each has its own vocabulary, and nothing says they are variations of one idea (§2.2).
5. **One "adapter" does seven jobs.** A tool adapter is at once a version driver, a config locator, a config writer, an auditor, an output reader, a provisioning pin, a Bash command grammar, a types-engine server, an LSP server and an MCP server. Some adapters are "not a tool" at all (`spec/09-guard-and-review.md:101`, `spec/16-tool-adapters.md:41`) (§2.3).
6. **Principles that later features contradict.** §1.11 "Files the project owns (tool configs…) are audited, never written" (`spec/01-principles.md:18`) contradicts §4.2's *Included* category, which edits tool configs (`spec/04-ownership.md:29`), and the offers, which edit `pyproject.toml`, `.npmrc` and so on. The docs carry both stories: "Forge never edits a tool config: … prints the snippet to add" (`docs/…/lifecycle/apply.mdx:27`, `index.mdx:45`) versus "your project's own config includes [Forge's file]" (`docs/…/guide/configuration.mdx:38`) and "settings written into your tool configs" (`lifecycle/maintenance.mdx:25`). The "Two readers, three kinds of output" principle is sound, but the readme and docs never state it (§2.4).
7. **Confirmed drift between docs, spec and code.** Examples: the README's `forge check` exit 3, "unverified", does not exist. `forge.yaml` shows `forge: "0.5"` in the spec but `"0.6"` in the docs. The spec says `Disabled:`/`Disabled here:` where the code prints `Off:`/`Off here:`. Offers are said to be turned off with a `disable` key that `forge.yaml` does not have. A `forge_release` builtin is documented but does not exist. `packs/python/rules/no-bare-except.yaml` is cited but deleted. The lock's `[files]` holds `.serena/*`, which §4.2 says makes a lock invalid. The §7.3 and §8.2 hook tables disagree. §17.1 and §17.6 disagree on the PATH directory layout. The §13 README says "`forge test` has no Rust counterpart yet", yet `forge test` is specified in detail. The capabilities guide says "on each prompt"; the spec has seven moments (§3).
8. **Dead concepts are still documented.** §19 (migration from the TypeScript Forge), `--force`/`--yes` wording about "the old layout", README:40 and the getting-started page all advertise a migration path that the no-backward-compat stance makes unnecessary. "Helpers" (`spec/01-principles.md:9,14`, `spec/02-stack-and-platform.md:8`, `docs/index.mdx:31`) is a pre-rewrite term that is now "builtins", "machinery" and "extensions". `spec/notes/*` (about 1,500 lines of stage-by-stage history) sits inside the normative `spec/` directory.
9. **Diátaxis.** No tutorial exists. How-to content is scattered inside explanation pages. The real reference (the spec) is not on the site. The spec mixes normative reference with rationale, benchmark measurements, crate and function names, change history, and test inventories (§4).
10. **Proposal.** Seven core concepts (Pack, Rule, Capability, Context, Setup, Tool, Project facts), a vocabulary of about 25 secondary terms, renames that remove every overload above, and a docs information architecture with a real tutorial, task-based how-tos, a reference built from the spec, and a short explanation section (§5).

---

## 1. Inventory of user- and author-facing concepts

Audience codes: **U** = end user (runs `forge` in a repository), **A** = pack author (writes YAML in `packs/` or `.forge/`), **E** = engine contributor (writes Rust). "Mentions" means spec occurrences/files, then docs-site occurrences/files (`rg -c -i`, approximate; substrings inflate short words).

### 1.1 Product and lifecycle

| Concept | Defined at | Definition as stated | Aud. | Mentions (spec / docs) | Remarks |
|---|---|---|---|---|---|
| **Forge** (the binary) | `SPECS.md:3`; `spec/01-principles.md:3`; `README.md:5`; `crates/forge-cli/src/lib.rs:23` | "one installed binary… reads rules grouped in packs, writes a small Claude Code setup… answers that setup's hooks" | U | everywhere | Three different taglines: "Guardrails for Claude Code, from rule packs" (README:3, docs index), "Generates a standalone Claude Code setup from rule packs" (clap `about`), and the SPECS sentence. Half of the packs ship no rules (§1.3), so "rule packs" undersells what a pack is (32 of the 52 root packs have no rules). |
| **forge / claude-forge** (two names) | `spec/02-stack-and-platform.md:6`; `spec/18-distribution.md:3` | the same program; hooks call `claude-forge` because Foundry ships a `forge` | U | many | Fine, but the docs switch between `forge …` and `claude-forge …` with no rule for which to use where (commit-ci.mdx uses `claude-forge check`; maintenance.mdx uses `forge status`). |
| **Level** (`user` / `project`) | `spec/05-inputs.md:37`; `spec/07-generated-output.md:117`; `docs/guide/user-level.mdx` | where the setup is written: `~/.claude` or a repository | U A | 101/15 · 33/12 | A pack has a `level`. In practice the only user-level pack is `safety` (`spec/13-packs-and-rules/README.md` table). The user level also carries machine set-up that is not a level of rules (capability-engine consent, the reviewer agent: `spec/07-generated-output.md:124-126`). |
| **Lifecycle** (docs) | `docs/…/lifecycle/index.mdx:8-22` | "Forge acts at seven moments": apply, session start, tool call, after an edit, Claude stops, git commit, CI | U | – · section | Clashes with `lifecycle/moments.yaml`, a different concept (capability moments). |
| **Moment** (spec) | `spec/20-capabilities.md:110-160`; `lifecycle/moments.yaml:1-5` | "a Claude Code hook event read from its input" at which the capability engine is asked: prompt, task-created, task-start, todo-start, plan-approved, subagent-start, command-failed | A E | 18/2 · 1/1 (docs use it for the other meaning) | The same word has two meanings (§2.1). |
| **Session / turn / batch** | `spec/08-hooks.md:119` (turn), `:149` (batch) | a turn begins with a prompt and ends when Claude stops; PostToolBatch hands over held findings | U A | turn snapshot 19/4 · 0/0 | "Turn" is central to what Stop checks, yet the docs site never names the turn snapshot. |
| **Hook event** (`forge hook <event>`) | `spec/07-generated-output.md:37-80`; `spec/08-hooks.md:13-63` | one `forge hook` sub-event per Claude Code event and matcher | E (A) | – | **Duplicated table with drift:** §8.2 has six `moment` entries that §7.3 lacks. |
| **Apply / init / diff / status / explain / remove** | `spec/03-forge-cli.md:13-28`; `README.md:30-38`; `crates/forge-cli/src/project/mod.rs:59-93` | the setup commands | U | – | All six share one `Flags` struct (`project/mod.rs:34-56`), so `forge diff --pre-commit` and `forge explain --capability-engine` parse without complaint. `explain`'s help says "The rule id" though it also takes capability ids (`spec/20-capabilities.md:66`). |
| **check** (command) | `spec/10-check.md:5-35`; `docs/…/commit-ci.mdx` | runs the active rules' checks; modes `--changed`, `--since`, `--all`, `--turn` | U | – | `--rules` is hidden (`check.rs:39-41`). The README lists an exit 3 that does not exist (§3). |
| **test** (command) | `spec/03-forge-cli.md:22`; `test_cmd.rs:32-49` | runs the examples of local rules (or built-in ones with `--builtin`) and capability examples | A | – | Not in the README's command table. The §13 README says it "has no Rust counterpart yet" (`spec/13-packs-and-rules/README.md` Tests list), which is false. |
| **use** (`claude-forge use <name>`) | `spec/20-capabilities.md:169-180` | the one Forge command the agent runs; prints a capability's text | A (agent) | – | Not in the README. |
| **packs dump / packs lint** | `spec/03-forge-cli.md:24-25`; `lib.rs:93-110` | dump the loaded packs as JSON; run the content lints | A | – | `dump --json` is a no-op flag ("the only format so far"). |
| **Hidden commands** `hook`, `internal`, `engine`, `mcp`, `lsp` | `lib.rs:48-80`; `spec/03-forge-cli.md:26-28` | the hook entry point, the builtins runner, the types-engine daemon, the MCP server launcher, the language-server hub | E | – | `mcp` and `lsp` are missing from the §3.2 command table; they are mentioned only in §3.1:9 and §17.8. |
| **Launcher (Forge's)** | `spec/03-forge-cli.md:52-70`; `spec/18-distribution.md:34` | the installed binary that `exec`s the version `forge.lock` pins | U | 41/12 · 13/6 | Overloaded (§2.1). §3.1:6 cites "§3.3", but the launcher is §3.4. |

### 1.2 Repository layout and ownership

| Concept | Defined at | Definition | Aud. | Remarks |
|---|---|---|---|---|
| **forge.yaml** | `spec/05-inputs.md:223-263`; `docs/…/guide/configuration.mdx:8-44`; `schemas/forge.schema.json` | the project's configuration: `forge`, `packs`, `enforce`, `accept`, `files`, plus pack-declared sections | U | Version example drift: spec `forge: "0.5"` (`05-inputs.md:226`), docs `forge: "0.6"` (`configuration.mdx:11`). Holds five unrelated things: pack selection, enforcement decisions, accepted findings, file-role overrides, and pack settings. |
| **forge.lock** | `spec/12-lock.md` | TOML: version, rule set hash, `[rules]`, `[capabilities]`, `[files]`, `[roles]`, `[tools]`, `[[settings]]`, `[[blocks]]` | U | `[files]` drift (§3). |
| **User lock** `~/.claude/forge-user.lock` | `spec/07-generated-output.md:122`; `spec/12-lock.md:3` | the user-level lock | U | |
| **Local record** `local-settings.json` | `spec/12-lock.md:52-67` | this machine's record of the entries in `.claude/settings.local.json` | U E | One more "local". |
| **.forge/** tree | `spec/04-ownership.md:5-19` | inputs (`packs/`, `rules/`), owned `tools/`, personal `local/` | U A | The §4.1 tree omits `.forge/capabilities/`, `.forge/offers/`, `.forge/roles/`, `.forge/adapters/` and `.forge/builtins/`, all inputs per §5.6 (`spec/05-inputs.md:265-275`). The README (`README.md:44-53`) and the introduction (`docs/…/introduction.mdx:17-23`) omit `.forge/tools/`, `.forge/local/`, `.mcp.json` and `.serena/` as well. |
| **.forge/tools/** | `spec/04-ownership.md:12,19`; `spec/11-audits.md:20` | "Forge's file of each tool's settings… included by the project's own config" | U | Introduced by the most recent commits (`c2a4ae74`). It reached guide/configuration.mdx but not lifecycle/apply.mdx, which still says "never edits a tool config". |
| **.forge/local/** | `spec/04-ownership.md:13,19`; `spec/05-inputs.md:261` | this person's decisions and tool configs, never committed | U | |
| **Ownership categories**: Owned, Input, Appended, Marked block, Included, Audited, Created once, Untouched | `spec/04-ownership.md:21-32` | what Forge does to each path | U E | A good explanation table, missing from the docs site. *Included* contradicts principle §1.11. The *Owned* row omits `.serena/` and `.mcp.json`, which the lock records (§3). |
| **Rules files** `.claude/rules/forge-<pack>.md` | `spec/07-generated-output.md:11-25` | each active pack's rendered context | U A | Named after Claude Code's `.claude/rules/` directory, but they hold *context*, not Forge *rules* (§2.1). |
| **Settings entries** (permission, sandbox, hook, `.mcp.json`) | `spec/07-generated-output.md:27-95` | entries appended to Claude Code settings | U | |
| **Commit-time check** (pre-commit hook or marked block, hook managers) | `spec/07-generated-output.md:97-115` | `claude-forge check --changed` before each commit | U | The hook managers live in the builtin data `hook_managers` (§6.4). |
| **Drift / conflict** | `spec/03-forge-cli.md:47-48`; `spec/03-forge-cli.md:126` | an owned file changed since apply; a file that exists and is not Forge's | U | 20/8 · **1/1** on the site. Nearly undocumented for users. |
| **Per-user cache and state roots** | `spec/04-ownership.md:36-62`; `spec/17-tool-provisioning.md:5-18` | `$FORGE_HOME`/XDG cache and state | U E | Layout drift between §4.3, §8.3 and §17.1 (§3). |
| **Internals refusal** | `spec/01-principles.md:13-15`; `spec/09-guard-and-review.md:37-58` | the agent is refused Forge's cache, state, locks and command line | U A | |

### 1.3 Content kinds (what a pack provides)

| Concept | Defined at | Definition | Aud. | Mentions | Remarks |
|---|---|---|---|---|---|
| **Pack** | `spec/05-inputs.md:5-62`; `README.md:59-65`; `docs/…/writing-packs.mdx:6-45` | "a directory of YAML, nested language, then package, then sub-package"; a child is active only when its parent is | A U | 427/19 · 269/16 | 230 packs; **32 of 52 root packs have 0 rules** (android, azure, dart, go, …; §13 table). They hold only capabilities, context and adapters, so "rule pack" is a misnomer. The README's file list (`README.md:61-63`) names only `pack.yaml`, `rules/` and `init/`. |
| **Built-in pack / local pack** | `spec/05-inputs.md:7-8`, `:265-275` | built into the binary versus `.forge/packs/` | A U | | "Built-in" collides with "builtin" (§2.1). |
| **Pack tree / child / parent / requires** | `spec/05-inputs.md:5,38,64,148` | language → package → sub-package; `requires` crosses branches | A | | The README says "language, then package, then sub-package", but most roots are not languages (`safety`, `code`, `git`, `docker`, …). The spec admits this (`05-inputs.md:5`). |
| **Detection** (`detect`: `always`, `files_any`, `deps_any`, `library_any`, `content_any`, `yaml_keys`, `sources_any`, `facts_any`) | `spec/05-inputs.md:67-80` | any one entry activates the pack | A | | One of several condition languages (§2.2). |
| **Activation reasons** (`detected`, `forge.yaml`, `parent of`, `required by`, `user level`) | `spec/03-forge-cli.md:122` | why a pack is active | U | | |
| **Rule** | `spec/06-rules.md:1-35`; `spec/01-principles.md:19`; `docs/…/writing-packs.mdx:86-99`; `spec/notes/enforcement-proposal.md:27` ("a named convention") | one YAML file: `id`, `description`, `scope`, `enforce`, `examples`, `review`, `when`, `deprecated`, `history`, `after_edit`, `notes` | A U | 378/18 · 175/17 | 817 rules. The definition is structural ("a YAML file") everywhere except the notes, which give the conceptual one ("a named convention"). The owner's 2026-12-05 granularity change (one rule per tool config) is not yet in the spec's example (`spec/06-rules.md:492-510` still shows `typescript/no-explicit-any` as a one-code Biome rule). |
| **Local rule / standalone rule** | `spec/05-inputs.md:268`; `spec/06-rules.md:39` | `.forge/rules/<name>.yaml`; replaces a pack rule with the same id | A U | | "Local" overload. |
| **Target** (`enforce` entry) and its 12 kinds: `tool`, `ast-grep`, `grep`, `check`, `keys`, `pair`, `immutable`, `forbidden`, `related`, `guard`, `permission`, `sandbox` | `spec/06-rules.md:91-108`; `docs/…/rule-targets.mdx:8-24` | one way a rule is enforced | A | 138/15 · 58/7 | The README lists 7 kinds (`README.md:62`). The §13 README "Enforced by" lists 7 (no `keys` or file targets). The rule-targets docs list all 12. Three preference orders exist (§2.4). |
| **Mode** (`forbid`, `no-increase`, `no-decrease`, `advise`) | `spec/06-rules.md:112-119` | how an ast-grep or grep match counts | A | | "Mode" is also the check mode (`--changed`…, `FORGE_MODE`) and Claude Code's permission mode. |
| **Stand-in** | `spec/06-rules.md:163` | an ast-grep target used only where the tool target's tool is not configured | A | 8/4 · 2/1 | No test (`spec/06-rules.md:524`). |
| **Scope** (`language`, `files`, `paths`, `scratch`) | `spec/06-rules.md:10-12`, `:53-89` | which files a rule covers | A | | `paths` and `scratch` are missing from the §6.1 YAML skeleton and described only in prose. `FORGE_SCOPE` (`all/changed/turn`, `spec/06-rules.md:430`) is a different "scope". |
| **Scratch files** | `spec/06-rules.md:87`; `spec/08-hooks.md:163-173` | the agent's temp files, judged only by `scope.scratch` rules | A | 14/3 · 1/1 | |
| **Outside mirror** | `spec/08-hooks.md:169` | a session git repository that holds copies of files written outside the repository | E | | |
| **Examples** (rule) | `spec/06-rules.md:464-472`; `docs/…/writing-packs.mdx:198-215` | `match` / `no_match` strings or fixtures that are the rule's tests | A | | Overloaded with capability examples (prompts), the types engine's `examples` project, and the owner's planned "Examples" kind (§2.1). |
| **Fixture** (`files`, `head`) | `spec/06-rules.md:469` | a multi-file example | A | | Also `fixtures/samples/` (generator samples), a different thing. |
| **Gates** on a rule: `when.deps` ("version gate"), `when.facts` ("left out here"), `deprecated`, `enforce: off`, `tool_off` | `spec/06-rules.md:40-51`; `spec/03-forge-cli.md:122` | why an active rule is not enforced here | U A | gate 25/7 · 8/4 | `forge status` prints five categories: Off, Inactive (version gate), Switched off by packs, deprecated, and Left out here. |
| **Behaviour rule** (`history`, `once`) | `spec/06-rules.md:349-383`; `spec/08-hooks.md:133` | a rule decided from the session's recent tool calls | A | 19/10 · **0** "behaviour rule" on the site; `history` undocumented | Spec-only concept (example: `code/use-serena`). |
| **after_edit** (derived files) | `spec/06-rules.md:26-32`; `spec/08-hooks.md:183` | keep a derived file (a lock) in sync after an edit | A | 3 / 1 | Spec-only in practice. |
| **review** (rule field) | `spec/06-rules.md:18`; `spec/09-guard-and-review.md:76` | the question the reviewer answers for an ask | A | | |
| **notes** (rule field) | `spec/06-rules.md:33-34,50` | OS-specific text apply and status print | A | | Collides with Note (output type) and `when.note`. |
| **Context / context item** (`id`, `text`, `when`) | `spec/05-inputs.md:50-57`, `:215-221`; `docs/…/writing-packs.mdx:47-58` | the norms the agent reads while a pack is active, rendered into the rules files | A | context item 10/4 · 2/2 | "Context" also names SessionStart's git summary (`spec/08-hooks.md:96`), Claude Code's `additionalContext`, and "context of packs that became active" (`:157`). |
| **Capability** | `spec/20-capabilities.md:3-5`; `spec/01-principles.md:7,21`; `docs/…/guide/capabilities.mdx:6-8`; `docs/…/writing-packs.mdx:60-84` | "something the agent can do: a tool or a procedure it runs for some tasks… which no check decides" | A U | 128/14 · 43/9 | Defined consistently in four places. Fields: `relevant`, `threshold`, `deliver` (`inject`/`on-demand`), `text`, `when`, `needs`, `examples`, `yields_to`. |
| **Capability gates**: Active, Available, Relevant | `spec/20-capabilities.md:47-53` | three gates, each with one owner | U A | | "Gate" also means the rules' version and fact gates. |
| **Capability engine** (TypeSafe Jev), digest, consent, key | `spec/20-capabilities.md:70-108` | decides gate 3 for each moment | U | 32/8 · 9/5 | The guide says "on each prompt" (`guide/capabilities.mdx:18,36`), which has drifted (§3). |
| **Offer** (setup offer), steps, conditions, texts, `stage: setup/plan` | `spec/03-forge-cli.md:74-118`; `docs/…/offers-and-extensions.mdx:17-170` | a change to the project's own files that `forge apply` proposes; pack data | U A | 42/8 · 38/10 | Specified inside the CLI chapter, in one 848-word paragraph. Turned off through `enforce` (`spec/05-inputs.md:262,270`), not the `disable` key that §3.5 cites (`spec/03-forge-cli.md:74`). |
| **Offer action / `offer_code`** | `spec/03-forge-cli.md:74`; CONTRIBUTING:42 | Rust code of a pack for an edit the generic steps cannot express | A E | | |
| **Init templates** (`init/`) | `spec/05-inputs.md:20`; `spec/03-forge-cli.md:15` | files `forge init` creates when missing | A U | | A third way Forge writes project files, next to offers and `.forge/tools`. |
| **File role** (`@role`) | `spec/15-code-questions.md:85-247`; `docs/…/configuration.mdx:56-67`; `writing-packs.mdx:125-127` | named file sets with defaults, tool-config readers and `forge.yaml` overrides | A U | 72/9 · 23/5 | Specified under "Code questions", though roles are used everywhere (scopes, detection, hooks, the change set). |
| **tool_off** ("switched off by packs") | `spec/05-inputs.md:48-49,65`; adapter `switch_off` `spec/16-tool-adapters.md:44` | a pack switches a tool diagnostic off | A | | Opposite in direction to `enforce: off`, with different wording ("switched off", "off", "disabled"). |
| **Pack settings** (`settings:` → a `forge.yaml` section) | `spec/05-inputs.md:60-61,246`; `offers-and-extensions.mdx:247` | a pack declares its own `forge.yaml` section (`python:`, `docker:`) | A U | | `configuration.mdx:75` says "Rules have no parameters", which is technically true but sits awkwardly beside pack-level settings. |
| **Kinds** (owner's term) | none in the repository (owner memory) | the top-level content types (rules, capabilities; planned Examples, Catalogues, Anchors) | – | 0 | **No umbrella term or page exists** for what a pack provides. |

### 1.4 Ecosystem, project facts and languages

| Concept | Defined at | Definition | Aud. | Remarks |
|---|---|---|---|---|
| **Ecosystem** (`pypi`, `npm`) and `ecosystem.yaml` | `spec/05-inputs.md:83-144`; `docs/…/ecosystems-and-languages.mdx:6-10` | what detection knows of a package ecosystem: names, manager fact, installed form, code, environment, run_pinned, install | A E | `ecosystem.yaml` holds two kinds of thing: the declaration of an ecosystem, and pack-contributed signals, dependency sources, locks and launchers. It has **no JSON schema** (`schemas/` has none). |
| **Fact** (`python.pm`, `js.pm`, `js.yarn`, `db.url`, `db.host`, `sql.dialect`, `alembic.sqlite`, `python.requirements`) | `spec/05-inputs.md:152-213` | "named values read from the repository's files"; each place has its own | A U | Some facts read the machine (`db.*`), which makes "Most facts read committed files" (`:156`) a two-tier concept that is never named. |
| **Signal** | `spec/05-inputs.md:154,167-182` | a ranked condition that gives a fact its value | A | 18/2 · 13/3 |
| **Dependency source / form / lock reader / `code`** | `spec/05-inputs.md:83,130-144` | where dependencies are declared, how they are parsed, and which Rust code reads them | A E | |
| **Launchers** (ecosystem) | `spec/05-inputs.md:83,116-122` | how a place's tools run (`uv run`, `bun run --bun`) | A E | Overload with the Forge launcher and "package launcher" (§2.1). |
| **Environment** (ecosystem) | `spec/05-inputs.md:83,103-111` | the project's `.venv` or `node_modules` | A E | Overload with the note kind `environment`, the adapter's `environment`, and `environment_var`. |
| **Place** | `spec/05-inputs.md:154` ("Each place (the root, each workspace package)"); `spec/06-rules.md:199` ("the places of the settings"); `spec/16-tool-adapters.md:40` (config `places`); `spec/11-audits.md:15` (`audit.places`) | either a workspace location or a config location | A | Two unrelated meanings, plus "where a tool applies". Never defined as a term. |
| **Workspace / package / project root** | `spec/05-inputs.md:149-150` | monorepo packages and where their locks are | U A | "Package" also means a dependency (PyPI/npm) and a pack-tree level ("language, then package"). |
| **Library / publish** | `spec/05-inputs.md:146` | a project that publishes to PyPI/npm | A | |
| **Language** (`languages/<name>.yaml`) | `spec/06-rules.md:53-83`; `ecosystems-and-languages.mdx:227` | files, grammar, module rule and types for one language | A E | `tsx` is a "language" of its own. The spec chapter for languages is "Rules". |
| **Grammar** | `spec/06-rules.md:56` (ast-grep grammar); `spec/09-guard-and-review.md:99` (command grammar) | either a tree-sitter grammar or an adapter's `commands` | A | Same word, two concepts. |

### 1.5 Enforcement runtime

| Concept | Defined at | Definition | Aud. | Remarks |
|---|---|---|---|---|
| **Finding** | `spec/01-principles.md:6`; `spec/10-check.md:149-153` | for the agent: `path:line message`, never a rule id | A U | Defined twice, the same way. |
| **Advice** | `spec/10-check.md:126-136`; `spec/06-rules.md:117` | a finding that never fails alone; `Advice: ` prefix; exit 4 | U A | Produced in five different ways (advise mode, `forge_once`, `forge_advise`, a builtin, reader advice). |
| **Note** (kinds: `missing-tool`, `not-enforced`, `forge-failure`, `environment`, `not-applicable`, `setup`) | `spec/01-principles.md:8`; `spec/10-check.md:155`; `spec/17-tool-provisioning.md:104` | for the person, never the agent | U | Also called "ForgeFailure note" in CamelCase (`spec/08-hooks.md:9`). |
| **Capability (as output)** | `spec/01-principles.md:7` | the third output type | – | |
| **Checker** | `spec/10-check.md:3` | the crate `forge-check`, run by `forge check` and the hooks | E U | |
| **Change / base / added lines / branch base / turn snapshot** | `spec/10-check.md:37-46`; `spec/08-hooks.md:121` | what a run compares with | U A | |
| **Steps** (tests and counts, forbid, check stages) | `spec/10-check.md:47-63` | the order of a run; it stops after a failing step | U A | The docs (`stop.mdx:10`) list them as "stages". |
| **Check stage** (`format`, `lint`, `codegen`, `typecheck`, `migration`, `test`) | `spec/06-rules.md:169`; `spec/10-check.md:57` | when a `check` target runs | A | Overload (§2.1). |
| **Attribution** | `spec/10-check.md:67-84` | which findings belong to the change | U A | |
| **Accept / accepted change** | `spec/05-inputs.md:232-236`; `spec/10-check.md:94-118`; `configuration.mdx:19-23,44` | a finding accepted on purpose, by rule plus file or text | U | The docs example uses a path-prefixed form (`biome.json: …`) that the spec calls an "earlier releases" form (`spec/10-check.md:111`). |
| **Config ratchet** | `spec/10-check.md:85-89` | `keys` targets that refuse loosened settings | U A | Not a target kind and not a mechanism: three rule ids named "config-ratchet". |
| **Cooldown** | `spec/03-forge-cli.md:90-92`; `spec/06-rules.md:228`; `spec/06-rules.md:406` (`FORGE_COOLDOWN_SECONDS` = three days) | the minimum age of a new release | U | Three days for checks, seven days in offers: two numbers, not reconciled in the user docs. |
| **Whole-project audit** (`--all`) | `spec/10-check.md:158-169`; `commit-ci.mdx:37-55` | a full report | U | Overload with "audit" (§2.1). |
| **Audit (of tool targets)**: satisfied, unsatisfied, skipped, unavailable | `spec/11-audits.md` | runs the project's tool on the rule's examples | U A | |
| **Snippet** | `spec/06-rules.md:97`; `spec/11-audits.md:3` | the config a `tool` target needs | A | §11.4 says "There is no config to add" while the docs say "prints the snippet to add" (§3). |
| **Guard** | `spec/09-guard-and-review.md:15-35`; `spec/06-rules.md:311-347` | the PreToolUse decision on parsed Bash | A U | |
| **Simple command / command position / wrapper / runner** | `spec/09-guard-and-review.md:7-12` | the guard's parse units | A | "Runner" overload. |
| **Guard checks** (`ephemeral-exec`, `package-add`, `package-manager`, `pre-turn-changes`) | `spec/06-rules.md:347`; `spec/09-guard-and-review.md:20-24` | the guard's built-in deciders | A | "check" overload. |
| **Command grammar** (`commands:` in an adapter) | `spec/09-guard-and-review.md:99-127` | what the guard knows of a command | A | It lives in an *adapter*, even for non-tools (`git`, `coreutils`). |
| **Permission target via settings / via hook** | `spec/06-rules.md:107`; `spec/09-guard-and-review.md:89-97` | a Claude Code permission entry, or Forge's hook with a reason | A | |
| **Sandbox target** | `spec/06-rules.md:108`; `spec/07-generated-output.md:34-35` | sandbox keys | A | The §13 README says "a user-level sandbox setting"; §7.2 writes project-level ones to `settings.local.json`. |
| **Test-edit ask** | `spec/09-guard-and-review.md:60-68` | an edit that changes an existing test asks first | U | |
| **Test blocks** (`test-blocks.yaml`) | `spec/05-inputs.md:26,32` | ast-grep rules that cut test files into tests | A E | Absent from the docs' pack-layout table (`writing-packs.mdx:29-41`). |
| **Reviewer / quality-reviewer / independent review** | `spec/09-guard-and-review.md:70-87`; `spec/08-hooks.md:267-279` | a subagent that answers asks nobody can answer | U | Five names: "reviewer", "independent reviewer", "Forge's agent", "review agent", "quality-reviewer". |
| **Internals** (`forge-internals` lint) | `spec/06-rules.md:482` | agent text never names Forge | A | |
| **Content lints** (11) | `spec/06-rules.md:474-490` | non-fatal checks on agent-facing text | A | |

### 1.6 Tools, builtins and provisioning

| Concept | Defined at | Definition | Aud. | Remarks |
|---|---|---|---|---|
| **Adapter** (tool adapter) | `spec/16-tool-adapters.md:1-48`; `docs/…/adapters.mdx:6-16` | "a rule says **what** it needs from a tool, and the tool's adapter says how the installed release does it" | A E | 33 top-level fields. See §2.3. |
| **Operation / `forge_do`** | `spec/16-tool-adapters.md:7` | a named action of a tool (`lint`, `format-check`) | A | |
| **Range / verified / source** | `spec/16-tool-adapters.md:39` | release ranges with their arguments | A | |
| **Runner** (adapter) | `spec/16-tool-adapters.md:24` | where the tool comes from (`project`, …) | A | Overload. |
| **Pick** | `spec/16-tool-adapters.md:28` | which of several tools drives the check (`tofu` for `terraform`) | A | |
| **Reader / findings / diagnostics** | `spec/16-tool-adapters.md:46-47`, §16.5 | how tool output becomes findings | A | |
| **forge_config / include / owned / replaces** | `spec/16-tool-adapters.md:41`; `spec/11-audits.md:20-22` | how the project rules' settings reach the tool's config | A U | |
| **Builtin** (`forge_<name>` shell function) | `spec/06-rules.md:399-442` | either machinery or an extension | A E | The `forge_release` builtin documented in `writing-packs.mdx:120` does not exist (`crates/forge-packs/src/machinery.rs:7-28`). |
| **Machinery** | `spec/06-rules.md:410`; `crates/forge-packs/src/machinery.rs:7` | the engine's generic builtins (20) | E A | |
| **Extension** | `spec/06-rules.md:412-428`; `CONTRIBUTING.md:70-72` | pack-owned Rust code declared in `pack.yaml` | A E | |
| **Builtin data** (`builtins/<name>.yaml`) | `spec/06-rules.md:444-462` | lists and tables a builtin or reader reads | A | The directory name `builtins/` holds *data*, not builtins. |
| **Helper** (legacy) | `spec/01-principles.md:9,14`; `spec/02-stack-and-platform.md:8`; `docs/index.mdx:31`; `docs/…/introduction.mdx:29`; `writing-packs.mdx:110,120,127`; `crates/forge-helpers` | before the rewrite, scripts; now ambiguous: builtins, extensions, or the `forge-helpers` crate | – | Obsolete as a user term. |
| **Provisioning / pin / provision / fallback / pinned tool** | `spec/17-tool-provisioning.md:1-104`; `spec/16-tool-adapters.md:20-22` | tools Forge downloads into its cache | U A | |
| **Agent PATH directory** | `spec/17-tool-provisioning.md:94-102`; `spec/04-ownership.md:48`; `spec/17-tool-provisioning.md:14` | Forge's tools on the agent's PATH | U | §17.1 and §17.6 disagree (§3). |
| **session_path** | `spec/16-tool-adapters.md:37` | facts under which a pinned tool goes on the agent's PATH | A | |
| **Types engine** (daemon), code question, `where` (`type`, `declared`, `deprecated`), `needs` | `spec/15-code-questions.md:1-84,248-295`; `writing-packs.mdx:136-196` | per-repository daemon over ty and tsserver that answers type questions about ast-grep matches | A U | Chapter title "Code questions" versus crate `forge-engine` versus `forge engine` command versus "types engine" versus `FORGE_ENGINE`. |
| **Language-server hub (`lsp`) / MCP server (Serena)** | `spec/17-tool-provisioning.md:108-189`; `spec/16-tool-adapters.md:36,43` | Forge wires Serena and its language servers into every session | U A | Specified in "Tool provisioning", though it adds a tool to every session and rules (`code/use-serena`) are built around it. |
| **Distribution** | `spec/18-distribution.md` | release, install.sh, the version a repository runs | U E | |

### 1.7 Decisions

| Concept | Defined at | Definition | Aud. | Remarks |
|---|---|---|---|---|
| **enforce decision**: `project` / `local` / `{off}`; undecided; "(just me)" | `spec/05-inputs.md:251-263`; `configuration.mdx:15-34`; `spec/notes/enforcement-proposal.md:25-52` | who each rule is enforced for | U | The one place where "local" means "just me". The note says a project config that switches off a required code "is a conflict: `forge check` fails on it" (`enforcement-proposal.md:50-51`); the spec says "the project's [decision], and the audit reports it" (`spec/04-ownership.md:29`, `spec/11-audits.md:22`). The note's status line reads "implemented", so one of the two is wrong. |

---

## 2. Overlaps, conflicts and ambiguities

### 2.1 Same word, different things (ranked by onboarding damage)

| Word | Meanings (with citations) | Proposed fix |
|---|---|---|
| **local** (7) | (1) local packs and rules, `.forge/packs`, `.forge/rules` (`spec/05-inputs.md:265`); (2) the enforce decision `local` = "just me" (`spec/05-inputs.md:256`); (3) `.forge/local/` = this person's files (`spec/04-ownership.md:13`); (4) the `--local` flag = write to `.claude/settings.local.json` (`spec/03-forge-cli.md:39`); (5) the "local record" `local-settings.json` (`spec/12-lock.md:52`); (6) the `local` prefixes in a command grammar (`spec/09-guard-and-review.md:119`); (7) `db.host: local` (`spec/05-inputs.md:209`). The worst cases are (1) and (2), which collide in one file: a local rule can be enforced `local`, `project` or `off`. | (1) → **project packs / project rules** (the repository's own); (2) → **`personal`** ("just me"); (3) → `.forge/personal/`; (4) → `--untracked-settings` or `--settings-local`; (5) → "machine record". |
| **check** (9) | the `check` target (`spec/06-rules.md:100`); the `forge check` command; a check *command* (shell); check stages; the guard's `check:` field (`spec/06-rules.md:317`); "the Stop check" / "commit-time check" / "checks after each edit"; `after_edit.check`; the adapter's `lock-check` operation; "Forge's checks" as a whole. | Keep **check** for the run of rules on a change (`forge check`, the Stop check). Rename the target to `run` (or `command`), the guard field to `decider`, the check stage to **phase**. |
| **builtin / built-in** (6) | built-in packs; builtins = `forge_<name>` functions (`spec/06-rules.md:401`); builtin data in the `builtins/` dir (`:444`); `forge test --builtin`; "built-in checks" of the guard; "built-in moments/languages/facts". | **bundled packs** for (1); **shell functions** (engine functions + pack extensions) for (2); **tables** (`tables/`) for (3). |
| **engine** (5) | "Forge is the engine" versus packs (CONTRIBUTING:55, memory); the **types engine** (`forge-engine`, `forge engine`, `FORGE_ENGINE`, `test --engine`); the **capability engine** (Jev); the adapter field `engine` (ops the types engine settles, `spec/16-tool-adapters.md:45`); the language `types.engine` slot. | **type service** (or "types daemon") and **capability selector**; keep "engine" only for Forge versus packs. |
| **rule(s)** (5) | a Forge rule; **rules files** `.claude/rules/forge-*.md`, which hold *context* (`spec/07-generated-output.md:11-13`); Claude Code **permission rules** (`Tool(specifier)`, `spec/06-rules.md:107`); ast-grep's `rule:` object; `rule_set`. | Call the generated files **context files** in prose (the path stays as Claude Code requires); call Claude Code's "permission specifiers". |
| **launcher** (3) | Forge's version launcher (§3.4); ecosystem `launchers` (`spec/05-inputs.md:83,118`); "package launcher" = `npx`/`uvx` (`spec/09-guard-and-review.md:21`). | **version launcher**; rename the ecosystem's to `tool_runs` or `run_through`; keep "package launcher" for npx-like commands. |
| **runner** (3) | adapter `runner` (`spec/16-tool-adapters.md:24`); guard "runner" = `npx`, `uv run` (`spec/09-guard-and-review.md:11`); "test runner" (Vitest/Jest, `spec/03-forge-cli.md:98`). | adapter `runner` → `source` (`project` / `pinned` / `path`). |
| **audit** (4) | tool-target audit (§11); the `--all` "whole project's audit" (`spec/10-check.md:158`); the "Audited" ownership category (`spec/04-ownership.md:30`); `forge status`'s `Audit:` section. | keep **audit** for tool-config verification; call `--all` a **project report** (or "full check"). |
| **stage** (4) | check stages (format…test); offer `stage: setup / plan` (`spec/03-forge-cli.md:74`); §10.3's "Each stage is a step"; implementation stages in `spec/notes/*` and commit messages ("the suites follow the four stages", `5c412018`). | **phase** for checks; `asked: before-plan / after-write` for offers. |
| **moment / lifecycle** | capability moments (`spec/20-capabilities.md:110`, `lifecycle/moments.yaml`) versus the docs' "Forge acts at seven moments" (`docs/…/lifecycle/index.mdx:12`). | **trigger** (or "selection point") for capabilities; move `lifecycle/moments.yaml` → `capabilities/triggers.yaml` in the engine data; keep "lifecycle" for the docs. |
| **place** (3) | root or workspace package (`spec/05-inputs.md:154`); a config location (`spec/16-tool-adapters.md:40`); where a tool applies (`spec/11-audits.md:15`). | **project unit** (root / package) versus **config location**. |
| **examples** (4) | rule examples = tests; capability examples = prompts; the types engine's `examples` project; the owner's planned **Examples** kind (atf). | rule/capability `examples` → **`tests`** (`should_match` / `should_not_match`, `selected` / `not_selected`) before the Examples kind is designed, or the word is spent. |
| **note** (4) | Note (person output); rule `notes:`; `when.note`; `spec/notes/` (design documents). | Move `spec/notes/` → `design/` or `docs/decisions/`. |
| **context** (4) | pack context items; SessionStart's git context; Claude Code `additionalContext`; "context of packs that became active". | **norms** for pack context (see §5). |
| **environment** (4) | the ecosystem environment (`.venv`); the Note kind `environment`; the adapter `environment: pypi`; `environment_var`. | Note kind → `machine`. |
| **grammar** (2) | ast-grep/tree-sitter grammar; command grammar. | "command grammar" → **command model**. |
| **table** (3) | table-expanded grep `table: models.tsv`; a TOML/INI table in `keys`; the `forge_config.table`. | `table:` → `data:` for grep rendering. |
| **scope** (2) | rule `scope`; `FORGE_SCOPE` (all/changed/turn). | env var → `FORGE_RUN_KIND`. |
| **gate** (2) | rule gates (version, facts); capability gates (active/available/relevant). | Fine once a single "conditions" concept exists (§2.2). |
| **package** (3) | a dependency (PyPI/npm); a workspace package; a pack-tree level ("language, then package"). | Pack tree: "language, then **framework/library**". |

### 2.2 Different words for nearly the same thing: the condition languages

| Where | Keys | Citation |
|---|---|---|
| Pack `detect` | `always`, `files_any`, `deps_any`, `library_any`, `content_any`, `yaml_keys`, `sources_any`, `facts_any` (any one holds) | `spec/05-inputs.md:39-47` |
| Context item `when` | `deps`, `files`, `facts`, `packs` (all hold) | `spec/05-inputs.md:53-57` |
| Capability `when` | "exactly a context item's `when`" | `spec/20-capabilities.md:37` |
| Rule `when` | `deps`, `facts`, `note` (no `files`, no `packs`; facts judged at run time, not at plan time) | `spec/06-rules.md:19-22,40-41` |
| Offer `when` | `rules`, `packs`, `facts`, `exists`, `exists_any`, `absent`, `roles`, `lacks`, `pins`, `services`, `after` | `spec/03-forge-cli.md:74` |
| Signal `any` | `file` (+`toml/json/yaml`, `is`, `regex`), `files`, `pin`, `declares`, `env`; `in: [package, root]`; `facts` | `spec/05-inputs.md:167-182` |
| Adapter `pick` / `session_path` | `files` + `contains`, `missing`; `facts` | `spec/16-tool-adapters.md:28,37` |
| Check `when_changed`, keys `if`, file-target `if`/`content`, `pair.group.unless`… | | `spec/06-rules.md:175,222,270` |

The same idea ("does this file exist?") appears as `files_any` (any), `files` (match), `exists` (all) and `exists_any` (any), and `file` (one of). "Is this dependency declared?" appears as `deps_any`, `deps`, `lacks` and `declares`. Plan-time and run-time facts behave differently (`spec/05-inputs.md:156`), and the key names do not show which is which. **Proposed:** one `Condition` schema (`all`/`any`/`not` over `file`, `dep`, `fact`, `pack`, `rule`, `role`, `env`), reused by every kind, with the evaluation time stated by the kind (plan-time for pack/context/capability/offer, run-time for a rule's `when`).

### 2.3 Adapter: one concept with seven jobs

An adapter file (`schemas/adapter.schema.json`: 33 keys, 106 definitions) holds:

1. **Driver**: `ranges`, `verified`, `usage`, `direct`, `codes`, `version_args` (`spec/16-tool-adapters.md:24-39`).
2. **Locator**: `runner`, `environment`, `packages`, `path_names`, `pick`, `named`, `run_by`, `label`, `present`.
3. **Config**: `config.places`, `forge_config`, `switch_off`.
4. **Auditor**: `audit`.
5. **Reader**: `findings`, `diagnostics`.
6. **Supply**: `pinned`, `fallback`, `provision`, `session_path`.
7. **Command model for the guard**: `commands`. An adapter with only this "is a command Forge neither runs nor finds… no tool of the registry" (`spec/16-tool-adapters.md:41`, `spec/09-guard-and-review.md:101`). So `git.yaml`, `pip.yaml` and `coreutils.yaml` are "adapters" that adapt nothing.
8. **Servers**: `types_engine`, `lsp`, `mcp` (Serena), `engine`.

The guard's knowledge of `git` and `sudo` lives in "tool adapters". That surprises anyone who has not read §9.7. **Proposed:** keep one file per tool, but name its sections in the docs as facets (driver, config, audit, reader, supply, command model, server), and let a file with only a command model be called a **command file** (`commands/<name>.yaml`), not an adapter.

### 2.4 Conflicting statements

| # | Statement A | Statement B | Verdict |
|---|---|---|---|
| C1 | "Files the project owns (tool configs, `package.json`, `pyproject.toml`…) are audited, never written; `forge init` creates missing tool configs once" (`spec/01-principles.md:18`). Docs: "Forge never edits a tool config: when the audit fails, `forge status` prints the snippet to add" (`docs/…/lifecycle/apply.mdx:27`); "Audits, never edits… tells you the snippet to add" (`docs/…/index.mdx:45-46`); introduction principle 2 (`introduction.mdx:30`). | §4.2 *Included*: "Adds the one key that includes Forge's file… or creates the config… ty's… gets the project rules' levels in its `rules` table" (`spec/04-ownership.md:29`). Offers edit `pyproject.toml`, `.npmrc`, `package.json` and Vitest/Jest configs (`spec/03-forge-cli.md:90-103`). "There is no config to add" (`spec/11-audits.md:57`). `configuration.mdx:38`, `maintenance.mdx:22-26`. | Principle 11 is obsolete; the docs carry both stories. Restate it as "Forge writes the project's files only through an include line it owns, or an offer the person accepts." |
| C2 | Principle 13: "Enforce in the closest native place: the project's own tools, then ast-grep, then Claude Code permissions and sandbox, then hooks" (`spec/01-principles.md:20`). | CONTRIBUTING:64: "tool, ast-grep, grep, check, permission, guard"; rule-targets docs: tool, ast-grep, grep, keys, files, check, guard, permission, sandbox (`rule-targets.mdx:12-22`); §9.6 prefers `via: hook` over settings so that the agent gets a reason. | Three orders; principle 13 ranks permissions above hooks while §9.6 ranks hooks above settings. |
| C3 | `forge.yaml` "`forge: "0.5"`" (`spec/05-inputs.md:226`) | "`forge: "0.6"`" (`configuration.mdx:11`); Cargo `0.6.0-dev`; lock example `forge = "0.6.0"` (`spec/12-lock.md:7`) | Spec drift. |
| C4 | "A project turns an offer off with `forge.yaml`'s `disable`" (`spec/03-forge-cli.md:74`) | `forge.yaml` keys: `forge, packs, enforce, files, accept, docker, python` (`schemas/forge.schema.json`); §5.5/§5.6 say `enforce` (`spec/05-inputs.md:262,270`) | §3.5 is obsolete. |
| C5 | `forge status` prints `Disabled:` (`spec/03-forge-cli.md:122`); explain prints `Disabled here:` (`spec/20-capabilities.md:66`) | Code prints `Off:` and `Off here:` (`crates/forge-cli/src/project/status.rs:281,474,541`); §6.1 says `Off:` (`spec/06-rules.md:51`) | Spec drift. |
| C6 | README: `forge check` "Exit 0 passed, 1 failed, 3 unverified, 4 advice only" (`README.md:35`) | Spec: 0, 1, 2 (could not run), 4 (`spec/10-check.md:27-33`); no exit 3 in `crates/forge-cli` or `forge-check` | README drift. |
| C7 | §4.2: a lock naming an owned file "outside `.claude/rules/forge-*.md`, `.forge/tools/` and git's pre-commit hook… is refused as a whole" (`spec/04-ownership.md:34`); §12: `[files]` "lists the rules files and… git's pre-commit hook" (`spec/12-lock.md:46`) | The snapshot lock records `.serena/.gitignore`, `.serena/project.yml` and `.forge/tools/ruff.toml` in `[files]` (`crates/forge-cli/tests/snapshots/apply__fastapi-app.snap:475-478`) | Spec drift (§4.2 Owned row and §12). |
| C8 | Hook entries, project level (`spec/07-generated-output.md:43-60`) | The same table in §8.2 adds six `moment` entries (`spec/08-hooks.md:37-42`) | Duplicate table, one copy stale. |
| C9 | `<cache>/path/`: "`uv` and `uvx`, symlinks to the pinned uv" (`spec/17-tool-provisioning.md:14,18`) | `<cache>/path/<tool>/`, one directory per tool (`spec/17-tool-provisioning.md:96`; `spec/04-ownership.md:48`); §9.3 says `<cache>/path` (`spec/09-guard-and-review.md:57`, citing "§8.2", which is wrong) | Internal drift after commit `5c412018`. |
| C10 | `forge test` "has no Rust counterpart yet, and tool-target audits run only in `forge status`" (`spec/13-packs-and-rules/README.md`, Tests) | `forge test` is specified (`spec/03-forge-cli.md:22`) and implemented (`crates/forge-cli/src/test_cmd.rs`) | Stale. |
| C11 | Capabilities are asked "on each prompt" (`guide/capabilities.mdx:18,36`; `lifecycle/session.mdx:12`) | Asked at seven moments: plan approval, subagent start, task start, a failed command… (`spec/20-capabilities.md:110-160`); the consent text names them (`spec/20-capabilities.md:88`) | Docs drift. |
| C12 | `forge_release <name> <var>` "a helper asks the engine for it" (`writing-packs.mdx:120`) | Not in `MACHINERY` (`crates/forge-packs/src/machinery.rs:7-28`); the spec uses `forge_pinned` (`spec/06-rules.md:410`) | Dead API in the docs. |
| C13 | rule-targets cites `packs/python/rules/no-bare-except.yaml` (`rule-targets.mdx:31`) | The file was deleted when rules were regrouped per tool (`a03bdc8f`, `e0877272`) | Dead reference. |
| C14 | §13.1: "**Detected by** renders the pack's `detect` (§5.1)"; "**Context**… (§5.1)"; "`sandbox`: a user-level sandbox setting" (`spec/13-packs-and-rules/README.md` §13.1) | detect is §5.3, context §5.2/§5.4; project-level sandbox entries go to `settings.local.json` (`spec/07-generated-output.md:35`) | Stale cross-references. |
| C15 | §3.1 "the launcher (§3.3)" (`spec/03-forge-cli.md:6`); §12 "drift (§3.3)" (`spec/12-lock.md:46`) | The launcher is §3.4; drift is described in §3.3's bullets and §3.6 | Numbering drift. |
| C16 | §5.1 lists the validated schemas as pack, rule, capability, role, offer, forge (`spec/05-inputs.md:10`) | `schemas/` also has adapter and language; there is no schema for `ecosystem.yaml`, `builtins/*.yaml`, `moments.yaml` or `test-blocks.yaml` | Incomplete. |
| C17 | "A project config that switches off a code a **project** rule requires is a conflict: `forge check` fails on it" (`spec/notes/enforcement-proposal.md:50-51`, status "implemented") | "a setting that turns a project rule's code off is the project's, and the audit reports it" (`spec/04-ownership.md:29`; `spec/11-audits.md:3,22`; `configuration.mdx:40`) | The note contradicts the spec. |
| C18 | Introduction principles: 6, including "Success is silent" (`introduction.mdx:27-34`) | Spec principles: 14, with no "silent success" (`spec/01-principles.md`) | Two lists. |
| C19 | Rule examples are required: "`every_built_in_rule_has_examples`" (`spec/13-packs-and-rules/README.md` Tests) | "A rule of `tool` targets only has no examples" (`spec/06-rules.md:472`); "Only checks that need a whole project… may go without examples" (`writing-packs.mdx:213`) | Three statements of the rule. |
| C20 | The accept example `change: "biome.json: linter.rules… error -> warn"` (`configuration.mdx:21`) | The `<path>: <message>` form is "a form… that earlier releases wrote" (`spec/10-check.md:111`) | The docs example uses the legacy form. |
| C21 | `docs/index.mdx:46` lists the audited tools as "Biome, ruff, ty and tsc" | ESLint and oxlint are audited too (`spec/11-audits.md:12-14`) | Stale. |
| C22 | §8.4 numbers two steps "3." (`spec/08-hooks.md:108-109`) | | Typo. |

### 2.5 Concepts used but never defined

- **Kind** (the umbrella for rule, capability, context, offer, role…): never named; see §1.3.
- **Place**: used about 118 times in the spec and never given a definition line of its own.
- **Plan / planning** ("plans the setup", "the plan", "a plan of the repository", `spec/03-forge-cli.md:16`, `spec/08-hooks.md:68`): a central internal concept with no section.
- **Rule set** (`spec/12-lock.md:44`): defined only as a hash.
- **Convention** versus **norm** versus **rule**: the context "states norms" (`spec/05-inputs.md:221`); the notes call a rule "a named convention"; `off` "turns the convention off" (`spec/05-inputs.md:260`). Three words for what a rule protects.
- **Setup** ("the project's setup", the Note kind `setup`, the offer `stage: setup`, the `keys` target's `setup`, "Setup:" in status): used for four things, defined for none.
- **Turn snapshot**: defined in hooks §8.5 and checker §10.2, but never on the docs site (0 mentions).
- **Plain-scripts project** (`spec/11-audits.md:12`, `spec/05-inputs.md:147`): a recurring special case without a definition.

### 2.6 Dead or obsolete concepts still documented

| Item | Where | Why dead |
|---|---|---|
| Migration from the TypeScript Forge | `spec/19-migration-from-typescript.md` (all); `README.md:40`; `docs/…/getting-started.mdx:43`; `--force`/`--yes` descriptions (`spec/03-forge-cli.md:40,42`; `project/mod.rs:46`); `init` refusal wording (`spec/03-forge-cli.md:15`); drift line (`spec/03-forge-cli.md:126`); `crates/forge-cli/tests/fixtures/old-layout` | The no-backward-compat stance (no users yet). §19.3 is useful history for former 0.5 pack authors, who number zero. |
| "Helpers" | see §1.6 | Replaced by machinery and extensions. |
| `spec/notes/builtins-assessment.md` (1,145 lines), `engine-audit.md`, `enforcement-proposal.md` | `spec/notes/` | Stage logs with obsolete crate names (`forge-builtins-data`, `forge-builtins-code`, `forge-builtins-infra`, `builtins-assessment.md:987-1035`) and line numbers pinned to old commits. They read as normative because they sit in `spec/`. |
| `forge_release` | `writing-packs.mdx:120` | Does not exist. |
| Per-code tool rules (`no-bare-except`, the one-code `no-explicit-any` example) | `rule-targets.mdx:31`, `spec/06-rules.md:492-510`, `spec/11-audits.md` examples | Superseded by "one rule per tool config" (2026-12-05). |
| `forge packs dump --json` | `lib.rs:96-99` ("the only format so far") | A no-op flag. |
| `Disabled` wording, the `disable` key | C4, C5 | Renamed to `off` / `enforce`. |

---

## 3. Documentation structure against Diátaxis

### 3.1 What exists

| Set | Size | Diátaxis type (actual) |
|---|---|---|
| `README.md` | 78 lines | Quickstart and reference mix: install, a command table, layout, pack format, development. |
| `CONTRIBUTING.md` | 87 lines | How-to (recipes) and a reference map ("where things live"). Good. |
| `SPECS.md` + `spec/` | about 81k words | Normative reference with embedded explanation (rationale, "Why 2.1.295"), test inventories, benchmark measurements, implementation names (`forge_core::text::failure`, `Checker::format_files`), and change history ("Reads were refused before; in the benchmark's runs that refused 14 calls", `spec/09-guard-and-review.md:43`; "15 of the 24 lint findings…", `spec/08-hooks.md:155`). |
| `spec/notes/` | about 1.5k lines | Design logs and decision records (explanation/history). |
| docs `guide/` | 5 pages | introduction = explanation; getting-started = how-to/quickstart; configuration = reference plus how-to; user-level = reference stub (10 lines); capabilities = explanation, reference and how-to ("Setting it up"). |
| docs `lifecycle/` | 6 pages | Explanation of runtime behaviour, with reference fragments (exit codes, env vars) and one how-to (the CI snippet). |
| docs `packs/` | generated | Reference (good: generated from the loader). |
| docs `contributing/` | 6 pages | Reference-heavy (rule-targets, adapters, ecosystems, offers) with explanation; adapters has the one tutorial-like section, "Write your first adapter" (`adapters.mdx:656`). |
| docs `reference/` | CLI and schemas, generated | Reference (good). |

### 3.2 What is mixed

- **The spec is the only full reference, and it is not on the site.** The site's contributing pages re-explain spec content in friendlier words, and they drift from it (C11–C13, C20). There are two sources of truth for authors, and the friendlier one is the stale one.
- **Spec chapters are ordered by implementation, not by concept.** Offers sit in "Forge CLI §3.5". File roles sit in "Code questions §15.4". Languages sit in "Rules §6.1". Builtin data sits in "Rules §6.4". Serena and the LSP hub sit in "Tool provisioning §17.8". Behaviour rules are split between "Rules §6.2" and "Hooks §8.6". Facts sit in "Inputs §5.4". A reader looking for "roles" would not open "Code questions".
- **Duplicated tables in the spec:** the hook entries (§7.3 and §8.2), the internals refusal (§1.6, §4.4, §9.3), Finding and Note (§1.1, §8.1, §10.9), and the `enforce` decisions (§5.5 and the notes).
- **Docs pages mix types.** `guide/configuration.mdx` is reference (the forge.yaml schema), how-to (adapt a rule, be stricter than your team) and explanation (where tool settings go). `guide/capabilities.mdx` covers concept, privacy disclosure, setup steps and status output. `lifecycle/stop.mdx` explains the steps, and `lifecycle/commit-ci.mdx` gives the CI how-to.

### 3.3 What is missing

- **Tutorial (none):** for example, "Your first 15 minutes": apply Forge to a sample FastAPI repository, watch a guard deny, watch Stop block on a lint, accept a finding, turn a rule off. The `fixtures/samples/` and the docs' `SessionFork` component are ready-made material for this.
- **How-tos (task-based, mostly absent):** turn off a rule or pack; enforce a rule only for yourself; accept a finding; adapt a built-in rule; write a project rule and test it with `forge test`; add a capability; set Forge up in CI; use it in a monorepo; understand "not enforced here" and fix it; troubleshoot a hook that blocks; remove Forge; run Forge headless (`claude -p`, the reviewer).
- **Explanation:** a concept page with the model and a glossary; "why hooks, not prompts"; "who reads what" (Finding, Note, Capability); "the turn and the change"; "how Forge decides what is enforced here"; "what Forge writes, and why" (the ownership table of §4.2 is the best explanation in the repository and is absent from the site).
- **Reference on the site:** the rule-file reference (the spec's §6 in readable form), forge.yaml (only a schema page), the lock, env vars (`spec/08-hooks.md:209-228`), notes and their kinds, `forge status` sections, exit codes in one place.
- **Undocumented on the site:** behaviour rules (`history`, `once`), `after_edit`, `scope.scratch`/`scope.paths`, `notes:`, drift (1 mention), the turn snapshot (0), `.forge/adapters`, `.forge/builtins`, `.forge/offers`, `.forge/roles`, `test-blocks.yaml`, `import-names.yaml`, `models.tsv`-style tables, the four CLI commands missing from the README (`test`, `use`, `packs dump`, `packs lint`).

### 3.4 Style

The spec's house style ("each sentence states what Forge does") turns every edge case into a clause of one sentence. That makes it precise for implementers and opaque for newcomers: §3.5's offers paragraph (848 words) defines conditions, steps, ten action kinds, two offer actions with their own sub-vocabulary, and texts, all in one paragraph. The docs inherit the same sentence style (`writing-packs.mdx:101,109,120` are 150–250-word lines).

---

## 4. Proposed concept model

### 4.1 Design principles for the model

1. **One word, one meaning**, checked by a glossary lint (the content-lint machinery already exists).
2. **Seven core concepts** a user must learn; everything else is a detail of one of them.
3. **Name by role, not by mechanism.** "Norms" rather than "context items". "Selection" rather than "capability engine".
4. **The owner's settled principles stay structural:** rules are decided only by deterministic facts; capabilities may be selected by a model but never enforce; the engine holds no domain content.

### 4.2 The core concepts

| # | Concept | One-sentence definition | Absorbs (today's names) |
|---|---|---|---|
| 1 | **Pack** | A named, detectable bundle of content about one technology, active in a project when its activation conditions hold. | pack, child pack, `requires`, `detect`, level, built-in/local pack, init templates, pack settings |
| 2 | **Rule** | A convention the project holds, decided only by deterministic facts, with the enforcement mechanisms that check it and the tests that prove it. | rule, target, mode, stand-in, scope, gates, `review`, `history`/`once` (as the *behaviour* enforcement), `after_edit` (as the *sync* enforcement), deprecated, examples |
| 3 | **Norm** | Text every session of the project reads while a pack is active: what is true here, never what is checked. | context, context item, rules files |
| 4 | **Capability** | A procedure or tool the agent can use, given only when the task needs it; it enforces and grants nothing. | capability, deliver, relevant, yields_to, moments, capability engine, digest, gates |
| 5 | **Setup** | A change to the project's own files that Forge proposes and the person accepts once, after which the files are the project's. | offer, offer action, init templates, the `.forge/tools` include line, the commit-time check offer |
| 6 | **Tool** | An external program Forge finds or supplies, drives through versioned operations, reads output from, and audits configuration of. | adapter (driver, locator, config, audit, reader), provisioning/pins, types engine server, MCP/LSP servers |
| 7 | **Project facts** | What Forge reads from the repository (and, explicitly marked, from the machine) to decide what applies where. | ecosystem, fact, signal, dependency source, lock reader, workspace, place → **unit**, language, file role |

Cross-cutting runtime concepts, which are not things an author writes:

| Concept | Definition | Absorbs |
|---|---|---|
| **Decision** | Who a rule (or capability, or setup) applies to: `project`, `personal` or `off` (with a reason). | enforce, undecided, "just me", tool_off (as a *pack* decision), accept (as a *finding* decision) |
| **Change** | What a run judges: the turn, the staged commit, the branch, or the whole project, compared with its base. | turn snapshot, base, branch base, `--changed/--since/--all/--turn`, attribution |
| **Output** | Every message has one reader: a **finding** (the agent; advice is a finding that does not block), a **note** (the person), or a **capability** (the agent, before work). | Finding, Advice, Note kinds |
| **Session hooks** | The points in Claude Code's lifecycle where Forge acts. | hook events, guard, post-edit, Stop, reviewer, moments |

### 4.3 Relationships

```
                         ┌──────────────────────── Project facts ─────────────────────────┐
                         │ ecosystems · facts (repo | machine) · units (root, packages)   │
                         │ languages · file roles · dependencies                          │
                         └──────────────┬─────────────────────────────┬───────────────────┘
                                        │ conditions (one schema)      │ resolves files
                                        ▼                              ▼
  forge.yaml ── Decision ──▶ ┌─────────────────────────── Pack ───────────────────────────┐
  (project / personal / off) │  activation: Condition        tree: language → framework   │
  accept ── on findings      │                                                            │
                             │  Norms ─────────────▶ context files (.claude/rules/…)       │
                             │  Rules ─┬─ enforcement: lint-tool | pattern | text |        │
                             │         │   config-keys | file-change | run | command-guard │
                             │         │   | permission | sandbox | behaviour | sync      │
                             │         └─ tests (should_match / should_not_match)         │
                             │  Capabilities ─▶ selected at triggers ─▶ agent              │
                             │  Setups ───────▶ proposed at apply ─▶ project's own files   │
                             │  Tools (adapters) ◀── used by rules, setups, capabilities   │
                             │  Tables (data) ◀── read by extensions / readers             │
                             └──────────────┬─────────────────────────────────────────────┘
                                            │ forge apply (plan → write → lock)
                                            ▼
             ┌──────────── Session hooks ────────────┐        ┌──── forge check ────┐
             │ start · prompt · tool call (guard,    │        │ commit · PR · full  │
             │ permissions) · after edit · Stop      │ ─same─ │ report              │
             └──────────────┬────────────────────────┘ checks └──────────┬──────────┘
                            ▼                                            ▼
                Output: finding (agent) · note (person) · capability (agent)
```

### 4.4 Rename / merge / demote table

| Today | Proposed | Action | Why |
|---|---|---|---|
| context item, `context:` | **norm**, `norms:` | rename | Frees "context"; says what it is. |
| rules files | **norms files** in prose (path unchanged) | rename (prose only) | Stops the rule/rules-file confusion. |
| local pack / local rule / `.forge/packs` | **project pack / project rule** (`.forge/` stays) | rename | Frees "local". |
| enforce `local`, "(just me)", `.forge/local/` | **`personal`**, `.forge/personal/` | rename | Same. |
| `--local` | `--settings-local` | rename | Same. |
| target | **enforcement** (`enforce:` already says it) | rename in prose | "Target" is opaque. |
| `check` target | **`run`** | rename | Frees "check". |
| guard `check:` | **`decider:`** | rename | Same. |
| check stage | **phase** | rename | Frees "stage". |
| offer, offer action | **setup**, setup action | rename | "Offer" names the UI, not the thing. |
| builtin (function) | **function** (engine function / pack extension) | rename | Frees "builtin". |
| builtin data, `builtins/` | **tables**, `tables/` | rename | It is data. |
| built-in pack | **bundled pack** | rename | |
| types engine, `forge engine`, `FORGE_ENGINE` | **type service** (`forge types`, `FORGE_TYPES`) | rename | Frees "engine". |
| capability engine | **capability selector** (TypeSafe Jev) | rename | Same. |
| moment, `lifecycle/moments.yaml` | **trigger**, engine data `triggers.yaml` | rename | Frees "moment" and "lifecycle". |
| adapter `runner` | adapter `source` | rename | Frees "runner". |
| ecosystem `launchers` | `tool_runs` | rename | Frees "launcher". |
| place | **unit** (root / package) | define once | |
| `--all` "audit" | **full report** | rename | Frees "audit". |
| rule/capability `examples` | **`tests`** | rename before the Examples kind exists | Frees "examples". |
| Note kind `environment` | `machine` | rename | |
| config ratchet | keep as a rule name; explain as "keys rules that refuse loosening" | demote | Not a concept. |
| stand-in | detail of the lint-tool enforcement | demote | |
| helpers | delete the word | remove | Obsolete. |
| machinery, extension | engine functions / pack extensions | keep, under "function" | |
| command grammar in adapters | **command model**; a command-only file → `commands/<name>.yaml` | split | An adapter that adapts nothing. |
| `history`/`once` "behaviour rule" | enforcement kind `behaviour` (rule-level `history` stays) | reframe | Fits the enforcement list. |
| `after_edit` | enforcement kind `sync` | reframe | Same. |
| `tool_off` | a pack-level **decision** on a tool code | reframe | One "off" story. |
| 7+ condition dialects | one **Condition** schema | merge | §2.2. |
| init templates + offers + `.forge/tools` | all under **Setup** | merge (concept) | One answer to "when does Forge touch my files". |
| Serena / MCP / LSP | facet of **Tool** ("servers"), documented with its rule `code/use-serena` | regroup | Today under "provisioning". |
| §19 migration | delete | remove | No users. |
| `spec/notes/` | move to `design/` (or ADRs) | move | Not normative. |
| `forge packs dump --json` | drop the flag, or add a second format | clean up | No-op. |

### 4.5 Proposed glossary (about 40 entries, one line each)

- **Accept**: record in `forge.yaml` that one finding of one rule (by file or text) is intended.
- **Activation**: the condition under which a pack is active in a project.
- **Advice**: a finding that informs but never blocks on its own.
- **Audit**: running a lint tool on a rule's tests with the project's config, to see whether the config enforces the rule.
- **Bundled pack**: a pack shipped inside the binary.
- **Capability**: a procedure or tool the agent may use, given only when the task needs it.
- **Capability selector**: the external service (TypeSafe Jev) that decides at each trigger which capabilities are relevant.
- **Change**: the files a run judges, compared with their base.
- **Command model**: what the Bash guard knows of a command's options and subcommands.
- **Condition**: the single expression language for activation, gates and setup applicability.
- **Decision**: per rule, `project`, `personal` or `off`.
- **Drift**: a file Forge owns that changed since the last apply.
- **Enforcement**: one way a rule is checked (lint-tool, pattern, text, config-keys, file-change, run, command-guard, permission, sandbox, behaviour, sync).
- **Extension**: Rust code a bundled pack declares, callable from a `run` enforcement.
- **Fact**: a named value read from the project (repo fact) or the machine (machine fact).
- **File role**: a named set of files (`@python-tests`) with defaults the tool's config and `forge.yaml` can change.
- **Finding**: a problem in the agent's change that it can fix, as `path:line message`.
- **Full report**: `forge check --all`; every rule on every file.
- **Guard**: the decision on a Bash command before it runs.
- **Hook**: the Claude Code event entry through which Forge acts.
- **Language**: the files, grammar and type service of one programming language.
- **Level**: `user` (machine-wide) or `project` (one repository).
- **Lock**: `forge.lock`, the record of what apply wrote and which Forge version runs.
- **Norm**: text the agent reads every session while a pack is active.
- **Note**: a message for the person (missing tool, not enforced, machine, Forge failure); it never reaches the agent and never blocks.
- **Operation**: a named action a tool adapter maps to the arguments of each release.
- **Pack**: a detectable bundle of norms, rules, capabilities, setups, tools and tables for one technology.
- **Personal**: the decision that a rule binds only the person who takes it.
- **Phase**: when a `run` enforcement runs: format, lint, codegen, typecheck, migration, test.
- **Pin**: the exact release of a tool Forge supplies, with its checksum.
- **Project pack / project rule**: a pack or rule in the repository's `.forge/`.
- **Reviewer**: the subagent that answers an ask when no person is there.
- **Rule**: a convention, decided by deterministic facts, with its enforcements and tests.
- **Setup**: a change Forge proposes to the project's own files; once accepted, the files are the project's.
- **Table**: data a bundled pack ships for its extensions or readers, replaceable by the project.
- **Tests (of a rule or capability)**: inputs that must and must not trigger it.
- **Tool**: an external program with an adapter: how to find, run, read, audit and supply it.
- **Trigger**: a session event at which capabilities are selected (prompt, plan approved, task start, …).
- **Turn**: from a prompt to the stop Forge lets through; what the Stop check judges.
- **Type service**: the per-repository daemon that answers type questions about code (ty, the project's TypeScript).
- **Unit**: the repository root or a workspace package, each with its own facts.

### 4.6 Proposed documentation information architecture

```
docs site
├── Start here
│   ├── What Forge is (1 page: the 7 concepts, the diagram, who reads what)        [explanation]
│   ├── Tutorial: Forge on a sample app in 15 minutes                               [tutorial]
│   │     apply → guard deny → Stop blocks on lint → fix → accept → turn a rule off
│   └── Install                                                                     [how-to]
├── Use Forge (how-to, one task per page)
│   ├── Set up a repository · Set up your machine (--user)
│   ├── Decide who a rule applies to (project / personal / off)
│   ├── Accept a finding · Adapt a bundled rule · Write a project rule and test it
│   ├── Run Forge in CI · Use it in a monorepo · Use it headless (claude -p, reviewer)
│   ├── Read forge status ("not enforced here", drift, notes) · Troubleshoot a blocking hook
│   └── Remove Forge
├── Write packs (how-to + tutorial for authors)
│   ├── Tutorial: your first pack (one norm, one pattern rule, one capability)
│   ├── Choose an enforcement (decision table) · Add a tool (adapter) · Add a setup
│   └── Add a language or ecosystem (engine contributors)
├── Concepts (explanation)
│   ├── Packs and activation · Rules and enforcements · Norms · Capabilities and selection
│   ├── Setups: when Forge touches your files (ownership table from spec §4.2)
│   ├── Tools: finding, running, auditing, supplying · Project facts and units
│   ├── The session: turn, change, attribution, Stop · Outputs: findings, notes, capabilities
│   └── Principles (one list, the spec's)
├── Reference (generated wherever possible)
│   ├── CLI (generated) · Exit codes · Environment variables
│   ├── File formats: forge.yaml · pack.yaml · rule · capability · setup · adapter · role
│   │                language · ecosystem (add a schema) · tables      (schema + prose from spec)
│   ├── Enforcement kinds (one page each) · Conditions · Command model
│   ├── Generated files: lock, hook entries, settings entries, layout
│   ├── Packs, rules, capabilities (generated) · Glossary
└── Design (not normative): spec/notes → ADRs, history
```

And in the repository:

- `spec/` stays the normative source, **reordered by concept**: pack → facts → rules → enforcement kinds → norms → capabilities → setups → tools → runtime (hooks, check, guard) → outputs → files written → distribution. Each chapter gets a short definition block at the top, each long paragraph is split into a field table, and the rationale, measurements and history move out to `design/`.
- Spec tables that duplicate generated data (the hook entries, adapter tables) are rendered from code once, in one place. The §13, §16.4 and §17.2 generators already show the pattern; extend it to §7.3/§8.2.
- One drift test for docs: every `packs/…` path and every rule id in `docs/` and `spec/` must exist (the two `rg` loops used for this audit found 2 dangling references in under a second), and every CLI flag in `README.md` must exist in clap.
- The README shrinks to: what Forge is (3 sentences, the 7 concepts), install, the two `apply` lines, and links to the site.

---

## 5. Quick wins (in order of effort)

1. Fix C3–C16 and C18–C22 (text-only edits).
2. Delete §19 and its mentions, the "helpers" wording, `forge_release`, and the `no-bare-except` reference; move `spec/notes/` out of `spec/`.
3. Resolve C1 (principle 11 versus Included/offers) in the spec, then align `lifecycle/apply.mdx`, `index.mdx` and `introduction.mdx`.
4. Add a glossary page and a "What Forge is" concept page with the diagram.
5. Rename the worst overloads first: `local` → `personal` (decision), "rules files" → norms files in prose, `builtins/` → `tables/`, `check` target → `run`, moments → triggers, rule/capability `examples` → `tests`. No-backward-compat makes this cheap now.
6. Add the docs drift test, and the README-flag test.
7. Unify the condition languages (one schema).
8. Split the command-only adapters out of `adapters/`.
9. Restructure the site per §4.6; write the tutorial on `fixtures/samples/fastapi-app`.
