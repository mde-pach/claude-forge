#!/usr/bin/env python3
"""Architecture criteria (ARCHITECTURE.md, invariants and design rules), measured on the working tree.

    python3 scripts/ci/architecture.py [--schemas <dir>] [--strict]

Prints each criterion with its value and target. `--schemas` names the directory of the generated schemas
(`schemas`), for the schema-usage criterion (schema_usage.py). `--strict` exits 1 when a target is not met.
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

# Pack code (ARCHITECTURE.md, layer 3): written for packs, so it may name what they name.
PACK_CODE = ("crates/forge-ecosystems/", "crates/forge-extensions/")

# Names of packs, tools, commands or roles that are also words of the engine itself, where they mean the engine's.
ENGINE_WORDS = {
    "ast-grep", "grep",  # enforcement kinds of a rule
    "env", "library",  # condition atoms
    "json", "toml", "yaml",  # file formats
    "exec", "mcp",  # Forge's own subcommands (`forge exec`, `forge serve mcp`)
    "code", "command", "settings", "timeout",  # keys of findings, hook entries and server configuration
    "vendored",  # a field of RepoFiles, in its Debug output
    "git", "sh",  # the programs behind the Git port and a rule's shell command
    "pre-commit",  # git's hook of that name
}


# Test support: no part of the product.
TEST_CRATES = ("crates/forge-tests/", "crates/forge-test-packs/")


def rust_files():
    """The product's Rust files."""
    for path in glob.glob("crates/**/*.rs", recursive=True):
        if not path.startswith(TEST_CRATES) and "/tests/" not in path:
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


def dependencies(manifest):
    """The dependencies a crate's Cargo.toml names, those of its `[target.*]` tables too."""
    tables = [manifest, *manifest.get("target", {}).values()]
    return {dep for table in tables for key in DEPENDENCY_TABLES for dep in table.get(key, {})}


def unused_dependencies():
    """Dependencies a crate's Cargo.toml names that none of its sources mention, and those of the workspace's
    Cargo.toml that no crate names."""
    unused, named = [], set()
    for manifest_path in glob.glob("crates/*/Cargo.toml"):
        crate = os.path.dirname(manifest_path)
        deps = dependencies(tomllib.loads(text(manifest_path)))
        named |= deps
        sources = crate_sources(crate)
        unused += [f"{os.path.basename(crate)}:{dep}" for dep in sorted(deps)
                   if not re.search(rf"\b{dep.replace('-', '_')}\b", sources)]
    workspace = tomllib.loads(text("Cargo.toml"))["workspace"]["dependencies"]
    return unused + [f"workspace:{dep}" for dep in workspace if dep not in named]


def pack_names():
    """Every name the bundled packs define: the segments of pack ids, tools, commands, roles and ecosystems."""
    packs = glob.glob("packs/**/pack.yaml", recursive=True)
    names = {segment for path in packs for segment in os.path.dirname(path).split("/")[1:]}
    for kind in ("tools", "commands", "roles"):
        names |= {os.path.basename(path)[: -len(".yaml")] for path in glob.glob(f"packs/**/{kind}/*.yaml", recursive=True)}
    for path in glob.glob("packs/**/ecosystem.yaml", recursive=True):
        section = re.search(r"^ecosystems:\n((?:(?: .*)?\n)*)", text(path), re.M)
        names |= set(re.findall(r"^  ([\w-]+):", section.group(1), re.M)) if section else set()
    return names


def domain_literals(product):
    """`file:line "name"` of each string literal of an engine crate that is a name the packs define."""
    names = pack_names() - ENGINE_WORDS
    return [f'{path}:{number} "{literal}"' for path in product if not path.startswith(PACK_CODE)
            for number, line in enumerate(text(path).splitlines(), 1) if not line.lstrip().startswith("//")
            for literal in re.findall(r'"([\w-]+)"', line) if literal in names]


def criteria(product, unused_deps, literals, schema_measures):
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
         count_lines(r'"(Bash|Edit|Write|Read|NotebookEdit|Grep|Glob)"', product,
                     ("crates/forge-app/src/host/",)), 0),
        # forge-packs' build.rs includes forge-core's YAML reader by #[path] and uses only its parser.
        ("#[allow(dead_code)] in product code",
         count_lines(r"allow\(dead_code", product, ("crates/forge-packs/build.rs",)), 0),
        ("lines of examples", sum(len(text(p).splitlines()) for p in glob.glob("crates/*/examples/**/*.rs",
                                                                                recursive=True)), 0),
        ("unused dependencies", len(unused_deps), 0),
        ("tests in a crate's src (#[cfg(test)], #[test], #[rstest])",
         count_lines(r"#\[(cfg\(test\)|test|rstest)\]", product), 0),
        ("names the packs define, as literals in engine crates", len(literals), 0),
    ]
    if schema_measures:
        declared, unused, once, unexplained = schema_measures
        rows.append((f"schema fields used by no bundled pack nor kept (of {declared})", len(unused), 0))
        rows.append(("schema fields used by exactly one bundled pack", len(once), None))
        rows.append(("those schema-once.md does not explain, or that a list explains for nothing", len(unexplained), 0))
    rows.append(("product lines", product_lines(), None))
    return rows


def main():
    args = sys.argv[1:]
    schemas = args[args.index("--schemas") + 1] if "--schemas" in args else None
    unused_deps = unused_dependencies()
    schema_measures = schema_fields(schemas) if schemas else None
    product = list(rust_files())
    literals = domain_literals(product)
    rows = criteria(product, unused_deps, literals, schema_measures)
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
        print("\nnames the packs define, in engine crates:\n  " + "\n  ".join(literals or ["none"]))
        if schema_measures:
            print("\nschema fields used by no pack:\n  " + "\n  ".join(schema_measures[1] or ["none"]))
            print("\nschema-once.md against the packs:\n  " + "\n  ".join(schema_measures[3] or ["none"]))
    return 1 if "--strict" in args and failed else 0


if __name__ == "__main__":
    sys.exit(main())
