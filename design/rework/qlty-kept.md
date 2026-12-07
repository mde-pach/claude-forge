# qlty smells kept on purpose

`qlty smells --all` (config: `.qlty/qlty.toml`) reports nothing on the product, the scripts and the tests except the
rows below. CI runs `design/rework/qlty_gate.py`, which fails on any smell not listed here, and on a row that no longer
matches a smell.

A row is kept only when changing the code would make it longer or harder to read, for example one flat `match` that
maps each case to a value in one line. Say why in the reason column.

| Smell | File | Function | Reason |
|---|---|---|---|
| function-parameters | crates/forge-guard/tests/guard.rs | s04_96_a_hook_permission_matches_as_claude_code_reads_the_rule | An rstest case table of three `#[case]` values (tool, path, denied), which qlty counts as six parameters; one tuple per case would read worse |
