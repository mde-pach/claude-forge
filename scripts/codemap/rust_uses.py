"""Module paths and `use` declarations: where a file's imported names come from."""

import re

USE_DECL = re.compile(r"\buse\s+([^;]*);")


def module_of(crate_ident: str, rel: str) -> list[str]:
    """Module path of a file relative to its crate directory."""
    segs = rel[:-3].split("/") if rel.endswith(".rs") else rel.split("/")
    if segs and segs[0] == "src":
        segs = segs[1:]
    if segs and segs[-1] in ("lib", "main", "mod"):
        segs = segs[:-1]
    return [crate_ident] + segs


def join_path(*segs: str) -> str:
    return "::".join(s for s in segs if s)


def split_top_level(items: str) -> list[str]:
    """The comma-separated items of a `{...}` group, nested groups kept whole."""
    out, depth, start = [], 0, 0
    for i, c in enumerate(items):
        depth += {"{": 1, "}": -1}.get(c, 0)
        if c == "," and depth == 0:
            out.append(items[start:i])
            start = i + 1
    return out + [items[start:]]


def use_leaf(prefix: str, s: str) -> list[tuple[str, str]]:
    """One imported path (`a::b`, `a::b as c`, `a::{self}`); a glob (`a::*`) imports no name we can see."""
    m = re.match(r"(.*?)\s+as\s+(\w+)$", s)
    s, alias = (m.group(1).strip(), m.group(2)) if m else (s, None)
    full = join_path(prefix, s)
    last = full.split("::")[-1].strip()
    if last == "*":
        return []
    if last == "self":
        full = full.rsplit("::", 1)[0]
        last = full.split("::")[-1]
    return [(alias or last, full.replace(" ", ""))]


def expand_use(tree: str, prefix: str = "") -> list[tuple[str, str]]:
    """`a::b::{c, d as e, f::*}` -> [(local name, full path)]."""
    s = tree.strip()
    if not s:
        return []
    brace = s.find("{")
    if brace < 0:
        return use_leaf(prefix, s)
    base = join_path(prefix, s[:brace].strip().rstrip(":").strip())
    return [pair for item in split_top_level(s[brace + 1: s.rfind("}")]) for pair in expand_use(item, base)]


def file_imports(code: str, crate: str, crate_of_ident: dict[str, str]) -> dict[str, str | None]:
    """Each name a file's `use` declarations import -> the workspace crate it comes from, None for an external one."""
    imports = {}
    for um in USE_DECL.finditer(code):
        for local, full in expand_use(um.group(1)):
            root = full.lstrip(":").split("::")[0]
            imports[local] = crate if root in ("crate", "self", "super") else crate_of_ident.get(root)
    return imports
