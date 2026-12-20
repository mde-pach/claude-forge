# Relics found during the rework (not in the inventory's register)

- F1: `<data>.<key>` data-entry names parsed in three places: forge-check exec/action.rs:205, forge-tools sdk.rs:200, forge-packs load/mod.rs:170. One parse, at load (step C).
- F1: `fill_table` (forge-tools config/dialect.rs, writes a TOML document from JSON) and `toml_add` (forge-apply setup/edit.rs, adds what is missing, 05.81) look like a slightly-off pair (step R or C).
- F1: forge-tests' `strings_at` (fixtures.rs) walks dotted paths itself; tests take forge-core's keypath once forge-tests has its forge-core dev-dependency (decision 4).
- F2: forge-sdk `ecosystem::Declared`/`Locked` and forge-model `ports::FormEntry`/`Locked` are now the same shapes (name, `DepVersion`, range) converted field by field in forge-sdk ecosystem.rs (step H, sdk → model).
- F2: the 12.40 refusal (pin newer than the installed version) is decided twice: forge-launcher lib.rs `upgrade` and forge-app apply/ask.rs `upgrade_refusal` (re-reads the lock, re-parses FORGE_VERSION).
- F2: `ReleaseVersion::parse(FORGE_VERSION)` is repeated (forge-launcher lib.rs `upgrade`, forge-app apply/ask.rs, forge-apply desired/meta.rs); one value in forge-core would do. `CLAUDE_CODE_MIN` is parsed with a silent `else return Ok(())` (apply/ask.rs).
- F2: forge-extensions typescript/test_runners `version` reads `node_modules/<name>/package.json` itself and falls back to the declared range's lowest, where the engine's installed version (forge-packs `Installed::version`, 06.15) has no fallback.
- F2: forge-ecosystems' `#[cfg(test)]` module in python/mod.rs never compiles (the crate's lib has `test = false`): dead tests in a library crate.
