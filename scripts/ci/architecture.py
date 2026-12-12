#!/usr/bin/env python3
"""Architecture criteria (ARCHITECTURE.md, invariants and design rules), measured on the working tree.

    python3 scripts/ci/architecture.py [--schemas <dir>] [--strict]

Prints each criterion with its value and target. `--schemas` names the directory the `schemas` example wrote, for
the schema-usage criterion (schema_usage.py). `--strict` exits 1 when a target is not met.
"""

import glob
import os
import re
import sys
import tomllib

from schema_usage import schema_fields

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(ROOT)

DEPENDENCY_TABLES = ("dependencies", "build-dependencies", "dev-dependencies")


def rust_files(include_tests=False):
    for path in glob.glob("crates/**/*.rs", recursive=True):
        if not include_tests and (path.startswith("crates/forge-tests/") or "/tests/" in path):
            continue
        yield path


def text(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def count_lines(pattern, where, exclude=()):
    rx = re.compile(pattern)
    n = 0
    for path in where:
        if any(path.startswith(e) for e in exclude):
            continue
        n += sum(1 for line in text(path).splitlines() if rx.search(line))
    return n


def files_matching(pattern, where, exclude=()):
    rx = re.compile(pattern)
    return sum(1 for p in where if not any(p.startswith(e) for e in exclude) and rx.search(text(p)))


def product_lines():
    return sum(len(text(p).splitlines()) for p in rust_files())


def crate_sources(crate):
    """A crate's Rust sources (build.rs too), and the modules of other crates they include by
    `#[path = "../other/src/x.rs"]` (as build.rs does)."""
    files = glob.glob(f"{crate}/**/*.rs", recursive=True)
    included = [os.path.join(os.path.dirname(f), m) for f in files for m in re.findall(r'#\[path = "([^"]+)"\]', text(f))]
    return "".join(text(p) for p in files + included)


def unused_dependencies():
    """Dependencies a crate's Cargo.toml names that none of its sources mention."""
    unused = []
    for manifest_path in glob.glob("crates/*/Cargo.toml"):
        crate = os.path.dirname(manifest_path)
        manifest = tomllib.loads(text(manifest_path))
        deps = [dep for table, entries in manifest.items() if table in DEPENDENCY_TABLES for dep in entries]
        sources = crate_sources(crate)
        unused += [f"{os.path.basename(crate)}:{dep}" for dep in deps
                   if not re.search(rf"\b{dep.replace('-', '_')}\b", sources)]
    return unused


def criteria(product, unused_deps, schema_measures):
    """(name, value, target or None) of every criterion."""
    rows = [
        ("sections read as JSON outside forge-packs (serde_json::from_value)",
         # astgrep.rs hands a rule to ast-grep's own config type: a third-party format, not a Forge section.
         count_lines(r"serde_json::from_value", product,
                     ("crates/forge-packs/", "crates/forge-check/src/exec/astgrep.rs")), 0),
        ("private copies of pack types (*Wire / *W structs) outside forge-packs",
         count_lines(r"struct [A-Za-z]+(Wire|W)\b", product, ("crates/forge-packs/",)), 0),
        ("files matching on Enforcement:: kinds outside forge-packs",
         files_matching(r"Enforcement::[A-Z]", product, ("crates/forge-packs/",)), 2),
        ("Claude Code tool-name literals outside the host adapter",
         count_lines(r'"(Bash|Edit|MultiEdit|Write|Read|NotebookEdit|NotebookRead|Grep|Glob)"', product,
                     ("crates/forge-app/src/host/",)), 0),
        # forge-packs' build.rs includes forge-core's YAML reader by #[path] and uses only its parser.
        ("#[allow(dead_code)] in product code",
         count_lines(r"allow\(dead_code", product, ("crates/forge-packs/build.rs",)), 0),
        ("lines of examples", sum(len(text(p).splitlines()) for p in glob.glob("crates/*/examples/**/*.rs",
                                                                                recursive=True)), 0),
        ("unused dependencies", len(unused_deps), 0),
    ]
    if schema_measures:
        declared, unused, once = schema_measures
        rows.append((f"schema fields used by no bundled pack nor kept (of {declared})", len(unused), 0))
        rows.append(("schema fields used by exactly one bundled pack", len(once), None))
    rows.append(("product lines", product_lines(), None))
    return rows


def main():
    args = sys.argv[1:]
    schemas = args[args.index("--schemas") + 1] if "--schemas" in args else None
    unused_deps = unused_dependencies()
    schema_measures = schema_fields(schemas) if schemas else None
    rows = criteria(list(rust_files()), unused_deps, schema_measures)
    width = max(len(r[0]) for r in rows)
    failed = False
    for name, value, target in rows:
        if target is None:
            print(f"   {name:<{width}}  {value:>7}  ")
            continue
        failed |= value > target
        print(f"{'ok' if value <= target else '--'} {name:<{width}}  {value:>7}  target {target}")
    if "-v" in args:
        print("\nunused dependencies:", ", ".join(unused_deps) or "none")
        if schema_measures:
            print("\nschema fields used by no pack:\n  " + "\n  ".join(schema_measures[1]))
    return 1 if "--strict" in args and failed else 0


if __name__ == "__main__":
    sys.exit(main())
