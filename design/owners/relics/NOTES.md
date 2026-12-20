# Relics found during the rework (not in the inventory's register)

- F1: `<data>.<key>` data-entry names parsed in three places: forge-check exec/action.rs:205, forge-tools sdk.rs:200, forge-packs load/mod.rs:170. One parse, at load (step C).
- F1: `fill_table` (forge-tools config/dialect.rs, writes a TOML document from JSON) and `toml_add` (forge-apply setup/edit.rs, adds what is missing, 05.81) look like a slightly-off pair (step R or C).
- F1: forge-tests' `strings_at` (fixtures.rs) walks dotted paths itself; tests take forge-core's keypath once forge-tests has its forge-core dev-dependency (decision 4).
