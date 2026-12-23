# forge-capabilities

Layer 4 of Forge: capabilities (spec 05 "Capabilities", 09 for where they are delivered, 11.11–11.12). A capability
reaches the agent only when the task needs it, and never enforces. Two gates, each with one owner:

| Gate | Owner | Here |
|---|---|---|
| active | the plan (forge-model) | `Capabilities::gather(&Plan)` keeps those placed somewhere and binding someone |
| relevant | the `CapabilitySelector` port | one selector call per trigger, thresholds applied by `select::decide` |

## Modules

| Module | Holds |
|---|---|
| `triggers` | `data/triggers.yaml`, embedded: `Triggers::embedded()`, `read(&HookCall)`, `fire(&HookCall, &mut TriggerMemory) -> Option<String>` (the request text), `entries()` (the hook entries apply writes). |
| `digest` | `Digest::of(request, Option<LastTurn>, &Places, &DigestLimits)` / `first_prompt`; `LastTurn` (the answer and the `RawAction`s the host read from its transcript); `is_claude_code_message` (05.22). Command targets are read by forge-guard's `Line` and `Call`: a word its command model does not name as a subcommand is never sent. |
| `selector` | The port `CapabilitySelector::answer(&SelectorCall) -> Result<SelectorAnswer, SelectorError>`; `ModelSelector` (the one implementation: the configured protocol, endpoint and model, the stored key, over the World's HTTP client); `SelectorHere::of(&World) -> Result<On(port) \| Off(OffReason), SelectorUnusable>`, whether this machine asks it: the one answer a trigger and `forge status` read |
| `config` | `SelectorConfig::load(home.selector_configuration().as_deref())` (`<config>/selector.yaml` replaces `data/selector.yaml` whole); `disclosure()`. |
| `store` | `SelectorStore` (`<state>/user/selector/`, 0700/0600): `state(disclosure) -> SelectorState::{On(SelectorKey), Off(OffReason)}`, `consent`, `store_key`. `SelectorKey` never prints. |
| `select` | `call_for` (the statements, numbered; no capability id is in a call), `decide` (the answer back to capabilities), `DEFAULT_THRESHOLD`. |
| `deliver` | `deliver(selected, given, DeliveryBudget) -> Delivery` (text, given, on-demand lines, as-lines, left out, yielded) and its notes. |
| `session` | `at_trigger(&TriggerScope, &HookCall, &impl MemoryStore, selector, last_turn) -> Result<TriggerOutcome { context, effects }, _>`: two transitions on the memory (the triggers fire; what is not given yet is given), the selector asked between them; `CapabilityMemory` (given, the turn's texts, offered lines, trigger memory; `turn_opened`, `after_compaction`, `offered`); `loads(&Line, …)` (05.60). |
| `log` | `CapabilityLog` (`<state>/<repo-id>/capabilities.log`): `append(&[LogEntry])`, `counts()`. |

## Callers

- **forge-app's hook**: with `FORGE_CAPABILITIES=off` calls nothing (05.34); else builds `Capabilities` from the
  snapshot's offers and names, calls `at_trigger` on every event a trigger reads with `SelectorHere::of` and the
  session store as its `MemoryStore`, performs the effects (log lines, notes), calls `CapabilityMemory::turn_opened`
  when a turn opens and `after_compaction` at SessionStart, `loads` after a Bash call the guard let through.
- **forge-app**: `forge use` (`Capabilities::named`), `forge apply --user` (consent and
  key through `SelectorStore`, the disclosure from `SelectorConfig`), `forge status` (`Capabilities`, `CapabilityLog::counts`,
  `SelectorHere`), apply's hook entries (`Triggers::entries`).

## Invariants

- No vendor client, model or endpoint in code: the protocol is an enum variant, everything else is the selector
  configuration's data.
- The key goes only into `PostRequest::bearer`; hooks never read it from the environment.
- A selector failure becomes one note by kind (`machine`, `config`, `forge-failure`) and selects nothing; it is never
  retried and never reaches the agent.
- Decision code is pure: `at_trigger` returns effects; only `SelectorStore` and `CapabilityLog` touch files, each the one reader and writer of its format.
- No pack, tool, language or role name; no unit tests or doctests (behaviour is tested through the binary).
