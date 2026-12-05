# forge-services

Layer 4 of Forge: supervised long-running servers (spec 06, "Servers"). There are three kinds: the **type service**
(one per unit), the **LSP hub** (one per repository and language), and **MCP servers** (one per session). They all
follow **one lifecycle** (06.114, R33) and are all started by `forge serve <server>` (R37). The crate holds no tool,
language or server name. Everything it runs comes from a tool's `serve` section, through the Catalog and
forge-tools.

## Modules

| Module | Owns |
|---|---|
| `lifecycle` | `State` (`absent`, `starting`, `ready`, `stale`, `failed`, `gave-up`, `disabled`), `Event`, and `Supervisor::step`, the one transition function. It returns `Effect`s (`Spawn`, `Stop`, `Note`, `Refuse`) and performs nothing. |
| `policy` | `SUPERVISION`, the one table (start wait 60 s, restart limit 5 in 5 min, retry after `failed` 30 s, idle stop 30 min, orphan check, stop grace). `WAITS` holds the clients' timeouts. |
| `server` | `ServerName` (`Types{unit}`, `Lsp{language}`, `Mcp{server}`) with its state-file stem and `forge serve` words. `Place` gives the socket (with the long-path fallback), the log, the start lock and the supervision record. `Fingerprint` is sha256 of Forge's version plus the configuration (06.121). |
| `start` | `Starter::ensure`: ping, replace a stale server, take the start lock, re-check, start `forge serve …` detached through core's `Proc`, then wait for the ready check. It records state in `<state>/<repo-id>/<server>.supervision.json`. `Starter::state` answers `forge status`, including `disabled` when `FORGE_SERVERS=off`. |
| `control` | `ping`/`stop`, which every socket server answers (JSON lines). The hub tells a control line from LSP by its first byte. |
| `socket`, `lock` | Socket address and `Bound` (refuses when a server already answers, detects orphaning), JSON-line `call`/`serve_lines`. `StartLock` is a lock directory holding a pid, taken over when that process is dead. |
| `child` | The `Spawner` port for long-lived piped children (see "Needs"). |
| `rpc`, `client` | The language-server client. Framing, `Protocol::{Lsp, Tsserver}`, and `Connection` (pipelined requests, server requests answered, shutdown). `LanguageClient` starts from the SDK's `ServerLaunch`: initialize handshake with `capabilities` and `configuration` (`{settings}`), documents shown with versions, pull diagnostics. |
| `launch` | `Resolution`: forge-tools' `choose` over launch candidates, turned into a command line or into the note's text (06.120, 06.123). |
| `types` | The type service. `config::prepare` builds the `TypesConfig` and its fingerprint, and both starters and the service use it. `service::serve` runs `forge serve types`. `client::TypesClient` handles ping, register/unregister, changed, types, diagnostics, check, restart and stop, and returns typed `TypesError`s with notes. `client::ensure` is used by forge-check, the Stop hook and SessionStart. `client::question` backs `forge types <op>`. The wire is `Request`/`Response`/`Status` from 06 Formats. |
| `hub` | `prepare` (from `serve.lsp`: a `types` server, or `run` with `paths` filled), `service::serve` (the hub), and `proxy::run` (`forge serve lsp <language>`). |
| `mcp` | `prepare` (pinned executable, `start.args` with `{project}`, home variable, the settings Forge owns), `settings_text` (06.139), and `run` (line pass-through, restart and handshake replay, errors for calls in flight, stops with the session). |
| `serve` | `ServeTarget::parse` (the words after `serve`), the `Prepare` trait the composition root implements, and `serve`. |

## Using it

- forge-cli runs `forge serve <words>` as `ServeTarget::parse(words)`, then calls `serve(&target, &mut prepare, ServeWorld { world, spawner, forge, root, notes })`.
- forge-check and the Stop hook call `types::client::ensure(&config, &place, &starter)`, which returns a `TypesClient` and notes. After an edit they call `TypesClient::new(place.socket, WAITS)` and only ask, never start.
- forge-hooks' SessionEnd calls `TypesClient::unregister(session)`, which returns `Leaving::{Stays, Stops}`.
- forge-app calls `Starter::state(&place, label)` for `forge status`.

## Needs from other crates (not done here: the crate edits only itself)

- **forge-core**: `Proc` has no long-lived piped child. It needs `Proc::spawn_piped(&Invocation, stderr: log path | inherit) -> Result<(stdin, stdout, child handle), ProcError>`, in its own process group, on the env snapshot. Then `impl Spawner for Proc` here is five lines and the `Spawner` port goes away. Until then the composition root has no implementation to pass. The scratch smoke run used a test-only one.
- **forge-sdk (R83)**: the type-service code needs the client through a port. That means a trait in `forge_sdk::types` (e.g. `LanguageClients::start(&ServerLaunch) -> Box<dyn LanguageConnection>` with `request`/`notify`/`show`/`changed_on_disk`/`diagnostics`/`describe`/`alive`/`stop`), passed to `StartFn` via `Ports` or `ServerLaunch`. This crate implements it with `client::LanguageClient`. With that port in place, the `ty` and `typescript` code lives on the SDK in forge-ecosystems, as R83 says. For that reason there is no `src/typeservices/` here: nothing stops them living on the SDK except the missing port.
- **forge-tools**: `serve::choose` checks candidate files literally, but `typescript-native`'s candidates use `*` segments (`node_modules/@typescript/*/lib/tsc`).

## Spec gaps

- The command line of the hub process. This crate uses `forge serve lsp <language> --hub`, and 11 lists only the proxy.
- `forge serve types` takes the unit: `forge serve types [<unit-dir>]`, with no argument meaning the root.
- The supervision record `<state>/<repo-id>/<server>.supervision.json` and the start lock `<server>.starting/` are missing from 12's layout.
- How a server's notes reach the person is unspecified. The type service lists them in `status.notes`, the hub in its ping status, and MCP through a sink that the composition root records.
- The type service's wire adds `failure` (a typed kind next to `error`) and `unit` in `status`.

## Invariants

- One lifecycle, one transition function, one policy table for every kind. A new case is an `Event` or `State` variant.
- No `Command::new`, env read or clock outside the World. Children start through `Proc` (detached) or the `Spawner` port.
- Every failure stays typed until it is rendered (`ServiceError`, `CallError`, `TypesError`, `RequestError`).
- `[lib] test = false, doctest = false`. Behaviour is tested through the binary (forge-tests).
