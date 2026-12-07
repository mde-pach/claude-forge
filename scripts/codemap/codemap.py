#!/usr/bin/env python3
"""codemap: a static, reproducible map of the Forge repository.

    codemap.py snapshot [--rev REV] [--out FILE.json]   measure a revision (default: the working tree)
    codemap.py page SNAP.json... --out FILE.html         one self-contained page with every snapshot inline

Python 3.11 standard library only. The measures and their approximations are described in README.md.
The call graph is lexical: call sites are found by name in comment- and string-free text, and resolved to
definitions by name. It is not what rustc sees.
"""

from __future__ import annotations

import argparse
import bisect
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import time
import tomllib
from collections import Counter, defaultdict

SCHEMA = 2  # 2: a pack file's group is its innermost (sub-)pack
VERSION = "1.0.0"
HERE = os.path.dirname(os.path.abspath(__file__))
TEMPLATE = os.path.join(HERE, "page_template.html")
TRANSIENT = os.path.join(HERE, "transient.txt")

# Paths never measured. `.claude/` is local agent settings, `scripts/codemap/out/` this tool's own output; the docs
# build products are not sources.
EXCLUDE_PREFIXES = (".claude/", "target/", "scripts/codemap/out/")
DOCS_EXCLUDED_SEGMENTS = {"node_modules", "dist", ".data"}

CONFIG_TOP = {
    ".github", ".cargo", ".config", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rust-toolchain",
    "clippy.toml", "rustfmt.toml", ".gitignore", ".git-blame-ignore-revs", ".gitattributes",
}
DIST_TOP = {"npm", "python", "install.sh"}
PACK_KINDS = ("rules", "policies", "tools", "roles", "capabilities", "setups", "commands", "data", "extensions")
LENGTH_BINS = [(1, 5), (6, 10), (11, 20), (21, 30), (31, 50), (51, 75), (76, 100), (101, 150), (151, 200),
               (201, 300), (301, None)]
TOP_N = 30


# --------------------------------------------------------------------------------------------- git and files

def git(repo: str, *args: str, binary: bool = False):
    out = subprocess.run(["git", "-C", repo, *args], capture_output=True, check=True).stdout
    return out if binary else out.decode("utf-8", "replace")


def excluded(path: str) -> bool:
    if path.startswith(EXCLUDE_PREFIXES):
        return True
    parts = path.split("/")
    return parts[0] == "docs" and any(p in DOCS_EXCLUDED_SEGMENTS for p in parts[1:])


def read_rev(repo: str, rev: str) -> dict[str, bytes]:
    """Every regular file of `rev`, read from `git archive` in memory: the checkout is never touched."""
    data = git(repo, "archive", "--format=tar", rev, binary=True)
    files = {}
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        for member in tar.getmembers():
            if member.isfile() and not excluded(member.name):
                files[member.name] = tar.extractfile(member).read()
    return files


def read_worktree(repo: str) -> dict[str, bytes]:
    """The files `git add -A` would commit: tracked files as they are on disk, plus untracked, unignored ones."""
    listed = git(repo, "ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0")
    files = {}
    for path in sorted(set(p for p in listed if p)):
        full = os.path.join(repo, path)
        if excluded(path) or os.path.islink(full) or not os.path.isfile(full):
            continue
        with open(full, "rb") as fh:
            files[path] = fh.read()
    return files


def classify(path: str, pack_dirs: frozenset[str] = frozenset()) -> tuple[str, str, str, str]:
    """(area, group, part, kind) of a repository path. A pack file's group is its innermost pack: the nearest
    folder holding a `pack.yaml`, as a path under `packs/` (`typescript/nextjs`), so sub-packs are their own groups."""
    parts = path.split("/")
    top = parts[0]
    name = parts[-1]
    if top == "crates" and len(parts) > 2:
        crate = parts[1]
        sub = parts[2]
        test_crate = crate.endswith("-tests")
        if sub == "build.rs":
            part = "build"
        elif sub in ("src", "tests", "examples", "benches"):
            part = sub
        elif sub == "Cargo.toml":
            part = "manifest"
        elif sub.lower().startswith("readme"):
            part = "readme"
        else:
            part = "other"
        if name.endswith(".rs"):
            kind = "rust-tests" if (part == "tests" or test_crate) else "rust"
        elif part == "manifest":
            kind = "config"
        elif part == "readme":
            kind = "docs"
        else:
            kind = "other"
        return "crates", crate, part, kind
    if top == "packs" and len(parts) > 1:
        depth = len(parts) - 1
        while depth > 2 and "/".join(parts[:depth]) not in pack_dirs:
            depth -= 1
        pack = "/".join(parts[1:depth]) if len(parts) > 2 else "(root)"
        inner = parts[depth:]
        part = "other"
        if name == "pack.yaml":
            part = "pack.yaml"
        elif name == "ecosystem.yaml":
            part = "ecosystem"
        else:
            kinds = [seg for seg in inner[:-1] if seg in PACK_KINDS]
            if kinds:
                part = kinds[-1]  # the innermost kind folder
        return "packs", pack, part, "packs"
    if top == "spec":
        return "spec", os.path.splitext(name)[0] if len(parts) == 2 else parts[1], "chapter", "spec"
    if top == "docs":
        if len(parts) == 2:
            group = "(root)"
        elif parts[1] == "src" and len(parts) > 3:
            group = "src/" + parts[2]
        else:
            group = parts[1]
        return "docs", group, "site", "docs"
    if top == "schemas":
        return "schemas", parts[1] if len(parts) > 2 else "(root)", "schema", "schemas"
    if top == "design":
        return "design", parts[1] if len(parts) > 2 else "(root)", "design", "docs"
    if top in CONFIG_TOP:
        return "ci-config", top, "config", "config"
    if top == "tests":
        return "e2e", parts[1] if len(parts) > 2 else "(root)", "e2e", "other"
    if top == "fixtures":
        return "fixtures", "/".join(parts[1:3]) if len(parts) > 3 else parts[1] if len(parts) > 2 else "(root)", \
            "fixture", "other"
    if top in DIST_TOP:
        return "distribution", top, "distribution", "other"
    if len(parts) == 1 and (name.endswith(".md") or name == "LICENSE"):
        return "root-docs", name, "doc", "docs"
    return "other", top, "other", "other"


# ------------------------------------------------------------------------------------------- line counting

HASH_COMMENT_EXT = {".yaml", ".yml", ".toml", ".py", ".sh", ".bash", ".cfg", ".ini", ".gitignore", ".dockerignore",
                    ".env", ".example"}
C_COMMENT_EXT = {".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".css", ".scss", ".jsonc", ".java", ".kt", ".go",
                 ".c", ".h", ".cpp", ".swift", ".dart", ".cs", ".php", ".scala"}


def physical_lines(text: str) -> int:
    """Lines as `wc -l` counts them, plus one for a last line without a newline."""
    if not text:
        return 0
    return text.count("\n") + (0 if text.endswith("\n") else 1)


def split_lines(text: str) -> list[str]:
    lines = text.split("\n")
    if text.endswith("\n"):
        lines.pop()
    return lines


def count_generic(path: str, text: str) -> tuple[int, int, int]:
    """(code, comment, blank) for non-Rust files. Prose files count every non-blank line as content (code)."""
    name = os.path.basename(path)
    ext = os.path.splitext(name)[1].lower() or ("." + name.lstrip(".").lower() if name.startswith(".") else "")
    if name in ("Dockerfile", "Makefile") or name.startswith("Dockerfile"):
        ext = ".sh"
    code = comment = blank = 0
    in_block = False
    for line in split_lines(text):
        s = line.strip()
        if not s:
            if in_block:
                comment += 1
            else:
                blank += 1
            continue
        if ext in HASH_COMMENT_EXT:
            if s.startswith("#"):
                comment += 1
            else:
                code += 1
        elif ext in C_COMMENT_EXT:
            if in_block:
                comment += 1
                if "*/" in s:
                    in_block = False
            elif s.startswith("//"):
                comment += 1
            elif s.startswith("/*"):
                comment += 1
                in_block = "*/" not in s[2:]
            else:
                code += 1
        elif ext in (".html", ".astro", ".svg", ".xml", ".vue", ".svelte"):
            if in_block:
                comment += 1
                if "-->" in s:
                    in_block = False
            elif s.startswith("<!--"):
                comment += 1
                in_block = "-->" not in s
            else:
                code += 1
        else:
            code += 1
    return code, comment, blank


# ------------------------------------------------------------------------------------------- the Rust lexer

RUST_TOKEN = re.compile(r'//|/\*|(?<![\w])(?:b|c)?r#*"|(?<![\w])[bc]?"|\'')
RUST_STR_BODY = re.compile(r'(?:[^"\\]|\\.)*"', re.S)
RUST_CHAR = re.compile(r"'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,8}\}|.))'")


def blank_out(s: str) -> str:
    return "\n".join(" " * len(p) for p in s.split("\n"))


def strip_rust(text: str):
    """Returns (code, comment_spans, string_spans): `code` has the same length and newlines as `text`, with
    comments blanked and string/char literal contents replaced by spaces (the quotes stay)."""
    out = []
    comments = []
    strings = []
    n = len(text)
    i = 0
    while True:
        m = RUST_TOKEN.search(text, i)
        if not m:
            out.append(text[i:])
            break
        s = m.start()
        tok = m.group()
        out.append(text[i:s])
        if tok == "//":
            e = text.find("\n", s)
            e = n if e < 0 else e
            comments.append((s, e))
            out.append(blank_out(text[s:e]))
            i = e
        elif tok == "/*":
            depth, j = 1, s + 2
            while depth and j < n:
                a = text.find("/*", j)
                b = text.find("*/", j)
                if b < 0:
                    j = n
                    break
                if 0 <= a < b:
                    depth, j = depth + 1, a + 2
                else:
                    depth, j = depth - 1, b + 2
            comments.append((s, j))
            out.append(blank_out(text[s:j]))
            i = j
        elif tok.endswith('"') and "r" in tok:
            closing = '"' + "#" * tok.count("#")
            e = text.find(closing, m.end())
            if e < 0:
                body_end, e = n, n
            else:
                body_end, e = e, e + len(closing)
            strings.append((s, e))
            out.append(tok + blank_out(text[m.end():body_end]) + text[body_end:e])
            i = e
        elif tok.endswith('"'):
            bm = RUST_STR_BODY.match(text, m.end())
            e = bm.end() if bm else n
            strings.append((s, e))
            out.append(tok + blank_out(text[m.end():e - 1]) + text[e - 1:e])
            i = e
        else:  # a quote: a char literal or a lifetime
            cm = RUST_CHAR.match(text, s)
            if cm:
                strings.append((s, cm.end()))
                out.append("'" + " " * (cm.end() - s - 2) + "'")
                i = cm.end()
            else:
                out.append("'")
                i = s + 1
    code = "".join(out)
    assert len(code) == len(text)
    return code, comments, strings


class LineIndex:
    def __init__(self, text: str):
        self.nl = [m.start() for m in re.finditer("\n", text)]

    def line(self, pos: int) -> int:
        """1-based line of a character offset."""
        return bisect.bisect_left(self.nl, pos) + 1


def count_rust_lines(text: str, code: str, comments, strings, index: LineIndex) -> tuple[int, int, int]:
    comment_lines = set()
    for s, e in comments:
        comment_lines.update(range(index.line(s), index.line(max(s, e - 1)) + 1))
    string_lines = set()
    for s, e in strings:
        string_lines.update(range(index.line(s), index.line(max(s, e - 1)) + 1))
    c = cm = b = 0
    for no, line in enumerate(split_lines(code), 1):
        if line.strip() or no in string_lines:
            c += 1
        elif no in comment_lines:
            cm += 1
        else:
            b += 1
    return c, cm, b


# ------------------------------------------------------------------------------------- Rust items and calls

ATTR_START = re.compile(r"\s*#!?\s*\[")
VIS = re.compile(r"\s*(pub(?:\s*\([^)]*\))?)\s+")
QUALS = re.compile(r'\s*((?:(?:const|async|unsafe|safe|default|extern(?:\s*"[^"]*")?)\s+)*)')
FN_HEAD = re.compile(r"fn\s+([A-Za-z_]\w*)")
IMPL_HEAD = re.compile(r"(?:unsafe\s+)?impl\b")
TRAIT_HEAD = re.compile(r"(?:(?:unsafe|auto)\s+)*trait\s+([A-Za-z_]\w*)")
MOD_HEAD = re.compile(r"mod\s+([A-Za-z_]\w*)\s*$")
TYPE_HEAD = re.compile(r"(?:struct|enum|union)\s+([A-Za-z_]\w*)")
TEST_ATTR = re.compile(r"^#\s*\[\s*(?:[\w]+::)*(?:test|rstest|test_case)\b")
SELF_PARAM = re.compile(r"^\s*(?:&\s*(?:'\w+\s+)?(?:mut\s+)?)?(?:mut\s+)?self\b")
CALL = re.compile(
    r"(?:(?P<dot>\.)\s*|(?<![\w:.$#']))"
    r"(?P<path>(?:[A-Za-z_]\w*\s*(?:::\s*<[^;{}()]*?>\s*)?::\s*)*)"
    r"(?P<name>[A-Za-z_]\w*)\s*(?:::\s*<[^;{}()]*?>\s*)?\(")
FN_BEFORE = re.compile(r"\bfn\s*$")
KEYWORDS = {"if", "while", "match", "for", "loop", "return", "in", "as", "fn", "let", "mut", "ref", "move", "else",
            "where", "impl", "dyn", "unsafe", "async", "await", "break", "continue", "yield", "box", "use", "pub",
            "crate", "self", "super", "type", "static", "const", "struct", "enum", "trait", "mod", "union"}
# Methods of the standard library's common types and traits. A `.name(` call with one of these names may be on a
# std type even when the workspace defines a method of that name, so it is never counted as resolved.
STD_METHODS = set("""
len is_empty push push_str pop insert remove get get_mut contains contains_key iter iter_mut into_iter next map
map_err and_then or_else ok err ok_or ok_or_else unwrap unwrap_or unwrap_or_else unwrap_or_default expect clone
cloned copied to_string to_owned as_str as_ref as_mut as_deref as_slice as_bytes as_path borrow borrow_mut into
from try_from try_into collect extend filter filter_map find find_map any all count sum max min max_by min_by
max_by_key min_by_key sort sort_by sort_by_key sort_unstable dedup retain truncate clear drain entry or_insert
or_insert_with or_default and_modify keys values values_mut first last split splitn rsplit split_once
rsplit_once trim trim_start trim_end starts_with ends_with strip_prefix strip_suffix replace lines chars bytes
parse join display fmt write write_str write_all flush read read_to_string read_line lock take skip zip chain rev
enumerate peekable fold flat_map flatten position windows chunks get_or_insert_with is_some is_none is_ok is_err
eq ne cmp partial_cmp hash default to_vec to_lowercase to_uppercase to_ascii_lowercase exists is_file is_dir
file_name extension parent join_path with_extension to_path_buf to_str to_string_lossy canonicalize send recv
spawn wait kill status output stdout stderr stdin finish build new_line deref deref_mut drop with_capacity
reserve resize split_off append is_char_boundary find_iter captures is_match matches char_indices last_mut
first_mut get_or_init set swap replace_range ends contains_str cmp_by step_by by_ref rposition rfind next_back
inspect for_each try_for_each sum_by copied_from to_le_bytes from_str update finalize digest
""".split())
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
USE_DECL = re.compile(r"\buse\s+([^;]*);")
WORD = re.compile(r"[A-Za-z_]\w*")
SPACES = re.compile(r"[ \t\n]*")


def balanced(code: str, i: int, open_c: str, close_c: str) -> int:
    """Index just past the bracket closing the one at `i`."""
    depth = 0
    n = len(code)
    while i < n:
        c = code[i]
        if c == open_c:
            depth += 1
        elif c == close_c:
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return n


def peel_attrs(header: str) -> tuple[list[str], str]:
    attrs = []
    rest = header
    while True:
        m = ATTR_START.match(rest)
        if not m:
            return attrs, rest.lstrip()
        end = balanced(rest, m.end() - 1, "[", "]")
        attrs.append(rest[m.start():end].strip())
        rest = rest[end:]


def skip_angles(s: str, i: int) -> int:
    """Index past a `<...>` starting at `i` (`->` does not close it)."""
    depth = 0
    n = len(s)
    while i < n:
        c = s[i]
        if c == "<":
            depth += 1
        elif c == ">" and not (i > 0 and s[i - 1] == "-"):
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return n


def type_name(s: str) -> str:
    s = s.strip()
    s = re.sub(r"^(?:&\s*(?:'\w+\s*)?(?:mut\s+)?|dyn\s+|\(\s*)+", "", s)
    m = re.match(r"(?:::)?((?:[A-Za-z_]\w*\s*::\s*)*)([A-Za-z_]\w*)", s)
    return m.group(2) if m else s[:40]


def parse_impl(rest: str) -> tuple[str, str | None]:
    s = rest[IMPL_HEAD.match(rest).end():].strip()
    if s.startswith("<"):
        s = s[skip_angles(s, 0):]
    s = re.split(r"\bwhere\b", s)[0]
    # split on a top-level `for`
    depth = 0
    for m in re.finditer(r"<|>|\bfor\b", s):
        t = m.group()
        if t == "<":
            depth += 1
        elif t == ">":
            if m.start() > 0 and s[m.start() - 1] == "-":
                continue
            depth -= 1
        elif depth == 0:
            trait = s[:m.start()].strip().lstrip("!")
            return type_name(s[m.end():]), type_name(trait)
    return type_name(s), None


def module_of(crate_ident: str, rel: str) -> list[str]:
    """Module path of a file relative to its crate directory."""
    segs = rel[:-3].split("/") if rel.endswith(".rs") else rel.split("/")
    if segs and segs[0] == "src":
        segs = segs[1:]
    if segs and segs[-1] in ("lib", "main", "mod"):
        segs = segs[:-1]
    return [crate_ident] + segs


def expand_use(tree: str) -> list[tuple[str, str]]:
    """`a::b::{c, d as e, f::*}` -> [(local name, full path)]."""
    out = []

    def walk(prefix: str, s: str):
        s = s.strip()
        if not s:
            return
        brace = s.find("{")
        if brace >= 0:
            head = s[:brace].strip().rstrip(":").strip()
            inner = s[brace + 1: s.rfind("}")]
            base = (prefix + "::" + head) if prefix and head else (prefix or head)
            depth, start = 0, 0
            for i, c in enumerate(inner):
                if c == "{":
                    depth += 1
                elif c == "}":
                    depth -= 1
                elif c == "," and depth == 0:
                    walk(base, inner[start:i])
                    start = i + 1
            walk(base, inner[start:])
            return
        alias = None
        m = re.match(r"(.*?)\s+as\s+(\w+)$", s)
        if m:
            s, alias = m.group(1).strip(), m.group(2)
        full = (prefix + "::" + s) if prefix else s
        last = full.split("::")[-1].strip()
        if last == "*":
            return
        if last == "self":
            full = full.rsplit("::", 1)[0]
            last = full.split("::")[-1]
        out.append((alias or last, full.replace(" ", "")))

    walk("", tree)
    return out


class Fn:
    __slots__ = ("crate", "file", "part", "module", "line", "end", "name", "impl_type", "trait", "parent", "vis",
                 "is_test", "in_cfg_test", "has_self", "body", "children", "attrs", "role", "code_lines",
                 "match_arms", "id")


def parse_rust_file(crate: str, path: str, part: str, code: str, index: LineIndex, line_kinds: list[str]):
    """Functions of one file. Scopes are found by brace matching on stripped code; a `{` opens an item when the
    text since the previous `{`, `}` or `;` (its header) reads as one."""
    rel = path.split("/", 2)[2]
    crate_ident = crate.replace("-", "_")
    base_module = module_of(crate_ident, rel)
    fns: list[Fn] = []
    impls = trait_impls = 0
    stack = []  # scopes: dicts {kind, ...}
    boundary = 0
    paren = 0
    for m in re.finditer(r"[{};()\[\]]", code):
        c = m.group()
        pos = m.start()
        if c in "([":
            paren += 1
            continue
        if c in ")]":
            paren = max(0, paren - 1)
            continue
        if c == ";":
            if paren == 0:
                boundary = pos + 1
            continue
        if c == "{":
            header = code[boundary:pos]
            scope = {"kind": "block", "paren": paren, "open": pos}
            attrs, rest = peel_attrs(header) if paren == 0 else ([], "")
            vm = VIS.match(rest)
            vis = vm.group(1).replace(" ", "") if vm else ""
            after_vis = rest[vm.end():] if vm else rest
            qm = QUALS.match(after_vis)
            after_q = after_vis[qm.end():]
            fm = FN_HEAD.match(after_q) if paren == 0 else None
            if fm:
                f = Fn()
                f.crate, f.file, f.part, f.name, f.vis = crate, path, part, fm.group(1), vis
                f.attrs = attrs
                f.line = index.line(boundary + len(header) - len(after_q))  # the `fn` keyword
                direct = stack[-1] if stack else None
                f.parent = direct["kind"] if direct and direct["kind"] in ("impl", "trait") else (
                    "fn" if any(s["kind"] == "fn" for s in stack) else "module")
                f.impl_type = direct.get("type") if f.parent == "impl" else (
                    direct.get("name") if f.parent == "trait" else None)
                f.trait = direct.get("trait") if f.parent == "impl" else (
                    direct.get("name") if f.parent == "trait" else None)
                mods = [s["name"] for s in stack if s["kind"] == "mod"]
                f.module = base_module + mods
                f.in_cfg_test = any(s.get("cfg_test") for s in stack)
                f.is_test = any(TEST_ATTR.match(a) for a in attrs)
                params_at = after_q.find("(", fm.end())
                if params_at >= 0 and "<" in after_q[fm.end():params_at]:
                    g = after_q.find("<", fm.end())
                    params_at = after_q.find("(", skip_angles(after_q, g))
                params = after_q[params_at + 1:balanced(after_q, params_at, "(", ")") - 1] if params_at >= 0 else ""
                f.has_self = bool(SELF_PARAM.match(params))
                f.body = [pos + 1, None]
                f.children = []
                enclosing_fn = next((s["fn"] for s in reversed(stack) if s["kind"] == "fn"), None)
                if enclosing_fn is not None:
                    enclosing_fn.children.append(f)
                scope.update(kind="fn", fn=f)
                fns.append(f)
            elif paren == 0 and IMPL_HEAD.match(after_vis):
                t, tr = parse_impl(after_vis)
                impls += 1
                trait_impls += 1 if tr else 0
                scope.update(kind="impl", type=t, trait=tr)
            elif paren == 0 and TRAIT_HEAD.match(after_q):
                scope.update(kind="trait", name=TRAIT_HEAD.match(after_q).group(1))
            elif paren == 0 and MOD_HEAD.match(after_vis):
                scope.update(kind="mod", name=MOD_HEAD.match(after_vis).group(1),
                             cfg_test=any(re.search(r"cfg\s*\(\s*test\s*\)", a) for a in attrs))
            elif paren == 0 and TYPE_HEAD.match(after_vis):
                scope.update(kind="type")
            stack.append(scope)
            paren = 0
            boundary = pos + 1
            continue
        # "}"
        if stack:
            scope = stack.pop()
            paren = scope["paren"]
            if scope["kind"] == "fn":
                f = scope["fn"]
                f.body[1] = pos
                f.end = index.line(pos)
        boundary = pos + 1
    for f in fns:
        if f.body[1] is None:
            f.body[1] = len(code)
            f.end = index.line(len(code))
        f.code_lines = sum(1 for k in line_kinds[f.line - 1:f.end] if k == "c")
    return fns, impls, trait_impls


# ----------------------------------------------------------------------------------------------- Cargo deps

def read_manifests(files: dict[str, bytes]):
    crates = {}
    for path in sorted(files):
        parts = path.split("/")
        if len(parts) == 3 and parts[0] == "crates" and parts[2] == "Cargo.toml":
            try:
                crates[parts[1]] = tomllib.loads(files[path].decode("utf-8", "replace"))
            except tomllib.TOMLDecodeError:
                crates[parts[1]] = {}
    names = {(m.get("package") or {}).get("name", d): d for d, m in crates.items()}
    deps = {}
    for d, manifest in crates.items():
        entry = {"internal": {"normal": [], "dev": [], "build": []}, "external": {"normal": [], "dev": [], "build": []}}
        tables = [manifest]
        for target in (manifest.get("target") or {}).values():
            tables.append(target)
        for table in tables:
            for kind, key in (("normal", "dependencies"), ("dev", "dev-dependencies"),
                              ("build", "build-dependencies")):
                for dep, spec in (table.get(key) or {}).items():
                    real = spec.get("package", dep) if isinstance(spec, dict) else dep
                    side = "internal" if real in names else "external"
                    value = names.get(real, real)
                    if value not in entry[side][kind]:
                        entry[side][kind].append(value)
        for side in entry.values():
            for kind in side:
                side[kind].sort()
        deps[d] = entry
    # layers over normal internal deps: 0 = depends on no workspace crate
    layer = {}

    def depth(c, seen=()):
        if c in layer:
            return layer[c]
        if c in seen:
            return 0
        ds = deps[c]["internal"]["normal"]
        layer[c] = 0 if not ds else 1 + max(depth(x, seen + (c,)) for x in ds)
        return layer[c]

    for c in deps:
        depth(c)
    closure = {}
    for c in deps:
        seen, todo = set(), list(deps[c]["internal"]["normal"])
        while todo:
            x = todo.pop()
            if x not in seen:
                seen.add(x)
                todo.extend(deps.get(x, {}).get("internal", {}).get("normal", []))
        closure[c] = seen
    reduced = []
    for c in sorted(deps):
        for d in deps[c]["internal"]["normal"]:
            via_other = any(d in closure[o] for o in deps[c]["internal"]["normal"] if o != d)
            if not via_other:
                reduced.append([c, d])
    return deps, layer, closure, reduced


# --------------------------------------------------------------------------------------------- the snapshot

def quantile(sorted_values, q):
    if not sorted_values:
        return 0
    k = (len(sorted_values) - 1) * q
    lo = int(k)
    hi = min(lo + 1, len(sorted_values) - 1)
    return round(sorted_values[lo] + (sorted_values[hi] - sorted_values[lo]) * (k - lo), 1)


def histogram(values):
    counts = [0] * len(LENGTH_BINS)
    for v in values:
        for i, (lo, hi) in enumerate(LENGTH_BINS):
            if v >= lo and (hi is None or v <= hi):
                counts[i] += 1
                break
    return counts


def tool_info():
    h = hashlib.sha256()
    for p in (os.path.abspath(__file__), TEMPLATE):  # transient.txt only affects the page, not snapshots
        with open(p, "rb") as fh:
            h.update(fh.read())
    return {"name": "codemap", "version": VERSION, "source_sha256": h.hexdigest()[:16]}


def rev_info(repo: str, rev: str | None) -> dict:
    target = rev or "HEAD"
    sha, date, subject = git(repo, "show", "-s", "--format=%H%x00%cI%x00%s", target).rstrip("\n").split("\0")
    info = {"commit": sha, "short": sha[:8], "date": date, "subject": subject}
    if rev is None:
        status = git(repo, "status", "--porcelain", "--untracked-files=normal").splitlines()
        changed = sorted(line[3:] for line in status if not excluded(line[3:]))
        branch = git(repo, "rev-parse", "--abbrev-ref", "HEAD").strip()
        info.update(label=f"local ({branch} {sha[:8]}, {len(changed)} uncommitted)", worktree=True,
                    changed_files=len(changed))
    else:
        # A ref keeps its name (origin/main); a bare commit is shown by its id and subject.
        name = rev if not sha.startswith(rev) else f"{sha[:8]} {subject[:60]}"
        info.update(label=name, worktree=False, changed_files=0, requested=rev)
    return info


def snapshot(repo: str, rev: str | None) -> dict:
    files = read_worktree(repo) if rev is None else read_rev(repo, rev)
    deps, layers, closure, reduced = read_manifests(files)

    file_rows = []
    rust_files = {}
    pack_dirs = frozenset(p.rsplit("/", 1)[0] for p in files if p.startswith("packs/") and p.endswith("/pack.yaml"))
    for path in sorted(files):
        raw = files[path]
        area, group, part, kind = classify(path, pack_dirs)
        binary = b"\0" in raw[:8192]
        text = "" if binary else raw.decode("utf-8", "replace")
        lines = physical_lines(text)
        if path.endswith(".rs") and not binary:
            code, comments, strings = strip_rust(text)
            index = LineIndex(text)
            c, cm, b = count_rust_lines(text, code, comments, strings, index)
            if area == "crates":
                rust_files[path] = (group, part, text, code, index)
        elif binary:
            c = cm = b = 0
        else:
            c, cm, b = count_generic(path, text)
        file_rows.append({"path": path, "area": area, "group": group, "part": part, "kind": kind,
                          "bytes": len(raw), "lines": lines, "code": c, "comment": cm, "blank": b, "fns": 0,
                          "binary": binary})

    rust = analyse_rust(rust_files, deps, closure)
    fn_per_file = Counter(f["file"] for f in rust["functions_full"])
    for row in file_rows:
        row["fns"] = fn_per_file.get(row["path"], 0)

    def add(acc, row):
        for k in ("bytes", "lines", "code", "comment", "blank"):
            acc[k] = acc.get(k, 0) + row[k]
        acc["files"] = acc.get("files", 0) + 1

    areas = {}
    for row in file_rows:
        a = areas.setdefault(row["area"], {"groups": {}, "parts": {}, "kinds": {}})
        add(a, row)
        g = a["groups"].setdefault(row["group"], {"parts": {}})
        add(g, row)
        add(g["parts"].setdefault(row["part"], {}), row)
        add(a["parts"].setdefault(row["part"], {}), row)
        add(a["kinds"].setdefault(row["kind"], {}), row)
    totals = {}
    kinds = {}
    for row in file_rows:
        add(totals, row)
        add(kinds.setdefault(row["kind"], {}), row)

    columns = ["path", "area", "group", "part", "kind", "bytes", "lines", "code", "comment", "blank", "fns"]
    rust.pop("functions_full")
    return {
        "schema": SCHEMA,
        "tool": tool_info(),
        "rev": rev_info(repo, rev),
        "totals": totals,
        "kinds": kinds,
        "areas": areas,
        "files": {"columns": columns, "rows": [[r[c] for c in columns] for r in file_rows]},
        "rust": rust,
        "deps": {"crates": deps, "layers": layers, "reduced_edges": reduced},
    }


def candidates(caller: Fn, name: str, segs: list[str], dot: bool, cands: list[Fn], imp: dict,
               crate_of_ident: dict) -> tuple[str, list[Fn]]:
    """The functions a call site may call, among the visible ones named `name`: by the receiver for a method call
    (`x.name()`), by the last path segment for a path call (`a::Type::name()`), else by scope (`name()`). Returns the
    site's kind (a `calls` statistic) and the candidates."""
    if dot:
        return "method_sites", [f for f in cands if f.has_self]
    if segs:
        return "path_sites", path_candidates(caller, segs[-1], cands, imp, crate_of_ident)
    cands = [f for f in cands if f.parent == "module" or (f.parent == "fn" and f.file == caller.file)]
    same_file = [f for f in cands if f.file == caller.file]
    if same_file:
        return "bare_sites", same_file
    src = imp.get(name, "?")
    if src is None:
        return "bare_sites", []
    if src != "?":
        return "bare_sites", [f for f in cands if f.crate == src]
    return "bare_sites", [f for f in cands if f.crate == caller.crate] or cands


def path_candidates(caller: Fn, q: str, cands: list[Fn], imp: dict, crate_of_ident: dict) -> list[Fn]:
    """The candidates of a path call whose last segment before the name is `q`: `Self`, a type, or a module."""
    if q == "Self":
        own = caller.impl_type
        return [f for f in cands if own and (f.impl_type == own or f.trait == own)]
    if q[0].isupper():
        typed = [f for f in cands if f.impl_type == q or f.trait == q]
        src = imp.get(q)
        if src and len(typed) > 1:
            typed = [f for f in typed if f.crate == src] or typed
        return typed
    if q in ("crate", "self", "super"):
        return [f for f in cands if f.crate == caller.crate and f.parent == "module"]
    if q in crate_of_ident:
        return [f for f in cands if f.crate == crate_of_ident[q] and f.parent == "module"]
    src = imp.get(q, "?")
    if src is None:
        return []  # a module of an external crate (std, serde, ...)
    cands = [f for f in cands if f.parent == "module" and q in f.module]
    return [f for f in cands if f.crate == src] or cands if src != "?" else cands


def value_references(file_codes: dict, rust_files: dict, attr_words: set) -> tuple[Counter, dict]:
    """Identifiers used other than as a call or a definition (a function passed as a value, imported, ...), and the
    crates mentioning each identifier."""
    value_refs = Counter()
    crates_mentioning = defaultdict(set)
    for path, code in file_codes.items():
        crate = rust_files[path][0]
        for m in WORD.finditer(code):
            w = m.group()
            crates_mentioning[w].add(crate)
            e = SPACES.match(code, m.end()).end()
            nxt = code[e:e + 1]
            if nxt in ("(", "!") or code[max(0, m.start() - 3):m.start()].rstrip().endswith("fn"):
                continue
            value_refs[w] += 1
    for w in attr_words:
        value_refs[w] += 1
    return value_refs, crates_mentioning


def analyse_rust(rust_files, deps, closure):
    all_fns: list[Fn] = []
    per_crate = defaultdict(lambda: Counter())
    allows = defaultdict(Counter)
    imports = {}  # file -> {name: root crate dir or None for external, "" for own crate}
    crate_of_ident = {c.replace("-", "_"): c for c in deps}
    file_codes = {}
    attr_string_words = set()
    for path, (crate, part, text, code, index) in sorted(rust_files.items()):
        file_codes[path] = code
        line_kinds = []
        lines_code = split_lines(code)
        # cheap per-line kind for code-line counts inside functions ("c" = has code)
        for line in lines_code:
            line_kinds.append("c" if line.strip() else "-")
        fns, impls, trait_impls = parse_rust_file(crate, path, part, code, index, line_kinds)
        all_fns.extend(fns)
        pc = per_crate[crate]
        pc["impls"] += impls
        pc["trait_impls"] += trait_impls
        for key, rx in ITEM_COUNTS.items():
            pc[key] += len(rx.findall(code))
        for am in ATTRIBUTE.finditer(code):
            attr = code[am.start():balanced(code, am.end() - 1, "[", "]")]
            for al in ALLOW.finditer(attr):
                for lint in al.group(2).split(","):
                    lint = lint.strip()
                    if lint:
                        allows[crate][f"{al.group(1)}({lint})"] += 1
            raw_attr = text[am.start():am.start() + len(attr)]
            attr_string_words.update(re.findall(r'"([A-Za-z_][\w:]*)"', raw_attr))
        imp = {}
        for um in USE_DECL.finditer(code):
            for local, full in expand_use(um.group(1)):
                root = full.lstrip(":").split("::")[0]
                if root in ("crate", "self", "super"):
                    imp[local] = crate
                elif root in crate_of_ident:
                    imp[local] = crate_of_ident[root]
                else:
                    imp[local] = None
        imports[path] = imp

    # stable ids
    all_fns.sort(key=lambda f: (f.file, f.line, f.name))
    for i, f in enumerate(all_fns):
        f.id = i
        test_crate = f.crate.endswith("-tests")
        if f.is_test:
            f.role = "test"
        elif f.part == "tests" or f.in_cfg_test or test_crate:
            f.role = "test-support"
        else:
            f.role = "product"

    by_name = defaultdict(list)
    for f in all_fns:
        by_name[f.name].append(f)
    attr_words = set()
    for w in attr_string_words:
        attr_words.update(w.split("::"))

    def visible(caller: Fn, callee: Fn) -> bool:
        if callee.in_cfg_test and callee.file != caller.file:
            return False
        if callee.part == "tests":
            return caller.crate == callee.crate and caller.part == "tests"
        if caller.crate == callee.crate:
            return callee.part != "tests" or caller.part == "tests"
        if callee.crate.endswith("-tests"):
            return caller.part == "tests"
        allowed = closure.get(caller.crate, set())
        if caller.part in ("tests", "examples", "benches"):
            dev = set(deps.get(caller.crate, {}).get("internal", {}).get("dev", []))
            for d in list(dev):
                dev |= closure.get(d, set())
            allowed = allowed | dev
        return callee.crate in allowed

    stats = Counter()
    edges = Counter()
    amb_edges = Counter()
    fan_out_sites = Counter()
    fan_out_resolved = Counter()
    fan_out_amb = Counter()
    fan_out_ext = Counter()
    callees_of = defaultdict(set)
    fan_in_sites = Counter()
    fan_in_amb = Counter()
    callers_of = defaultdict(set)
    matrix = {"product": Counter(), "tests": Counter()}
    matrix_amb = {"product": Counter(), "tests": Counter()}
    call_names = Counter()

    for caller in all_fns:
        code = file_codes[caller.file]
        start, end = caller.body
        segments = []
        cursor = start
        for child in sorted(caller.children, key=lambda c: c.body[0]):
            segments.append((cursor, child.body[0]))
            cursor = child.body[1] + 1
        segments.append((cursor, end))
        imp = imports.get(caller.file, {})
        arms = 0
        for s0, s1 in segments:
            body = code[s0:s1]
            arms += body.count("=>")
            for m in CALL.finditer(body):
                name = m.group("name")
                path = re.sub(r"\s+", "", m.group("path"))
                path = re.sub(r"::<.*?>", "", path)
                segs = [p for p in path.split("::") if p]
                dot = m.group("dot") is not None
                if name in KEYWORDS:
                    continue
                if not dot and not segs and FN_BEFORE.search(body, max(0, m.start() - 8), m.start()):
                    continue
                if name[0].isupper():
                    stats["constructor_sites"] += 1
                    continue
                stats["sites"] += 1
                call_names[name] += 1
                fan_out_sites[caller.id] += 1
                kind, cands = candidates(caller, name, segs, dot, [f for f in by_name.get(name, ()) if
                                                                     visible(caller, f)], imp, crate_of_ident)
                stats[kind] += 1
                side = "product" if caller.role == "product" else "tests"
                if dot and cands and name in STD_METHODS:
                    stats["ambiguous_sites"] += 1
                    stats["ambiguous_std_name_sites"] += 1
                    fan_out_amb[caller.id] += 1
                    for f in cands:
                        fan_in_amb[f.id] += 1
                        amb_edges[(caller.id, f.id)] += 1
                    continue
                if not cands:
                    stats["unresolved_sites"] += 1
                    fan_out_ext[caller.id] += 1
                elif len(cands) == 1:
                    callee = cands[0]
                    stats["resolved_sites"] += 1
                    fan_out_resolved[caller.id] += 1
                    callees_of[caller.id].add(callee.id)
                    fan_in_sites[callee.id] += 1
                    callers_of[callee.id].add(caller.id)
                    edges[(caller.id, callee.id)] += 1
                    matrix[side][(caller.crate, callee.crate)] += 1
                else:
                    stats["ambiguous_sites"] += 1
                    fan_out_amb[caller.id] += 1
                    for f in cands:
                        fan_in_amb[f.id] += 1
                        amb_edges[(caller.id, f.id)] += 1
                    crates = {f.crate for f in cands}
                    if len(crates) == 1:
                        matrix_amb[side][(caller.crate, crates.pop())] += 1
                    else:
                        stats["ambiguous_cross_crate_sites"] += 1
        caller.match_arms = arms

    value_refs, crates_mentioning = value_references(file_codes, rust_files, attr_words)

    def label(f: Fn) -> str:
        return f"{f.impl_type}::{f.name}" if f.impl_type else f.name

    def uncalled_reason(f: Fn):
        if f.role != "product" or f.name == "main" or f.parent == "trait" or f.trait:
            return None
        if fan_in_sites[f.id] or fan_in_amb[f.id]:
            return None
        if value_refs[f.name]:
            return None
        if f.vis.startswith("pub") and len(crates_mentioning[f.name] - {f.crate}) > 0:
            return None
        if any(re.search(r"no_mangle|export_name|proc_macro|ctor|main\b", a) for a in f.attrs):
            return None
        return "no call site or reference by name"

    functions = []
    for f in all_fns:
        functions.append({
            "id": f.id, "crate": f.crate, "file": f.file, "line": f.line, "end": f.end, "name": f.name,
            "label": label(f), "type": f.impl_type, "trait": f.trait, "parent": f.parent, "vis": f.vis,
            "role": f.role, "self": f.has_self, "span": f.end - f.line + 1, "code_lines": f.code_lines,
            "match_arms": f.match_arms,
            "out_sites": fan_out_sites[f.id], "out_resolved": fan_out_resolved[f.id],
            "out_ambiguous": fan_out_amb[f.id], "out_unresolved": fan_out_ext[f.id],
            "out_distinct": len(callees_of[f.id]),
            "in_sites": fan_in_sites[f.id], "in_callers": len(callers_of[f.id]), "in_ambiguous": fan_in_amb[f.id],
            "uncalled": uncalled_reason(f) is not None,
        })

    def brief(fn, *keys):
        d = {k: fn[k] for k in ("id", "crate", "file", "line", "label", "role", "span")}
        for k in keys:
            d[k] = fn[k]
        return d

    crates_sorted = sorted(deps)
    per_crate_out = {}
    for crate in sorted(set(crates_sorted) | set(per_crate)):
        fs = [f for f in functions if f["crate"] == crate]
        roles = Counter(f["role"] for f in fs)
        product = [f for f in fs if f["role"] == "product"]
        spans = sorted(f["span"] for f in product)
        pc = per_crate.get(crate, Counter())
        per_crate_out[crate] = {
            "fns": len(fs), "product_fns": roles["product"], "test_fns": roles["test"],
            "test_support_fns": roles["test-support"],
            "pub_fns": sum(1 for f in product if f["vis"].startswith("pub")),
            "private_fns": sum(1 for f in product if not f["vis"].startswith("pub")),
            "methods": sum(1 for f in product if f["parent"] in ("impl", "trait")),
            "free_fns": sum(1 for f in product if f["parent"] == "module"),
            "nested_fns": sum(1 for f in product if f["parent"] == "fn"),
            "structs": pc["structs"], "enums": pc["enums"], "traits": pc["traits"], "impls": pc["impls"],
            "trait_impls": pc["trait_impls"], "match_exprs": pc["match_exprs"], "match_arms": pc["match_arms"],
            "unsafe": pc["unsafe"], "allow": dict(sorted(allows[crate].items())),
            "allow_total": sum(allows[crate].values()),
            "uncalled": sum(1 for f in product if f["uncalled"]),
            "median_span": quantile(spans, 0.5), "p95_span": quantile(spans, 0.95),
            "hist": {r: histogram([f["span"] for f in fs if f["role"] == r])
                     for r in ("product", "test", "test-support")},
        }

    def summary(role_filter):
        spans = sorted(f["span"] for f in functions if role_filter(f["role"]))
        return {"count": len(spans), "median": quantile(spans, 0.5), "p90": quantile(spans, 0.9),
                "p95": quantile(spans, 0.95), "max": spans[-1] if spans else 0, "mean": round(sum(spans) /
                                                                                              len(spans), 1)
                if spans else 0, "hist": histogram(spans)}

    lengths = {"product": summary(lambda r: r == "product"), "test": summary(lambda r: r == "test"),
               "test-support": summary(lambda r: r == "test-support"), "all": summary(lambda r: True)}
    product_fns = [f for f in functions if f["role"] == "product"]
    longest = {
        "product": [brief(f, "end", "code_lines") for f in sorted(product_fns, key=lambda f: (-f["span"], f["id"]))
                    [:TOP_N]],
        "all": [brief(f, "end", "code_lines") for f in sorted(functions, key=lambda f: (-f["span"], f["id"]))
                [:TOP_N]],
    }
    fan_in_top = [brief(f, "in_sites", "in_callers", "in_ambiguous")
                  for f in sorted(functions, key=lambda f: (-f["in_sites"], -f["in_callers"], f["id"]))[:TOP_N]]
    fan_in_callers_top = [brief(f, "in_sites", "in_callers", "in_ambiguous")
                          for f in sorted(functions, key=lambda f: (-f["in_callers"], -f["in_sites"], f["id"]))
                          [:TOP_N]]
    fan_out_top = [brief(f, "out_sites", "out_resolved", "out_ambiguous", "out_unresolved", "out_distinct")
                   for f in sorted(functions, key=lambda f: (-f["out_sites"], f["id"]))[:TOP_N]]
    fan_out_product_top = [brief(f, "out_sites", "out_resolved", "out_ambiguous", "out_unresolved", "out_distinct")
                           for f in sorted(product_fns, key=lambda f: (-f["out_sites"], f["id"]))[:TOP_N]]
    arms_top = [brief(f, "match_arms") for f in sorted(functions, key=lambda f: (-f["match_arms"], f["id"]))[:15]]
    uncalled = [brief(f, "vis") for f in product_fns if f["uncalled"]]

    def mat(counter):
        return [[counter.get((a, b), 0) for b in crates_sorted] for a in crates_sorted]

    fn_cols = ["id", "crate", "file", "line", "end", "name", "label", "type", "trait", "parent", "vis", "role",
               "self", "span", "code_lines", "match_arms", "out_sites", "out_resolved", "out_ambiguous",
               "out_unresolved", "out_distinct", "in_sites", "in_callers", "in_ambiguous", "uncalled"]
    totals = Counter()
    for c in per_crate_out.values():
        for k, v in c.items():
            if isinstance(v, int) and not isinstance(v, bool) and not k.endswith("_span"):
                totals[k] += v
    return {
        "functions_full": functions,
        "functions": {"columns": fn_cols, "rows": [[f[c] for c in fn_cols] for f in functions]},
        "edges": {"columns": ["caller", "callee", "sites"],
                  "resolved": [[a, b, n] for (a, b), n in sorted(edges.items())],
                  "ambiguous": [[a, b, n] for (a, b), n in sorted(amb_edges.items())]},
        "per_crate": per_crate_out,
        "totals": dict(sorted(totals.items())),
        "lengths": lengths,
        "length_bins": [f"{lo}-{hi}" if hi else f"{lo}+" for lo, hi in LENGTH_BINS],
        "longest": longest,
        "fan_in_top": fan_in_top,
        "fan_in_callers_top": fan_in_callers_top,
        "fan_out_top": fan_out_top,
        "fan_out_product_top": fan_out_product_top,
        "match_arms_top": arms_top,
        "uncalled": uncalled,
        "calls": dict(sorted(stats.items())),
        "matrix": {"crates": crates_sorted, "product": mat(matrix["product"]), "tests": mat(matrix["tests"]),
                   "product_ambiguous_one_crate": mat(matrix_amb["product"]),
                   "tests_ambiguous_one_crate": mat(matrix_amb["tests"])},
    }


# --------------------------------------------------------------------------------------------------- the page

PAGE_DROP = (("rust", "functions"), ("rust", "edges"))


def dumps(obj, indent: int = 0) -> str:
    """Deterministic JSON: sorted keys, one line per row of a table, so two snapshots diff line by line."""
    def flat(v):
        return not isinstance(v, (dict, list)) or (isinstance(v, list) and all(
            not isinstance(x, (dict, list)) for x in v))

    pad = " " * (indent + 1)
    if isinstance(obj, dict):
        if not obj:
            return "{}"
        items = [f"{pad}{json.dumps(k, ensure_ascii=False)}: {dumps(obj[k], indent + 1)}" for k in sorted(obj)]
        return "{\n" + ",\n".join(items) + "\n" + " " * indent + "}"
    if isinstance(obj, list) and not flat(obj):
        if all(flat(x) for x in obj):
            rows = [pad + json.dumps(x, ensure_ascii=False, sort_keys=True, separators=(",", ":")) for x in obj]
        else:
            rows = [pad + dumps(x, indent + 1) for x in obj]
        return "[\n" + ",\n".join(rows) + "\n" + " " * indent + "]"
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def page_view(snap: dict) -> dict:
    view = json.loads(json.dumps(snap))
    for a, b in PAGE_DROP:
        view.get(a, {}).pop(b, None)
    return view


def read_transient(path: str) -> list[str]:
    """Path prefixes of files that will not be in the repository once the rework is over (one per line, `#` comments)."""
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as fh:
        return [line.split("#", 1)[0].strip() for line in fh if line.split("#", 1)[0].strip()]


def build_page(paths: list[str], out: str, transient: str = TRANSIENT):
    snaps = []
    for p in paths:
        with open(p, encoding="utf-8") as fh:
            s = json.load(fh)
        if s.get("schema") != SCHEMA:
            print(f"warning: {p} has schema {s.get('schema')}, this tool writes {SCHEMA}", file=sys.stderr)
        snaps.append(page_view(s))
    with open(TEMPLATE, encoding="utf-8") as fh:
        template = fh.read()
    data = json.dumps(snaps, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    data = data.replace("</", "<\\/").replace("<!--", "<\\u0021--")
    prefixes = json.dumps(read_transient(transient)).replace("</", "<\\/")
    html = (template.replace("/*__SNAPSHOTS__*/[]", data).replace("/*__TRANSIENT__*/[]", prefixes)
            .replace("__TOOL__", f"codemap {VERSION}"))
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    with open(out, "w", encoding="utf-8") as fh:
        fh.write(html)
    return len(html.encode("utf-8"))


# ----------------------------------------------------------------------------------------------------- main

def repo_root(start: str) -> str:
    return subprocess.run(["git", "-C", start, "rev-parse", "--show-toplevel"], capture_output=True, check=True,
                          text=True).stdout.strip()


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", default=None, help="repository root (default: the repository holding this script)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    sp = sub.add_parser("snapshot", help="measure a revision or the working tree")
    sp.add_argument("--rev", default=None, help="a git revision (default: the working tree)")
    sp.add_argument("--out", default=None, help="output JSON (default: stdout)")
    rp = sub.add_parser("refresh", help="fetch origin/main, measure it and the local working tree, write the page")
    rp.add_argument("--base", default="origin/main", help="the revision to compare the local state with")
    rp.add_argument("--out", default=os.path.join(HERE, "out", "codemap.html"))
    pp = sub.add_parser("page", help="write one self-contained HTML page from snapshots")
    pp.add_argument("snapshots", nargs="+")
    pp.add_argument("--out", required=True)
    pp.add_argument("--transient", default=TRANSIENT,
                    help="path prefixes the 'what stays' view hides (default: transient.txt beside this script)")
    args = ap.parse_args(argv)
    repo = args.repo or repo_root(HERE)

    if args.cmd == "refresh":
        remote, _, branch = args.base.partition("/")
        if branch:
            git(repo, "fetch", "--quiet", remote, branch)
        outdir = os.path.dirname(os.path.abspath(args.out))
        os.makedirs(outdir, exist_ok=True)
        paths = []
        for rev, name in ((args.base, "base.json"), (None, "local.json")):
            path = os.path.join(outdir, name)
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(dumps(snapshot(repo, rev)) + "\n")
            paths.append(path)
        size = build_page(paths, args.out, TRANSIENT)
        print(f"{args.out}: {size / 1e6:.2f} MB, {args.base} and the local working tree", file=sys.stderr)
        return
    if args.cmd == "snapshot":
        t0 = time.monotonic()
        snap = snapshot(repo, args.rev)
        text = dumps(snap) + "\n"
        if args.out:
            os.makedirs(os.path.dirname(os.path.abspath(args.out)) or ".", exist_ok=True)
            with open(args.out, "w", encoding="utf-8") as fh:
                fh.write(text)
        else:
            sys.stdout.write(text)
        r = snap["rust"]
        print(f"{snap['rev']['label']}: {snap['totals']['files']} files, {snap['totals']['lines']} lines, "
              f"{r['lengths']['all']['count']} functions, {r['calls'].get('sites', 0)} call sites "
              f"in {time.monotonic() - t0:.1f}s", file=sys.stderr)
    else:
        size = build_page(args.snapshots, args.out, args.transient)
        print(f"{args.out}: {size / 1e6:.2f} MB, {len(args.snapshots)} snapshots", file=sys.stderr)


if __name__ == "__main__":
    main()
