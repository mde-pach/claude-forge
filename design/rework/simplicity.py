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
        if not include_tests and path.startswith("crates/forge-tests/"):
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
                m = re.match(r"^([A-Za-z0-9_-]+)\s*=", line)
                if m:
                    deps.append(m.group(1))
        sources = "".join(text(p) for p in glob.glob(f"{crate}/**/*.rs", recursive=True))
        for dep in deps:
            ident = dep.replace("-", "_")
            if not re.search(rf"\b{ident}\b", sources):
                unused.append(f"{os.path.basename(crate)}:{dep}")
    return unused


def schema_fields(schemas_dir):
    """(declared, used by no bundled pack file) over the generated schemas, condition fields counted once."""
    try:
        import yaml  # noqa: PLC0415
    except ImportError:
        return None
    schemas = {}
    for name in os.listdir(schemas_dir):
        if name.endswith(".schema.json"):
            with open(os.path.join(schemas_dir, name), encoding="utf-8") as f:
                schemas[name[: -len(".schema.json")]] = json.load(f)

    def resolve(s, root):
        while isinstance(s, dict) and "$ref" in s:
            s = root.get("$defs", root.get("definitions", {})).get(s["$ref"].split("/")[-1], {})
        return s

    declared, used = set(), collections.defaultdict(set)

    def norm(path):
        i = path.find(".when")
        return "when" + path[i + 5 :] if i >= 0 else path

    def declare(s, root, path, depth=0, seen=()):
        if isinstance(s, dict) and "$ref" in s:
            if s["$ref"] in seen:
                return
            seen = seen + (s["$ref"],)
        s = resolve(s, root)
        if depth > 8 or not isinstance(s, dict):
            return
        for k, v in s.get("properties", {}).items():
            p = path + "." + k
            if ".tests" not in p:
                declared.add(norm(p))
            declare(v, root, p, depth + 1, seen)
        for key in ("items", "additionalProperties"):
            if isinstance(s.get(key), dict):
                declare(s[key], root, path + ("[]" if key == "items" else ".*"), depth + 1, seen)
        for key in ("oneOf", "anyOf", "allOf"):
            for x in s.get(key, []):
                declare(x, root, path, depth + 1, seen)

    def walk(v, s, root, path, f, depth=0):
        s = resolve(s, root)
        if depth > 14 or not isinstance(s, dict):
            return
        alts = [s] + [resolve(x, root) for k in ("oneOf", "anyOf", "allOf") for x in s.get(k, [])]
        if isinstance(v, dict):
            for k, x in v.items():
                for a in alts:
                    if isinstance(a, dict) and k in a.get("properties", {}):
                        p = path + "." + k
                        used[norm(p)].add(f)
                        walk(x, a["properties"][k], root, p, f, depth + 1)
                        break
                else:
                    for a in alts:
                        if isinstance(a, dict) and isinstance(a.get("additionalProperties"), dict):
                            walk(x, a["additionalProperties"], root, path + ".*", f, depth + 1)
                            break
        elif isinstance(v, list):
            for a in alts:
                if isinstance(a, dict) and isinstance(a.get("items"), dict):
                    for x in v:
                        walk(x, a["items"], root, path + "[]", f, depth + 1)
                    break

    for name, root in schemas.items():
        if name in ("forge", "personal"):
            continue
        declare(root, root, name)
    kinds = {"rules": "rule", "policies": "policy", "capabilities": "capability", "setups": "setup",
             "tools": "tool", "roles": "role", "commands": "command"}
    for path in glob.glob("packs/**/*.yaml", recursive=True):
        parts = os.path.relpath(path, "packs").split("/")
        if "data" in parts[:-1] or "extensions" in parts[:-1]:
            continue
        kind = next((kinds[p] for p in parts[:-1] if p in kinds), None)
        if parts[-1] == "pack.yaml":
            kind = "pack"
        elif parts[-1] == "ecosystem.yaml":
            kind = "ecosystem"
        if kind not in schemas:
            continue
        try:
            with open(path, encoding="utf-8") as f:
                value = yaml.safe_load(f)
        except yaml.YAMLError:
            continue  # a pack case's deliberately broken file
        walk(value, schemas[kind], schemas[kind], kind, path)
    unused = sorted(p for p in declared if not used.get(p))
    once = sorted(p for p in declared if len(used.get(p, ())) == 1)
    return len(declared), unused, once


def main():
    args = sys.argv[1:]
    strict = "--strict" in args
    schemas = args[args.index("--schemas") + 1] if "--schemas" in args else None
    product = list(rust_files())
    rows = [
        ("sections read as JSON outside forge-packs (serde_json::from_value)",
         count_lines(r"serde_json::from_value", product, ("crates/forge-packs/",)), 0),
        ("private copies of pack types (*Wire / *W structs) outside forge-packs",
         count_lines(r"struct [A-Za-z]+(Wire|W)\b", product, ("crates/forge-packs/",)), 0),
        ("files matching Enforcement:: outside forge-packs",
         files_matching(r"Enforcement::", product, ("crates/forge-packs/",)), 2),
        ("Claude Code tool-name literals outside the host adapter",
         count_lines(r'"(Bash|Edit|MultiEdit|Write|Read|NotebookEdit|NotebookRead|Grep|Glob)"', product,
                     ("crates/forge-app/src/host/",)), 0),
        ("#[allow(dead_code)] in product code", count_lines(r"allow\(dead_code", product), 0),
        ("lines of examples", sum(len(text(p).splitlines()) for p in glob.glob("crates/*/examples/**/*.rs",
                                                                                recursive=True)), 0),
        ("unused dependencies", len(unused_dependencies()), 0),
    ]
    if schemas:
        measured = schema_fields(schemas)
        if measured:
            declared, unused, once = measured
            rows.append((f"schema fields used by no bundled pack (of {declared})", len(unused), 0))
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
