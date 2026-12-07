"""The functions and `impl` blocks of a Rust file, found by brace matching on its stripped code."""

import re

from lines import split_lines
from rust_syntax import FN_HEAD, IMPL_HEAD, MOD_HEAD, TRAIT_HEAD, CFG_TEST, fn_params, parse_impl, read_header
from rust_uses import module_of

TEST_ATTR = re.compile(r"^#\s*\[\s*(?:[\w]+::)*(?:test|rstest|test_case)\b")
SELF_PARAM = re.compile(r"^\s*(?:&\s*(?:'\w+\s+)?(?:mut\s+)?)?(?:mut\s+)?self\b")
BRACKETS = re.compile(r"[{};()\[\]]")


class Fn:
    __slots__ = ("crate", "file", "part", "module", "line", "end", "name", "impl_type", "trait", "parent", "vis",
                 "is_test", "in_cfg_test", "has_self", "body", "children", "attrs", "role", "code_lines",
                 "match_arms", "id")


class ItemParser:
    """Scopes are found by brace matching on stripped code; a `{` opens an item when the text since the previous
    `{`, `}` or `;` (its header) reads as one. A scope is a dict: its `kind` (fn, impl, trait, mod or block), the
    parenthesis depth it was opened at, and what its kind needs."""

    def __init__(self, src):
        self.src = src
        self.module = module_of(src.crate.replace("-", "_"), src.path.split("/", 2)[2])
        self.fns: list[Fn] = []
        self.impls = self.trait_impls = 0
        self.stack = []

    def parse(self) -> "ItemParser":
        boundary = paren = 0
        for m in BRACKETS.finditer(self.src.code):
            c, pos = m.group(), m.start()
            if c in "([":
                paren += 1
            elif c in ")]":
                paren = max(0, paren - 1)
            elif c == ";" and paren == 0:
                boundary = pos + 1
            elif c == "{":
                self.stack.append(self.open_scope(boundary, pos, paren))
                paren, boundary = 0, pos + 1
            elif c == "}":
                paren = self.close_scope(pos, paren)
                boundary = pos + 1
        self.finish()
        return self

    def open_scope(self, boundary: int, pos: int, paren: int) -> dict:
        scope = {"kind": "block", "paren": paren}
        if paren:
            return scope  # a closure or a literal inside parentheses, never an item
        h = read_header(self.src.code[boundary:pos])
        if fm := FN_HEAD.match(h.after_q):
            scope.update(kind="fn", fn=self.new_fn(h, fm, pos))
        elif IMPL_HEAD.match(h.after_vis):
            impl_type, trait = parse_impl(h.after_vis)
            self.impls += 1
            self.trait_impls += bool(trait)
            scope.update(kind="impl", type=impl_type, trait=trait)
        elif tm := TRAIT_HEAD.match(h.after_q):
            scope.update(kind="trait", type=tm.group(1), trait=tm.group(1))
        elif mm := MOD_HEAD.match(h.after_vis):
            scope.update(kind="mod", name=mm.group(1), cfg_test=any(CFG_TEST.search(a) for a in h.attrs))
        return scope

    def new_fn(self, h, fm: re.Match, pos: int) -> Fn:
        """The function whose header `h` names it at `fm` and whose body opens at `pos`."""
        f = Fn()
        f.crate, f.file, f.part = self.src.crate, self.src.path, self.src.part
        f.name, f.vis, f.attrs = fm.group(1), h.vis, h.attrs
        f.line = self.src.index.line(pos - len(h.after_q))  # the `fn` keyword
        enclosing = next((s["fn"] for s in reversed(self.stack) if s["kind"] == "fn"), None)
        direct = self.stack[-1] if self.stack else {"kind": "module"}
        if direct["kind"] in ("impl", "trait"):
            f.parent, f.impl_type, f.trait = direct["kind"], direct["type"], direct["trait"]
        else:
            f.parent, f.impl_type, f.trait = "fn" if enclosing else "module", None, None
        f.module = self.module + [s["name"] for s in self.stack if s["kind"] == "mod"]
        f.in_cfg_test = any(s.get("cfg_test") for s in self.stack)
        f.is_test = any(TEST_ATTR.match(a) for a in h.attrs)
        f.has_self = bool(SELF_PARAM.match(fn_params(h.after_q, fm.end())))
        f.body = [pos + 1, None]
        f.children = []
        if enclosing:
            enclosing.children.append(f)
        self.fns.append(f)
        return f

    def close_scope(self, pos: int, paren: int) -> int:
        """Closes the innermost scope at `pos`; returns the parenthesis depth to go on with."""
        if not self.stack:
            return paren
        scope = self.stack.pop()
        if scope["kind"] == "fn":
            self.end_fn(scope["fn"], pos)
        return scope["paren"]

    def end_fn(self, f: Fn, pos: int) -> None:
        f.body[1] = pos
        f.end = self.src.index.line(pos)

    def finish(self) -> None:
        """Ends the functions still open at the end of the file, and counts each one's non-blank lines."""
        nonblank = [bool(line.strip()) for line in split_lines(self.src.code)]
        for f in self.fns:
            if f.body[1] is None:
                self.end_fn(f, len(self.src.code))
            f.code_lines = sum(nonblank[f.line - 1:f.end])
