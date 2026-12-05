# forge-hooks

Layer 5 of Forge: **the session** (spec chapter 09). `forge hook <event>` hands Claude Code's JSON to this crate,
which answers one event and exits.

## API

```rust
let engine = Engine { inventory, ecosystems, registry, units, forge };   // the composition root's code and ports
let out: Emitted = forge_hooks::run(&world, engine, Level::Project, "pre-tool", &stdin);
// print out.stdout / out.stderr, exit with out.code (always 0 today)
```

- `Engine`: what forge-cli compiles in. `inventory` (pack loading), `ecosystems` (forge-model's `EcosystemCode`),
  `registry` (pack extensions), `units` (a `UnitViewsOf` factory giving forge-check's `UnitViews` for a set of
  facts) and `forge` (this executable, which starts `forge serve types <unit>`). The engine functions are built
  here from forge-check's `Engine`.
- `Level`: which entry runs (`project` or `user`, the hook entries' `--level`).
- `Settings::of(&world)`, `Budgets::SPEC`: chapter 09's environment rows and budget table.

## Flow of one call

1. `wire::parse` reads the input once into an `Envelope` (`event.rs`: `EventName`, `HookEvent`, `Call`, `Tool`,
   `Actor`). `wire` is the only module that knows Claude Code's JSON; `wire::render` writes the response.
2. `scope::resolve` finds the project of the call (`forge.lock`, else `forge.yaml`, under the git toplevel), whether
   each level is applied, which level holds the duties (09 "Deferral rule"), the session store and the notes file.
3. The session store (`store.rs`) is read once. One file per item (`turn.json`, `reviews.json`, `verdicts.json`,
   `reviewers.json`, `told.json`, `behaviour.json`, `held.json`, `bash/`, `bases/`), private, written atomically,
   under one file lock. Quick events hold the lock while deciding. `post-tool`, `post-tool-types`, `stop` and
   `session-start` decide unlocked and apply their effects under the lock.
4. `decide::decide(&Ctx) -> Decision { response, effects }` is pure per event (`decide/`: `events.rs`, `pre.rs`,
   `agents.rs` for the reviewer and permissions, `stop.rs`). It reads the world only through the narrow `Ports`
   trait.
5. `runtime/` implements the ports and performs the effects. The catalog, configs, facts and plan are built lazily
   at most once per process (`planning.rs`), and the hook cache (`cache.rs`, keyed by a fingerprint of the records,
   `forge.yaml`, the personal file, `.forge/` and the packaging files) answers most calls without them. Runs go
   through forge-check (`checks.rs`); a turn-end run may download tools, an after-edit run never does. Capabilities
   go through forge-capabilities, and only when a trigger reads the event. The type service is pinged, registered
   with, or started detached.
6. A panic or failure inside becomes a `forge-failure` note (`notes/hooks.json`) and no opinion.

State machines: `turn.rs` (`Turn::{None, Open, Ended}`, `on_person_prompt`, `on_stop` for 09.69–09.77) and
`review.rs` (`ReviewState::{Waiting, Running, Closing}`, the ask key, the reviewer's prompt and answer).
`snapshot.rs` holds the git side: the turn base with its copies, the SessionStart summary, and the per-call Bash
trees in a private index and object directory.

## Not done yet

- `post-tool-types` (09.66–09.68) answers no opinion. The test-edit approval (09.50, 09.51) is not done, so
  `ApprovedTests` stays empty. Files outside the repository (the 09.60 mirror) are not judged.
- At SessionStart a type service that does not answer is spawned but not registered (the next SessionStart
  registers).
- The capability gate's "not of an active pack" means "no tool spec in the catalog".
