"""The Rust measures of a snapshot: every function of the crates, its role, calls and match arms."""

import re
from collections import Counter, defaultdict

from call_graph import CallGraph
from calls import Resolver
from rust_items import ItemParser
from rust_measures import rust_measures
from rust_syntax import balanced
from rust_uses import file_imports

ITEM_COUNTS = {
    "structs": re.compile(r"\bstruct\s+[A-Za-z_]"),
    "enums": re.compile(r"\benum\s+[A-Za-z_]"),
    "traits": re.compile(r"\btrait\s+[A-Za-z_]"),
    "match_exprs": re.compile(r"\bmatch\b"),
    "match_arms": re.compile(r"=>"),
    "unsafe": re.compile(r"\bunsafe\b"),
}
ATTRIBUTE = re.compile(r"#!?\s*\[")
ALLOW = re.compile(r"\b(allow|expect)\s*\(([^()]*)\)")
ATTR_STRING = re.compile(r'"([A-Za-z_][\w:]*)"')
EXPORT_ATTR = re.compile(r"no_mangle|export_name|proc_macro|ctor|main\b")
WORD = re.compile(r"[A-Za-z_]\w*")
SPACES = re.compile(r"[ \t\n]*")


def attribute_lints(src) -> tuple[Counter, set[str]]:
    """The `allow(...)`/`expect(...)` lints of a file's attributes, and the words of the strings in them
    (`#[serde(default = "name")]` names a function)."""
    lints, words = Counter(), set()
    for am in ATTRIBUTE.finditer(src.code):
        end = balanced(src.code, am.end() - 1, "[", "]")
        for al in ALLOW.finditer(src.code[am.start():end]):
            lints.update(f"{al.group(1)}({lint.strip()})" for lint in al.group(2).split(",") if lint.strip())
        words.update(w for s in ATTR_STRING.findall(src.text[am.start():end]) for w in s.split("::"))
    return lints, words


def role(f) -> str:
    if f.is_test:
        return "test"
    if f.part == "tests" or f.in_cfg_test or f.crate.endswith("-tests"):
        return "test-support"
    return "product"


def value_references(rust_files: dict, attr_words: set[str]) -> tuple[Counter, dict]:
    """Identifiers used other than as a call or a definition (a function passed as a value, imported, ...), and the
    crates mentioning each identifier."""
    value_refs = Counter(attr_words)
    crates_mentioning = defaultdict(set)
    for src in rust_files.values():
        code = src.code
        for m in WORD.finditer(code):
            w = m.group()
            crates_mentioning[w].add(src.crate)
            e = SPACES.match(code, m.end()).end()
            nxt = code[e:e + 1]
            if nxt not in ("(", "!") and not code[max(0, m.start() - 3):m.start()].rstrip().endswith("fn"):
                value_refs[w] += 1
    return value_refs, crates_mentioning


class Workspace:
    """Every function of the crates' Rust files, with what the per-crate counts and the call graph need."""

    def __init__(self, rust_files: dict, deps: dict):
        crate_of_ident = {c.replace("-", "_"): c for c in deps}
        self.fns = []
        self.per_crate = defaultdict(Counter)  # item counts
        self.allows = defaultdict(Counter)
        self.attr_words = set()
        self.imports = {}
        for path, src in sorted(rust_files.items()):
            parsed = ItemParser(src).parse()
            self.fns += parsed.fns
            self.per_crate[src.crate].update(impls=parsed.impls, trait_impls=parsed.trait_impls,
                                             **{k: len(rx.findall(src.code)) for k, rx in ITEM_COUNTS.items()})
            lints, words = attribute_lints(src)
            self.allows[src.crate].update(lints)
            self.attr_words |= words
            self.imports[path] = file_imports(src.code, src.crate, crate_of_ident)
        self.fns.sort(key=lambda f: (f.file, f.line, f.name))  # ids are positions in this order
        for i, f in enumerate(self.fns):
            f.id, f.role = i, role(f)


def uncalled(f, graph: CallGraph, value_refs: Counter, crates_mentioning: dict) -> bool:
    """A product function that is not `main`, a trait method or a trait impl method, that no call site names, no
    other text names, and, when `pub`, no other crate mentions."""
    exempt = f.role != "product" or f.name == "main" or f.parent == "trait" or bool(f.trait)
    named = graph.fan["in_sites", f.id] or graph.fan["in_ambiguous", f.id] or value_refs[f.name]
    elsewhere = f.vis.startswith("pub") and bool(crates_mentioning[f.name] - {f.crate})
    exported = any(EXPORT_ATTR.search(a) for a in f.attrs)
    return not (exempt or named or elsewhere or exported)


def function_row(f, graph: CallGraph, is_uncalled: bool) -> dict:
    row = {"id": f.id, "crate": f.crate, "file": f.file, "line": f.line, "end": f.end, "name": f.name,
           "label": f"{f.impl_type}::{f.name}" if f.impl_type else f.name, "type": f.impl_type, "trait": f.trait,
           "parent": f.parent, "vis": f.vis, "role": f.role, "self": f.has_self, "span": f.end - f.line + 1,
           "code_lines": f.code_lines, "match_arms": f.match_arms, "uncalled": is_uncalled}
    row.update(graph.row(f))
    return row


def analyse_rust(rust_files: dict, deps: dict, closure: dict) -> tuple[dict, list[dict]]:
    """(the snapshot's `rust` section, every function's row)."""
    ws = Workspace(rust_files, deps)
    graph = CallGraph(Resolver(ws.fns, ws.imports, deps, closure))
    for caller in ws.fns:
        graph.read(caller, rust_files[caller.file].code)
    value_refs, crates_mentioning = value_references(rust_files, ws.attr_words)
    functions = [function_row(f, graph, uncalled(f, graph, value_refs, crates_mentioning)) for f in ws.fns]
    return rust_measures(functions, graph, ws.per_crate, ws.allows, sorted(deps)), functions
