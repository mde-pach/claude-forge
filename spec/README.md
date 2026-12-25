# Forge specification

This specification is normative: it states, in the present tense, what Forge does, and Forge is correct when it does
exactly this. Each chapter gives its **Definitions**, then numbered **behaviours** `NN.M`, each one observable fact,
then the **Formats** of the files it defines. A behaviour is proved by a test named after it, `sNN_M_<slug>`: in the
behaviour suite (`crates/forge-tests`), run through the `forge` binary and the hook protocol, or, for what the binary
cannot show (a fact of the repository itself, a pack file's refusal), in the tests of the crate that owns it. One that
cannot be observed from outside is listed, with the reason, in its chapter's test module. Terms mean what chapter 01's
glossary says; rationale lives in `design/adr/`, never here.

| Chapter | Summary |
|---|---|
| [01 Principles, concepts and glossary](01-principles.md) | The principles every chapter obeys, the concept model, the kinds a pack provides, and the one glossary. |
| [02 Packs](02-packs.md) | Pack layout and identity by path, nested composition, levels, replacements and project overrides, code entries, data, validation, `forge pack validate` and `forge pack test`. |
| [03 Conditions and project facts](03-conditions-and-facts.md) | The one `when:` condition and its evaluation times, repository files and globs, units, dependencies, facts and signals, languages, file roles and role markers, `ecosystem.yaml`. |
| [04 Rules and policies](04-rules-and-policies.md) | Rule files, scope, severity, the six enforcement kinds, actions, fixes, tests; policies: files and tools, commands and how a command line is read, sandbox, repeated calls, precedence. |
| [05 Norms, capabilities, catalogues, setups](05-norms-capabilities-setups.md) | Norms and norms files; capabilities, their gates, triggers, the capability selector and delivery, `forge use`; catalogues; setups and their actions, the include setup. |
| [06 Tools](06-tools.md) | Tool files, sources and resolution, versions and operations, invocation, codes, configs and layers, readers, provisioning, the tool-config audit, servers (type service and its relayed LSP clients, MCP). |
| [07 Decisions](07-decisions.md) | `forge.yaml`: pack selection, decisions (`project`, `personal`, `off`), the personal file, asking for decisions, accept entries, role changes, pack settings. |
| [08 Runs](08-runs.md) | Triggers and the run policy table, change and base, steps and phases, rule runs, writes and fixes, attribution, disposition, budgets, the action request/response contract. |
| [09 Session](09-session.md) | Hook entries and events, levels and duties, the session plan, each hook event, the turn, routing an ask, the reviewer, session state, failure, session budgets. |
| [10 Apply](10-apply.md) | Desired state, record and drift; settings entries, hook entries, tool configs, servers, the reviewer definition, the commit check; `forge diff`, `forge remove`, the user level. |
| [11 Outputs and the command line](11-outputs-and-cli.md) | Findings, notes and capabilities by reader, the one report model, the run report, the agent refusal, exit codes, every command, flag and environment variable. |
| [12 Distribution](12-distribution.md) | Releases and platforms, `install.sh`, npm and PyPI, the version launcher, downloading Forge, self update and `--upgrade`, the cache and state roots and their layout. |
