"""Reading an item's header in stripped Rust code: attributes, visibility, `fn` name and parameters, `impl` types."""

import re
from collections import namedtuple

ATTR_START = re.compile(r"\s*#!?\s*\[")
VIS = re.compile(r"\s*(pub(?:\s*\([^)]*\))?)\s+")
QUALS = re.compile(r'\s*((?:(?:const|async|unsafe|safe|default|extern(?:\s*"[^"]*")?)\s+)*)')
FN_HEAD = re.compile(r"fn\s+([A-Za-z_]\w*)")
IMPL_HEAD = re.compile(r"(?:unsafe\s+)?impl\b")
TRAIT_HEAD = re.compile(r"(?:(?:unsafe|auto)\s+)*trait\s+([A-Za-z_]\w*)")
MOD_HEAD = re.compile(r"mod\s+([A-Za-z_]\w*)\s*$")
CFG_TEST = re.compile(r"cfg\s*\(\s*test\s*\)")

# An item's header: its attributes, visibility, the text after the visibility and the text after the qualifiers
# (`const`, `async`, `unsafe`, `extern "C"`...).
Header = namedtuple("Header", "attrs vis after_vis after_q")


def balanced(code: str, i: int, open_c: str, close_c: str) -> int:
    """Index just past the bracket closing the one at `i` (the `>` of a `->` closes nothing)."""
    depth = 0
    for j in range(i, len(code)):
        c = code[j]
        if c == open_c:
            depth += 1
        elif c == close_c and code[j - 1:j + 1] != "->":
            depth -= 1
            if depth == 0:
                return j + 1
    return len(code)


def peel_attrs(header: str) -> tuple[list[str], str]:
    attrs = []
    rest = header
    while m := ATTR_START.match(rest):
        end = balanced(rest, m.end() - 1, "[", "]")
        attrs.append(rest[m.start():end].strip())
        rest = rest[end:]
    return attrs, rest.lstrip()


def read_header(header: str) -> Header:
    attrs, rest = peel_attrs(header)
    vm = VIS.match(rest)
    vis, after_vis = (vm.group(1).replace(" ", ""), rest[vm.end():]) if vm else ("", rest)
    return Header(attrs, vis, after_vis, after_vis[QUALS.match(after_vis).end():])


def type_name(s: str) -> str:
    s = s.strip()
    s = re.sub(r"^(?:&\s*(?:'\w+\s*)?(?:mut\s+)?|dyn\s+|\(\s*)+", "", s)
    m = re.match(r"(?:::)?((?:[A-Za-z_]\w*\s*::\s*)*)([A-Za-z_]\w*)", s)
    return m.group(2) if m else s[:40]


def parse_impl(rest: str) -> tuple[str, str | None]:
    """(type, trait or None) of an `impl` header: `impl<T> Trait<T> for Type<T> where ...`."""
    s = rest[IMPL_HEAD.match(rest).end():].strip()
    if s.startswith("<"):
        s = s[balanced(s, 0, "<", ">"):]
    s = re.split(r"\bwhere\b", s)[0]
    depth = 0
    for m in re.finditer(r"<|(?<!-)>|\bfor\b", s):  # the `for` outside any `<...>`
        if m.group() == "for" and depth == 0:
            return type_name(s[m.end():]), type_name(s[:m.start()].strip().lstrip("!"))
        depth += {"<": 1, ">": -1}.get(m.group(), 0)
    return type_name(s), None


def fn_params(head: str, name_end: int) -> str:
    """The parameter list of a `fn` header whose name ends at `name_end`, past its generics."""
    at = head.find("(", name_end)
    if at >= 0 and "<" in head[name_end:at]:
        at = head.find("(", balanced(head, head.find("<", name_end), "<", ">"))
    return head[at + 1:balanced(head, at, "(", ")") - 1] if at >= 0 else ""
