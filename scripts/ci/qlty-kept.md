# qlty smells kept on purpose

`qlty smells --all` (config: `.qlty/qlty.toml`) reports nothing on the product, the scripts and the tests except the
rows below. CI runs `scripts/ci/qlty_gate.py`, which fails on any smell not listed here, and on a row that no longer
matches a smell.

A row is kept only when changing the code would make it longer or harder to read, for example one flat `match` that
maps each case to a value in one line. Say why in the reason column.

| Smell | File | Function | Reason |
|---|---|---|---|
| similar-code | crates/forge-packs/src/model/command.rs | Does | Two closed lists of ten documented words (what a command does, the formats of a data file) that share only the shape of a Rust enum; a macro for both would hide the docs the schemas are made from |
| similar-code | crates/forge-packs/src/model/values.rs | DataFormat | The other side of the `Does` row above |
| function-complexity | design/ui/trial/forge-mod/hooks/register.tsx | rows | A trial of the interface design, not product code: it stays as it was tried until the design is settled |
