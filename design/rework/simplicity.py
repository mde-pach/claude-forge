#!/usr/bin/env python3
"""The simplification criteria (design/rework/SIMPLIFY.md), measured on the working tree.

    python3 design/rework/simplicity.py [--schemas <dir>] [--strict]

Prints each criterion with its value and target. `--schemas` names the directory the `schemas` example wrote, for
the schema-usage criterion. `--strict` exits 1 when a target is not met.
"""

import collections
import glob
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(ROOT)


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


def unused_dependencies():
    """Dependencies a crate's Cargo.toml names that none of its sources (or build.rs) mention."""
    unused = []
    for manifest in glob.glob("crates/*/Cargo.toml"):
        crate = os.path.dirname(manifest)
        deps, section = [], None
        for line in text(manifest).splitlines():
            m = re.match(r"^\[(.+)\]", line)
            if m:
                section = m.group(1)
                continue
            if section in ("dependencies", "build-dependencies", "dev-dependencies"):
                m = re.match(r"^([A-Za-z0-9_-]+)(?:\.workspace)?\s*=", line)
                if m:
                    deps.append(m.group(1))
        files = glob.glob(f"{crate}/**/*.rs", recursive=True)
        sources = "".join(text(p) for p in files)
        # A module another crate's file is included as (`#[path = "../other/src/x.rs"]`, as build.rs does).
        sources += "".join(text(os.path.join(os.path.dirname(f), m))
                           for f in files for m in re.findall(r'#\[path = "([^"]+)"\]', text(f)))
        for dep in deps:
            ident = dep.replace("-", "_")
            if not re.search(rf"\b{ident}\b", sources):
                unused.append(f"{os.path.basename(crate)}:{dep}")
    return unused


def kept_fields():
    """The fields `schema-kept.md` keeps though no bundled pack uses them: the `<Type.field>` opening each item."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "schema-kept.md")
    if not os.path.exists(path):
        return set()
    return {m.group(1) for m in re.finditer(r"^- ([A-Za-z_]+\.[A-Za-z_-]+):", text(path), re.M)}


def resolve(s, root, owner):
    """The schema `s` stands for, and the name of the definition it is (or `owner` when inline)."""
    while isinstance(s, dict) and "$ref" in s:
        owner = s["$ref"].split("/")[-1]
        s = root.get("$defs", root.get("definitions", {})).get(owner, {})
    return s, owner


def declare(s, root, owner, declared, depth=0, seen=()):
    """Adds to `declared` every field `<definition>.<field>` below schema `s` (`tests` aside)."""
    if isinstance(s, dict) and "$ref" in s:
        if s["$ref"] in seen:
            return
        seen = seen + (s["$ref"],)
    s, owner = resolve(s, root, owner)
    if depth > 10 or not isinstance(s, dict):
        return
    for k, v in s.get("properties", {}).items():
        if k != "tests":
            declared.add(f"{owner}.{k}")
        declare(v, root, f"{owner}.{k}", declared, depth + 1, seen)
    subs = [s[k] for k in ("items", "additionalProperties") if isinstance(s.get(k), dict)]
    subs += [x for k in ("oneOf", "anyOf", "allOf") for x in s.get(k, [])]
    for x in subs:
        declare(x, root, owner, declared, depth + 1, seen)


def alternatives(s, root, owner):
    """Every alternative of `s`, through nested oneOf/anyOf/allOf (`Option<OneOrMany<T>>` nests two)."""
    alts, todo = [], [(s, owner)]
    while todo:
        a, o = todo.pop(0)
        if isinstance(a, dict) and len(alts) < 64:
            alts.append((a, o))
            todo += [resolve(x, root, o) for k in ("oneOf", "anyOf", "allOf") for x in a.get(k, [])]
    return alts


def walk(v, s, root, owner, f, used, depth=0):
    """Adds file `f` to `used[field]` for every field value `v` sets, against schema `s`."""
    s, owner = resolve(s, root, owner)
    if depth > 16 or not isinstance(s, dict):
        return
    alts = alternatives(s, root, owner)
    if isinstance(v, dict):
        # an untagged enum takes the first alternative whose fields hold every key and that has its required ones
        fits = [(a, o) for a, o in alts if a.get("properties") and set(v) <= set(a["properties"])
                and set(a.get("required", ())) <= set(v)]
        alts = fits[:1] + alts
        for k, x in v.items():
            named = next(((a, o) for a, o in alts if k in a.get("properties", {})), None)
            if named:
                used[f"{named[1]}.{k}"].add(f)
                walk(x, named[0]["properties"][k], root, f"{named[1]}.{k}", f, used, depth + 1)
                continue
            extra = next(((a, o) for a, o in alts if isinstance(a.get("additionalProperties"), dict)), None)
            if extra:
                walk(x, extra[0]["additionalProperties"], root, extra[1], f, used, depth + 1)
    elif isinstance(v, list):
        listed = next(((a, o) for a, o in alts if isinstance(a.get("items"), dict)), None)
        for x in v if listed else ():
            walk(x, listed[0]["items"], root, listed[1], f, used, depth + 1)


KINDS = {"rules": "rule", "policies": "policy", "capabilities": "capability", "setups": "setup", "tools": "tool",
         "roles": "role", "commands": "command"}


def pack_file_kind(path):
    """The schema name of a bundled pack file, or None for data, extensions and other files."""
    parts = os.path.relpath(path, "packs").split("/")
    if "data" in parts[:-1] or "extensions" in parts[:-1]:
        return None
    if parts[-1] in ("pack.yaml", "ecosystem.yaml"):
        return parts[-1][: -len(".yaml")]
    return next((KINDS[p] for p in parts[:-1] if p in KINDS), None)


def yaml_loader(yaml):
    """A YAML loader with YAML 1.2 booleans, as the packs' reader: `on`, `yes`, `off` stay strings."""

    class Loader(yaml.SafeLoader):
        pass

    Loader.yaml_implicit_resolvers = {k: [r for r in v if r[0] != "tag:yaml.org,2002:bool"]
                                      for k, v in yaml.SafeLoader.yaml_implicit_resolvers.items()}
    Loader.add_implicit_resolver("tag:yaml.org,2002:bool", re.compile(r"^(?:true|True|TRUE|false|False|FALSE)$"),
                                 list("tTfF"))
    return Loader


def schema_fields(schemas_dir):
    """(declared, used by no bundled pack file and not kept by `schema-kept.md`, used by one) over the generated
    schemas, condition fields counted once."""
    try:
        import yaml  # noqa: PLC0415
    except ImportError:
        return None
    loader = yaml_loader(yaml)
    schemas = {}
    for name in os.listdir(schemas_dir):
        if name.endswith(".schema.json"):
            with open(os.path.join(schemas_dir, name), encoding="utf-8") as f:
                schemas[name[: -len(".schema.json")]] = json.load(f)
    declared, used = set(), collections.defaultdict(set)
    for name, root in schemas.items():
        if name not in ("forge", "personal"):
            declare(root, root, name, declared)
    for path in glob.glob("packs/**/*.yaml", recursive=True):
        kind = pack_file_kind(path)
        if kind not in schemas:
            continue
        try:
            with open(path, encoding="utf-8") as f:
                value = yaml.load(f, Loader=loader)  # noqa: S506
        except yaml.YAMLError:
            continue  # a pack case's deliberately broken file
        walk(value, schemas[kind], schemas[kind], kind, path, used)
    kept = kept_fields()
    unused = sorted(p for p in declared if not used.get(p) and p not in kept)
    once = sorted(p for p in declared if len(used.get(p, ())) == 1)
    return len(declared), unused, once


def main():
    args = sys.argv[1:]
    strict = "--strict" in args
    schemas = args[args.index("--schemas") + 1] if "--schemas" in args else None
    product = list(rust_files())
    rows = [
        ("sections read as JSON outside forge-packs (serde_json::from_value)",
         # astgrep.rs hands a rule to ast-grep's own config type: a third-party format, not a Forge section.
         count_lines(r"serde_json::from_value", product,
                     ("crates/forge-packs/", "crates/forge-check/src/exec/astgrep.rs")), 0),
        ("private copies of pack types (*Wire / *W structs) outside forge-packs",
         count_lines(r"struct [A-Za-z]+(Wire|W)\b", product, ("crates/forge-packs/",)), 0),
        ("files matching Enforcement:: outside forge-packs",
         files_matching(r"Enforcement::", product, ("crates/forge-packs/",)), 2),
        ("Claude Code tool-name literals outside the host adapter",
         count_lines(r'"(Bash|Edit|MultiEdit|Write|Read|NotebookEdit|NotebookRead|Grep|Glob)"', product,
                     ("crates/forge-app/src/host/",)), 0),
        # forge-packs' build.rs includes forge-core's YAML reader by #[path] and uses only its parser.
        ("#[allow(dead_code)] in product code",
         count_lines(r"allow\(dead_code", product, ("crates/forge-packs/build.rs",)), 0),
        ("lines of examples", sum(len(text(p).splitlines()) for p in glob.glob("crates/*/examples/**/*.rs",
                                                                                recursive=True)), 0),
        ("unused dependencies", len(unused_dependencies()), 0),
    ]
    if schemas:
        measured = schema_fields(schemas)
        if measured:
            declared, unused, once = measured
            rows.append((f"schema fields used by no bundled pack nor kept (of {declared})", len(unused), 0))
            rows.append(("schema fields used by exactly one bundled pack", len(once), None))
    rows.append(("product lines", product_lines(), None))
    failed = False
    width = max(len(r[0]) for r in rows)
    for name, value, target in rows:
        ok = target is None or value <= target
        failed |= not ok
        mark = "  " if target is None else ("ok" if ok else "--")
        print(f"{mark} {name:<{width}}  {value:>7}  {'' if target is None else 'target ' + str(target)}")
    if "-v" in args:
        print("\nunused dependencies:", ", ".join(unused_dependencies()) or "none")
        if schemas and measured:
            print("\nschema fields used by no pack:\n  " + "\n  ".join(measured[1]))
    return 1 if strict and failed else 0


if __name__ == "__main__":
    sys.exit(main())
