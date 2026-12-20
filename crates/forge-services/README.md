# forge-services

Layer 4 of Forge: supervised long-running servers (spec 06, "Servers"). There are two kinds: the **type service**
(one per repository, running one instance of each server per folder, shared by the units that run it alike), and
**MCP servers** (one per session); an LSP client is relayed into the type service. They all
follow **one lifecycle** (06.114), are all started by the one `Starter` (reached only through forge-project's
`Runtime`), and run with the configuration their starter hands them: no server reads the project. The crate holds no tool,
language or server name. Everything it runs comes from a tool's `serve` section, through the Catalog and
forge-tools.

## Modules

| Module | Owns |
|---|---|
| `lifecycle` | `State` (`absent`, `starting`, `ready`, `failed`, `gave-up`, `disabled`), `Event`, and `Supervisor::step`, the one transition function. It returns `Effect`s (`Spawn`, `Stop`, `Note`, `Refuse`) and performs nothing. `Supervisor::drive` is the one effect loop: a `Runtime` (`spawn`, `stop`, `note`) performs them; the starter, the type service's instances and the MCP proxy are its runtimes. |
| `policy` | `SUPERVISION`, the one table (start wait 60 s, restart limit 5 in 5 min, retry after `failed` 30 s, idle stop 30 min, orphan check, stop grace). `WAITS` holds the clients' timeouts. |
| `server` | `ServerName` (`Types`, `Mcp{server}`) with its state-file stem and `forge serve` words. `Place` gives the socket (with the long-path fallback), the log and the supervision record. `Fingerprint` is sha256 of Forge's version plus the configuration (06.121). |
| `start` | `Starter::ensure`: under the lock of the server's supervision record (`<state>/<repo-id>/<server>.supervision.json`, a forge-core `StateFile`), which serialises its starters (06.115): ping, replace a stale server, re-check, start `forge serve …` detached through core's `Proc`, then wait for the ready check. A server that ends on its own steps its record to `absent` (`save_ended`), unless another server's starter changed it since. `Starter::status` answers `forge status`: the state (including `disabled` when `FORGE_SERVERS=off`) and the server's notes, its supervision record's (kept by `Supervisor::step`, `SUPERVISION.notes_kept` of them) and those its `ping` gives (`Health::notes`, 06.118). |
| `control` | `ping`/`stop`, which every socket server answers (JSON lines). |
| `socket` | Socket address and `Bound` (refuses when a server already answers, detects orphaning), JSON-line `call`/`serve_lines`. |
| `child` | `Child`, the one supervised relay every kind sits on: started over forge-core's `Proc::spawn_piped`, stderr copied to the server's log or inherited, its messages (`Framing::{Frame, Line}`) read on a thread of their own, its `Input` written in its framing, `end` (input closed, grace, then kill the group). |
| `rpc` | The language-server client. `Content-Length` framing, and `Connection` over a `Child`: pipelined requests, server requests answered, all in the SDK `Wire` the language's code gives (LSP's `JsonRpc`, tsserver's in the typescript pack). It is the SDK's `LanguageConnection`; `Clients` is the SDK's `LanguageClients` port (resolution 116), which the type service hands each language's `start`. |
| `launch` | `Resolution`: forge-tools' `choose` over launch candidates, turned into a command line or into the note's text (06.120, 06.123). |
| `types` | The type service. `config::prepare` builds a unit's `TypesConfig` and its fingerprint (the unit's files ride along for the languages' code, outside the fingerprint), each language with its instance key and folder; only starters call it, and hand the result in `load` (06.124). `service::serve` runs `forge serve types`: the host keeps the units loaded by its starters (a `load` with another fingerprint replaces the unit: the instances it runs differently start, those no unit uses stop, and a server started only for relayed clients starts once a unit asks it; a request naming a unit never loaded fails `not-loaded`), runs each instance on a thread of its own, and routes every request by its `unit`. `client::TypesClient` handles ping, register/unregister, changed, types, diagnostics, check, load and stop; its `TypesError` wraps the socket's `CallError`. `client::start` is the type service's one start (the Starter, then the holder registered, held for a check or a session's registration, then `load` of each configuration); `client::answers` is a hook's wait for the service it launched. `running::Running` implements forge-tools' served port (`served::Servers`) on the running service, never starting it. `client::question` backs `forge types <op>`. The wire is `Request`/`Response`/`Status` from 06 Formats. |
| `mcp` | `prepare` (pinned executable, `start.args` with `{project}`, home variable, the settings Forge owns), `entry` (the `.mcp.json` launch command, 10.32: the one place it is written), `settings_text` (06.139, written before each start), and `run` (line pass-through, restart and handshake replay through `Supervisor::drive`, `SwitchedOff` when servers are off, errors for calls in flight, stops with the session). |
| `serve` | `ServeTarget::parse` (the words after `serve`). |

## Using it

- forge-project's `Runtime` is the only caller of `Place::of`, `Starter::of`, `Running::new`, `service::serve` and `mcp::run` (clippy `disallowed_methods`): it places each server, starts the type service (`start_types`, with the configurations forge-app prepares), runs `forge serve types` and `forge serve mcp`, and puts a `Running` in the ToolTable as its served port.
- forge-check asks the type service only through that port (forge-tools' `served::Servers`); it does not depend on this crate.
- After an edit the hook asks the running service through `Runtime::types_client` and never starts it; SessionEnd calls `TypesClient::unregister(session)`.
- forge-app's `forge status` reads `Runtime::status(name, label)`.

## Needs from other crates (not done here: the crate edits only itself)

- **forge-tools**: `serve::choose` checks candidate files literally, but `typescript-native`'s candidates use `*` segments (`node_modules/@typescript/*/lib/tsc`).

## Spec gaps

None open: resolutions 111–114 put the command shapes in 11, the supervision record and start lock in 12, server notes in `forge status`'s `servers` section, and the type-service wire's `failure` and `status.unit` in 06's formats.

## Invariants

- One lifecycle, one transition function, one effect loop (`drive`), one policy table for every kind. A new case is an `Event` or `State` variant.
- No server's protocol here: the type service's LSP servers speak JSON-RPC (forge-sdk's `JsonRpc`), and any other protocol is its language code's `Wire`.
- No `Command::new`, env read or clock outside the World. Children start through `Proc` (detached, or `spawn_piped` for supervised servers).
- Every failure stays typed until it is rendered (`ServiceError`, `CallError`, `TypesError`, `RequestError`).
- `[lib] test = false, doctest = false`. Behaviour is tested through the binary (forge-tests).
