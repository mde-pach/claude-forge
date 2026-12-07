"""Call sites in a function body, and the functions each may call (README: "Calls")."""

import re
from collections import defaultdict, namedtuple

CALL = re.compile(
    r"(?:(?P<dot>\.)\s*|(?<![\w:.$#']))"
    r"(?P<path>(?:[A-Za-z_]\w*\s*(?:::\s*<[^;{}()]*?>\s*)?::\s*)*)"
    r"(?P<name>[A-Za-z_]\w*)\s*(?:::\s*<[^;{}()]*?>\s*)?\(")
FN_BEFORE = re.compile(r"\bfn\s*$")
KEYWORDS = {"if", "while", "match", "for", "loop", "return", "in", "as", "fn", "let", "mut", "ref", "move", "else",
            "where", "impl", "dyn", "unsafe", "async", "await", "break", "continue", "yield", "box", "use", "pub",
            "crate", "self", "super", "type", "static", "const", "struct", "enum", "trait", "mod", "union"}
TEST_PARTS = ("tests", "examples", "benches")  # parts whose code may use the crate's dev dependencies


class Call(namedtuple("Call", "name segs dot")):
    """A call site: `x.name(` (dot), `a::Type::name(` (segs: the path segments) or `name(`."""

    @property
    def kind(self) -> str:
        """The site's kind, a `calls` statistic."""
        return "method_sites" if self.dot else "path_sites" if self.segs else "bare_sites"


def call_sites(body: str):
    """The calls of a stripped body; `fn name(` is a definition, `if (`, `match (`... are not calls."""
    for m in CALL.finditer(body):
        name = m.group("name")
        path = re.sub(r"::<.*?>", "", re.sub(r"\s+", "", m.group("path")))
        segs = [p for p in path.split("::") if p]
        dot = m.group("dot") is not None
        definition = not dot and not segs and FN_BEFORE.search(body, max(0, m.start() - 8), m.start())
        if name not in KEYWORDS and not definition:
            yield Call(name, segs, dot)


class Resolver:
    """The functions a call site may call, among those named like it that the caller can see."""

    def __init__(self, fns, imports: dict, deps: dict, closure: dict):
        self.by_name = defaultdict(list)
        for f in fns:
            self.by_name[f.name].append(f)
        self.imports = imports  # file -> {name: crate it is imported from, None for an external crate}
        self.crate_of_ident = {c.replace("-", "_"): c for c in deps}
        self.reach = closure
        self.test_reach = {}  # with the dev dependencies and theirs
        for c in deps:
            dev = set(deps[c]["internal"]["dev"])
            self.test_reach[c] = closure.get(c, set()) | dev | set().union(*(closure.get(d, set()) for d in dev))

    def visible(self, caller, callee) -> bool:
        if callee.in_cfg_test and callee.file != caller.file:
            return False
        if callee.part == "tests":
            return caller.crate == callee.crate and caller.part == "tests"
        if caller.crate == callee.crate:
            return True
        if callee.crate.endswith("-tests"):
            return caller.part == "tests"
        reach = self.test_reach if caller.part in TEST_PARTS else self.reach
        return callee.crate in reach.get(caller.crate, set())

    def candidates(self, caller, call: Call) -> list:
        """By the receiver for a method call, by the last path segment for a path call, else by scope."""
        cands = [f for f in self.by_name.get(call.name, ()) if self.visible(caller, f)]
        if call.dot:
            return [f for f in cands if f.has_self]
        if call.segs:
            return self.path_candidates(caller, call.segs[-1], cands)
        return self.bare_candidates(caller, call.name, cands)

    def path_candidates(self, caller, q: str, cands: list) -> list:
        """The candidates of a path call whose last segment before the name is `q`: `Self`, a type, or a module."""
        imports = self.imports.get(caller.file, {})
        if q == "Self":
            own = caller.impl_type
            return [f for f in cands if own and own in (f.impl_type, f.trait)]
        if q[0].isupper():
            typed = [f for f in cands if q in (f.impl_type, f.trait)]
            src = imports.get(q)
            return ([f for f in typed if f.crate == src] or typed) if src and len(typed) > 1 else typed
        crate = caller.crate if q in ("crate", "self", "super") else self.crate_of_ident.get(q)
        if crate:
            return [f for f in cands if f.crate == crate and f.parent == "module"]
        # a module: none if it is an external crate's (std, serde, ...), else narrowed to the crate it is imported from
        src = imports.get(q, "?")
        in_module = [f for f in cands if src is not None and f.parent == "module" and q in f.module]
        return [f for f in in_module if f.crate == src] or in_module

    def bare_candidates(self, caller, name: str, cands: list) -> list:
        """Free functions, preferring the caller's file, then the crate a `use` imports the name from, then the
        caller's crate."""
        cands = [f for f in cands if f.parent == "module" or (f.parent == "fn" and f.file == caller.file)]
        same_file = [f for f in cands if f.file == caller.file]
        if same_file:
            return same_file
        src = self.imports.get(caller.file, {}).get(name, "?")
        if src == "?":
            return [f for f in cands if f.crate == caller.crate] or cands
        return [f for f in cands if f.crate == src]
