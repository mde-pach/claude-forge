# forge-hooks

Layer 5 of Forge: **the session** (spec chapter 09). `forge hook <event>` hands Claude Code's JSON to this crate,
which answers one event and exits.

## API

```rust
let engine = Engine { inventory, ecosystems, registry, units, forge };   // the composition root's code and ports
let input = HookInput { level: Level::Project, event: "pre-tool", stdin: &stdin, launcher: launcher_note.as_ref() };
let out: Emitted = forge_hooks::run(&world, engine, input);
// print out.stdout / out.stderr, exit with out.code (2 only for a post-tool-types wake)
```

- `Engine`: what forge-cli compiles in. `inventory` (pack loading), `ecosystems` (forge-model's `EcosystemCode`),
  `registry` (pack extensions), `units` (a `UnitViewsOf` factory giving forge-check's `UnitViews` for a set of
  facts) and `forge` (this executable, which starts `forge serve types <unit>`). The engine functions are built
  here from forge-check's `Engine`.
- `HookInput`: the entry's level (`project` or `user`), the event word, stdin, and the version launcher's note when
  it ran this Forge instead of the pinned one (forge-launcher's `LauncherNote::to_note()`). SessionStart shows that
  note's text as its message (09.30); the composition root records the note itself.
- `Settings::of(&world, launcher)`, `Budgets::SPEC`: chapter 09's environment rows and budget table.
- `NoteStore::{of_repo, of_user}` with `read`/`take`: the one reader of the notes file hooks record
  (`<state>/<repo-id>/notes/hooks.json`, `<state>/user/notes/hooks.json`; 09 Formats "Notes file"). `forge status`
  and `forge apply` call `take` (read and clear, 11.9).

## Flow of one call

1. `wire::parse` reads the input once into an `Envelope` (`event.rs`: `EventName`, `HookEvent`, `Call`, `Tool`,
   `Actor`). `wire` is the only module that knows Claude Code's JSON; `wire::render` writes the response.
2. `scope::resolve` finds the project of the call (`forge.lock`, else `forge.yaml`, under the git toplevel), whether
   each level is applied, which level holds the duties (09 "Deferral rule"), the session store and the notes file.
3. The session store (`store.rs`) is read once. One file per item (`turn.json`, `reviews.json`, `verdicts.json`,
   `reviewers.json`, `told.json`, `behaviour.json`, `held.json`, `mirror.json` with `mirror/`, `norms.json`, `bash/`, `bases/`),
   private, written atomically,
   under one file lock. Quick events hold the lock while deciding. `post-tool`, `post-tool-types`, `stop` and
   `session-start` decide unlocked and apply their effects under the lock.
4. `decide::decide(&Ctx) -> Decision { response, effects }` is pure per event (`decide/`: `events.rs`, `pre.rs`,
   `agents.rs` for the reviewer and permissions, `stop.rs`). It reads the world only through the narrow `Ports`
   trait.
5. `runtime/` implements the ports and performs the effects. The catalog, configs, facts and plan are built lazily
   at most once per process (`planning.rs`), and the hook cache (`cache.rs`, keyed by a fingerprint of the records,
   `forge.yaml`, the personal file, `.forge/`, the packaging files and the files the conditions matched, and stale
   when a repository file newly matches a condition's glob) answers most calls without them. It also carries the
   `config` notes of `forge.yaml` (07.13), every pack's holding norms (for the norm updates of 05.11–05.13, told once
   per session from `norms.json`, retractions first) and the exposed tools (06.101: the pinned tools an active rule
   calls, or whose `expose.when` holds). Runs go
   through forge-check (`checks.rs`) with the turn's approved test edits; a turn-end run may download tools, an
   after-edit run never does. Capabilities go through forge-capabilities, and only when a trigger reads the event;
   their available gate counts a tool as "of an active pack" when the plan has its pack active in the root unit
   (05.18). The type service (`types.rs`) is registered with at SessionStart (started detached under its start lock
   when none answers, then waited for and registered within the start budget), told a new turn's changed files,
   asked after an edit, and left at SessionEnd.
6. A panic or failure inside becomes a `forge-failure` note (`notes/hooks.json`) and no opinion.

State machines: `turn.rs` (`Turn::{None, Open, Ended}`, `on_person_prompt`, `on_stop` for 09.69–09.77) and
`review.rs` (`ReviewState::{Waiting, Running, Closing}`, the ask key, the reviewer's prompt and answer).
`snapshot.rs` holds the git side: the turn base with its copies, the SessionStart summary, and the per-call Bash
trees in a private index and object directory.

## After an edit

- `pre-tool`: the test-edit ask (09.50) compares the edit's resulting text (Write's content, Edit's and MultiEdit's
  replacements, `EditChange` from the wire) with the turn's base by forge-check's `TestBlocks`, for a file an active
  rule running `test-edits` judges; it joins the policies' verdicts under the one precedence. An edit tool's write
  outside the repository mirrors the file's content first (`mirror.json`, once per turn, 09.60).
- `post-tool`: the call's tests changed against the base are approved for the turn (`turn.json`'s `approved`,
  09.51) before its after-edit run, which gets them as forge-check's `ApprovedTests` (so does Stop). A file written
  outside the repository is judged by an `outside` or `scratch` after-edit run against its mirrored copy. A
  command's changed files are kept (`BashSnap::Changed`) for the call's `post-tool-types` when the plan has a type
  check.
- `post-tool-types` (09.66–09.68): the call's files (waited for from `post-tool` for a command) whose active
  `typecheck` run is of a language a type-service tool serves are asked of the unit's running service
  (`diagnostics`, against base copies written under the store's `types/` for the call), never started; new errors
  wake the agent (stderr, exit 2). `claude -p` without streamed input (an ancestor's command line, through `ps`)
  answers at once unless `FORGE_EDIT_TYPECHECK=always`.
