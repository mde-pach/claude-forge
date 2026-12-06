# forge-services

Layer 4 of Forge: supervised long-running servers (spec 06, "Servers"). There are three kinds: the **type service**
(one per unit), the **LSP hub** (one per repository and language), and **MCP servers** (one per session). They all
follow **one lifecycle** (06.114, R33) and are all started by `forge serve <server>` (R37). The crate holds no tool,
language or server name. Everything it runs comes from a tool's `serve` section, through the Catalog and
forge-tools.

## Modules

| Module | Owns |
|---|---|
| `lifecycle` | `State` (`absent`, `starting`, `ready`, `failed`, `gave-up`, `disabled`), `Event`, and `Supervisor::step`, the one transition function. It returns `Effect`s (`Spawn`, `Stop`, `Note`, `Refuse`) and performs nothing. `Supervisor::drive` is the one effect loop: a `Runtime` (`spawn`, `stop`, `note`) performs them; the starter, the type service's language slots, the hub and the MCP proxy are its runtimes. |
| `policy` | `SUPERVISION`, the one table (start wait 60 s, restart limit 5 in 5 min, retry after `failed` 30 s, idle stop 30 min, orphan check, stop grace). `WAITS` holds the clients' timeouts. |
| `server` | `ServerName` (`Types{unit}`, `Lsp{language}`, `Mcp{server}`) with its state-file stem and `forge serve` words. `Place` gives the socket (with the long-path fallback), the log, the start lock and the supervision record. `Fingerprint` is sha256 of Forge's version plus the configuration (06.121). |
| `start` | `Starter::ensure`: ping, replace a stale server, take the start lock, re-check, start `forge serve …` detached through core's `Proc`, then wait for the ready check. It records state in `<state>/<repo-id>/<server>.supervision.json`; a server that ends on its own records itself `absent` (`save_ended`). `Starter::status` answers `forge status`: the state (including `disabled` when `FORGE_SERVERS=off`) and the server's notes, its supervision record's (kept by `Supervisor::step`, `SUPERVISION.notes_kept` of them) and those its `ping` gives (`Health::notes`, 06.118). |
| `control` | `ping`/`stop`, which every socket server answers (JSON lines). The hub tells a control line from LSP by its first byte. |
| `socket`, `lock` | Socket address and `Bound` (refuses when a server already answers, detects orphaning), JSON-line `call`/`serve_lines`. `StartLock` is an exclusive lock on a file, released by the system when its holder exits. |
| `child` | `Child`, the one supervised relay every kind sits on: started over forge-core's `Proc::spawn_piped`, stderr copied to the server's log or inherited, its messages (`Framing::{Frame, Line}`) read on a thread of their own, its `Input` written in its framing, `end` (input closed, grace, then kill the group). |
| `rpc` | The language-server client. `Content-Length` framing, and `Connection` over a `Child`: pipelined requests, server requests answered, all in the SDK `Wire` the language's code gives (LSP's `JsonRpc`, tsserver's in the typescript pack). It is the SDK's `LanguageConnection`; `Clients` is the SDK's `LanguageClients` port (resolution 116), which the type service hands each language's `start`. |
| `launch` | `Resolution`: forge-tools' `choose` over launch candidates, turned into a command line or into the note's text (06.120, 06.123). |
| `types` | The type service. `config::prepare` builds the `TypesConfig` and its fingerprint (the unit's files ride along for the languages' code, outside the fingerprint), and both starters and the service use it. `service::serve` runs `forge serve types`. `client::TypesClient` handles ping, register/unregister, changed, types, diagnostics, check, restart and stop, and returns typed `TypesError`s with notes. `client::ensure` is used by forge-check, the Stop hook and SessionStart. `client::question` backs `forge types <op>`. The wire is `Request`/`Response`/`Status` from 06 Formats. |
| `hub` | `prepare` (from `serve.lsp`: a `types` server, or `run` with `paths` filled), `service::serve` (the hub), and `proxy::run` (`forge serve lsp <language>`). |
| `mcp` | `prepare` (pinned executable, `start.args` with `{project}`, home variable, the settings Forge owns), `settings_text` (06.139), and `run` (line pass-through, restart and handshake replay through `Supervisor::drive`, errors for calls in flight, stops with the session). |
| `serve` | `ServeTarget::parse` (the words after `serve`), the `Prepare` trait the composition root implements, and `serve`. |

## Using it

- forge-cli runs `forge serve <words>` as `ServeTarget::parse(words)`, then calls `serve(&target, &mut prepare, ServeWorld { world, tools, forge, root, notes })`.
- forge-check and the Stop hook call `types::client::ensure(&config, &place, &starter)`, which returns a `TypesClient` and notes. After an edit they call `TypesClient::new(place.socket, WAITS)` and only ask, never start.
- forge-hooks' SessionEnd calls `TypesClient::unregister(session)`, which returns `Leaving::{Stays, Stops}`.
- forge-app calls `Starter::status(&place, label)` for `forge status`.

## Needs from other crates (not done here: the crate edits only itself)

- **forge-tools**: `serve::choose` checks candidate files literally, but `typescript-native`'s candidates use `*` segments (`node_modules/@typescript/*/lib/tsc`).

## Spec gaps

None open: resolutions 111–114 put the command shapes in 11, the supervision record and start lock in 12, server notes in `forge status`'s `servers` section, and the type-service wire's `failure` and `status.unit` in 06's formats.

## Invariants

- One lifecycle, one transition function, one effect loop (`drive`), one policy table for every kind. A new case is an `Event` or `State` variant.
- No server's protocol here: the hub and the type service's LSP servers speak JSON-RPC (forge-sdk's `JsonRpc`), and any other protocol is its language code's `Wire`.
- No `Command::new`, env read or clock outside the World. Children start through `Proc` (detached, or `spawn_piped` for supervised servers).
- Every failure stays typed until it is rendered (`ServiceError`, `CallError`, `TypesError`, `RequestError`).
- `[lib] test = false, doctest = false`. Behaviour is tested through the binary (forge-tests).
