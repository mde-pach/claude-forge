"""The workspace crates' dependencies, from each `crates/*/Cargo.toml` (README: "Dependencies")."""

import itertools
import re
import tomllib
from collections import defaultdict

MANIFEST = re.compile(r"crates/([^/]+)/Cargo\.toml")
DEP_KINDS = (("normal", "dependencies"), ("dev", "dev-dependencies"), ("build", "build-dependencies"))


def parse_toml(raw: bytes) -> dict:
    try:
        return tomllib.loads(raw.decode("utf-8", "replace"))
    except tomllib.TOMLDecodeError:
        return {}


def crate_dependencies(manifest: dict, names: dict[str, str]) -> dict:
    """{internal|external: {normal|dev|build: sorted names}}; a workspace crate is named by its directory. The
    `[target.*]` tables count too."""
    tables = [manifest, *(manifest.get("target") or {}).values()]
    found = defaultdict(set)
    for table, (kind, key) in itertools.product(tables, DEP_KINDS):
        for dep, spec in (table.get(key) or {}).items():
            real = spec.get("package", dep) if isinstance(spec, dict) else dep
            found["internal" if real in names else "external", kind].add(names.get(real, real))
    return {side: {kind: sorted(found[side, kind]) for kind, _ in DEP_KINDS} for side in ("internal", "external")}


def layers(deps: dict) -> dict[str, int]:
    """0 for a crate with no normal workspace dependency, else one more than its highest dependency's."""
    layer = {}

    def depth(c, seen=()):
        if c in seen:
            return 0
        if c not in layer:
            layer[c] = 1 + max((depth(x, seen + (c,)) for x in deps[c]["internal"]["normal"]), default=-1)
        return layer[c]

    for c in deps:
        depth(c)
    return layer


def reachable(deps: dict) -> dict[str, set[str]]:
    """The workspace crates each crate depends on, directly or not (normal dependencies)."""
    closure = {}
    for c in deps:
        seen, todo = set(), list(deps[c]["internal"]["normal"])
        while todo:
            x = todo.pop()
            if x not in seen:
                seen.add(x)
                todo.extend(deps[x]["internal"]["normal"])
        closure[c] = seen
    return closure


def read_manifests(files: dict[str, bytes]):
    """(dependencies, layers, transitive closure, reduced edges: those no longer path implies)."""
    crates = {m.group(1): parse_toml(files[path]) for path in sorted(files) if (m := MANIFEST.fullmatch(path))}
    names = {(m.get("package") or {}).get("name", d): d for d, m in crates.items()}
    deps = {d: crate_dependencies(m, names) for d, m in crates.items()}
    closure = reachable(deps)
    reduced = [[c, d] for c in sorted(deps) for d in deps[c]["internal"]["normal"]
               if not any(d in closure[o] for o in deps[c]["internal"]["normal"] if o != d)]
    return deps, layers(deps), closure, reduced
