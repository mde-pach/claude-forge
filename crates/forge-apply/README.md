# forge-apply

Layer 4. This crate turns a `Plan` into files on disk, and takes them back out. It covers `forge apply`, `status`, `diff` and `remove` (spec 10).

## Pipeline

```
Plan ──build──▶ Desired ─┐
          Actual (disk) ─┼─diff──▶ ChangeSet ──write──▶ files + record
Record (forge.lock …) ───┘
```

- `desired::build(plan, actual, inputs) -> Built { desired, warnings }` builds the desired state from the plan. It covers:
  - norms files (`.claude/rules/forge-*.md`)
  - permission, sandbox and hook entries in the settings
  - MCP entries, plugin switches and capability permissions
  - tool config: the forge layer, include lines and owned keys (rendered by forge-tools)
  - personal layers
  - the pre-commit hook (a hook manager's block, or git's own hook)
  - the reviewer agent
  - `.gitignore` entries
  - the `Meta` that is pinned in the record (Forge version, Claude Code minimum, hashes)

  The servers (`Server`), the hook entries and the reviewer's definition come in already made by the caller.
- `Record::read(bases)` reads the record from the shared `forge.lock` (the user-level one at `~/.claude/forge-user.lock`) and the machine record `<state>/<repo-id>/record.toml`. It refuses unknown keys, bad paths and entries that are not allowed.
- `diff(desired, actual, record, format) -> ChangeSet` gives typed `Change`s, each with its `Ownership`, `Audience` and `Consent` and the exact before and after text. It also reports `Drift` per key and `Notice`s. A stuck change needs `Force::Yes`. Shared JSON and include lines are written as `format` (forge-tools' `Format`) leaves them (10.13); `desired::formatters(plan, specs)` lists the active formatters, which the caller resolves into forge-tools' `Formatters`.
- `write(world, changeset, bases, force)` is the one writer:
  - It writes a journal first (`journal`), from which the next command ends or undoes a write that was stopped (10.89).
  - It checks under the journal's lock that the records and the files the diff read are as they were, else `WriteError::Stale`: nothing is written, the caller plans again (10.95). Each file is checked once more before its own change.
  - It gives back what it `Made`, inside the error too when it ended before its end.
  - It writes each file with temp-file-and-rename.
  - It writes the record last and deletes it when it lists nothing. The version keys change only when every change was made (10.54).
  - It prunes the `.forge/` dirs it emptied.
- **remove** is `diff(&Desired::empty(level), …, &Unformatted)` followed by `write`.
- `journal::settle(world, bases)` settles what a stopped command left, and gives back what that one had made.
- `ChangeSet::retain(keep)` drops the changes a caller declines (proposals, setups). The record then lists only what was done.

## Setups

`setup::propose(proposer, actual)` simulates each setup's steps on an overlay and returns `SetupProposal`s: a question, the file changes, and the commands. `setup::accept(world, proposal, bases, runner)` writes the changes and runs the commands through the `SetupRunner` port, which the caller implements. It puts the files back if a step fails. `setup::write_action` performs one action's edit alone (04.54). Once a setup has run, its files belong to the project. Include lines are the exception: they stay recorded.

## Editing

- JSON(C) is edited in place by spans (forge-core's `JsonDoc`), so comments and key order are kept.
- TOML is edited with `toml_edit`.
- Blocks sit between `# forge: begin` and `# forge: end` markers.
- Key paths are segment lists (`KeyPath`), in the record too (`path = ["permissions", "ask"]`).
- Include lines and owned keys are taken out by the config's dialect (forge-tools' `Dialect::remove_include`, every dialect, YAML included). When the include reshaped the file (a string made into a list, a reflowed ESLint export), the dialect gives back the text its include reproduces exactly, so `remove` gives back the file byte for byte.

