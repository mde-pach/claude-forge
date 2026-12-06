# Step 2: one typed model

Rule 1: pack data is parsed once, into the type that is also its schema. Today forge-packs validates a section, keeps
it as `Section(serde_json::Value)`, and each consumer parses it again into a private copy (78 `*Wire` structs in 15
files outside forge-packs, 26 `from_value` calls), with its own defaults. Several copies disagree (B.7).

## Target shape

- A section's type lives in forge-packs (`model/`), derives `Deserialize` + `JsonSchema` (it *is* the schema),
  holds compiled values (regexes, globs, templates, version ranges) built once at load, and carries the behaviour
  every consumer needs as methods. Consumers borrow it; none re-parses.
- `Section` is deleted. A field that is genuinely free-form (an extension's `with:` bag, a code entry's options) is
  `serde_json::Map` passed through as data, never re-validated by Rust.
- Wire and model are one type when they have the same shape. A separate wire type exists only where the file
  format and the model differ in shape (a shorthand string or list); the conversion is `#[serde(from = ...)]` /
  `try_from` on the model type, not a hand-written mapping function beside a duplicated enum (1.2).
- Choices are sum types (1.3, 1.4); name lookups go through one `Catalog::resolve::<Id>()` (1.9); pack-file
  gathering is one routine driven by a per-kind row (1.1); the plan and enforcement answer the shared questions
  (`Enforcement::tools()`, `::step()`, `::compares_with_base()`, `Plan::is_active()`, `Plan::type_units()`; 4.2,
  7.11).

## Order

1. **forge-packs inside** (1.1–1.13, 1.15, 1.16, 1.18–1.20, 6.13, 7.12, 7.15): gather, enums, choices, resolve,
   condition walkers, role markers (a set), trust mode, schema errors. One agent; nobody else edits forge-packs.
2. Then four consumer groups in parallel, each moving its sections' types into forge-packs in a file of its own:
   - **tools**: readers, diagnostics, audit report, provisioning, config locations, serve, the `format` op
     (3.3, 3.5, 3.10, 3.12, 3.17; the 40 `*Wire` structs in forge-tools).
   - **guard**: command models and behaviours (6.13, 6.16, 6.17; forge-guard's 14 `*Wire` structs).
   - **check**: files forms, sets, related, records, keys params, which action a run job runs (2.7, 2.14, 2.16,
     2.17, 2.22; forge-check's 19 `*Wire` structs).
   - **ecosystems and app**: ecosystem `installed` / `environment` / `install` / `model`, triggers, hooks' wire
     (4.1, 4.5, 4.13, 7.5, 7.8, B.7, B.9).
3. Built-ins registered as code kinds (1.6, 1.7, 1.8, D.15) once the types settle.

Done when `simplicity.py` shows 0 `from_value` and 0 `*Wire` outside forge-packs, and every row above is done.
