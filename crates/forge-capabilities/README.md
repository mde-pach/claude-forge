# forge-capabilities

Layer 4 of Forge: capabilities (spec 05 "Capabilities", 09 for where they are delivered, 11.11–11.12). A capability
reaches the agent only when the task needs it, and never enforces. Three gates, each with one owner:

| Gate | Owner | Here |
|---|---|---|
| active | the plan (forge-model) | `Capabilities::gather(&Plan, &dyn ToolsHere)` keeps those placed somewhere and binding someone |
| available | the tool table (forge-tools) | `ToolsHere::tool(&ToolId) -> ToolHere`, answered without provisioning |
| relevant | the `CapabilitySelector` port | one selector call per trigger, thresholds applied by `select::decide` |

## Modules

| Module | Holds |
|---|---|
| `triggers` | `data/triggers.yaml`, embedded: `Triggers::embedded()`, `fire(&HookCall, &TriggerMemory) -> Fired` (requests + memory), `entries()` (the hook entries apply writes). |
| `digest` | `Digest::of(request, transcript, &Places, &DigestLimits)` / `first_prompt`; `is_claude_code_message` (05.22). Bash targets parsed with forge-guard's `Line`. |
| `selector` | The port `CapabilitySelector::answer(&SelectorCall) -> Result<SelectorAnswer, SelectorError>`; `ModelSelector` (the one implementation: the configured protocol, endpoint and model, the stored key, over `HttpPost`); `StatementKey`. |
| `config` | `SelectorConfig::load(config_file(&env).as_deref())` (`<config>/selector.yaml` replaces `data/selector.yaml` whole); `disclosure()`. |
| `store` | `SelectorStore` (`<state>/user/selector/`, 0700/0600): `state(disclosure) -> SelectorState::{On(SelectorKey), Off(OffReason)}`, `consent`, `store_key`. `SelectorKey` never prints. |
| `select` | `call_for`, `decide`, `decide_one`, `DEFAULT_THRESHOLD`. |
| `deliver` | `deliver(selected, given, DeliveryBudget) -> Delivery` (text, given, on-demand lines, as-lines, left out, yielded) and its notes. |
| `session` | `at_trigger(&TriggerScope, &HookCall, &CapabilityMemory, transcript) -> TriggerOutcome { context, effects }`; `CapabilityMemory` (given, the turn's texts, offered lines, trigger memory; `turn_opened`, `after_compaction`, `offered`); `loads(&Line, …)` (05.60). |
| `log` | `CapabilityLog` (`<state>/<repo-id>/capabilities.log`): `append(&[LogEntry])`, `counts()`. |
| `cases` | Capability tests: `run_cases(&Capability, SelectorHere, &SelectorConfig, &AnswerCache, &DigestLimits) -> CaseRun`; `AnswerCache` (`<cache>/selector/<hash>.json`), `request_hash`. `CaseResult`'s `Display` is the line of 05.62/05.63. |
| `use_cmd` | `use_capability(&Capabilities, name) -> Result<String, NotAvailable>` (05.57–05.59). |

## Callers

- **forge-hooks**: builds `Capabilities` from the session plan, the `SelectorHere` (`Off(SwitchedOff)` for
  `FORGE_CAPABILITIES=off`, else the store's state, else `On(&ModelSelector)`), calls `at_trigger` on every event a
  trigger reads, performs the effects (memory into its session store, log lines, notes), calls
  `CapabilityMemory::turn_opened` when a turn opens and `after_compaction` at SessionStart, `loads` after a Bash
  call the guard let through.
- **forge-app**: `forge use` (`use_capability`), `forge pack test` (`run_cases`), `forge apply --user` (consent and
  key through `SelectorStore`, the disclosure from `SelectorConfig`), `forge status` (`Capabilities`, `CapabilityLog::counts`,
  `OffReason`), apply's hook entries (`Triggers::entries`).
- **forge-cli**: passes an `HttpPost` built on the World's HTTP client.

## Invariants

- No vendor client, model or endpoint in code: the protocol is an enum variant, everything else is the selector
  configuration's data.
- The key goes only into `PostRequest::bearer`; hooks never read it from the environment.
- A selector failure becomes one note by kind (`machine`, `config`, `forge-failure`) and selects nothing; it is never
  retried and never reaches the agent.
- Decision code is pure: `at_trigger` returns effects; only `SelectorStore`, `CapabilityLog` and `AnswerCache`
  touch files, each the one reader and writer of its format.
- No pack, tool, language or role name; no unit tests or doctests (behaviour is tested through the binary).
