"""The Rust lexer: a file's text with comments blanked and string and char literal contents replaced by spaces, so
items and calls can be read with regexes; and its code, comment and blank lines."""

import bisect
import re

from lines import split_lines

RUST_TOKEN = re.compile(r'//|/\*|(?<![\w])(?:b|c)?r#*"|(?<![\w])[bc]?"|\'')
RUST_STR_BODY = re.compile(r'(?:[^"\\]|\\.)*"', re.S)
RUST_CHAR = re.compile(r"'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,8}\}|.))'")


def blank_out(s: str) -> str:
    return "\n".join(" " * len(p) for p in s.split("\n"))


def line_end(text: str, start: int) -> int:
    """Index of the newline ending the line `start` is on (a `//` comment's end)."""
    end = text.find("\n", start)
    return len(text) if end < 0 else end


def block_comment_end(text: str, start: int) -> int:
    """Index past the `*/` closing the `/*` at `start`; block comments nest."""
    depth, j, n = 1, start + 2, len(text)
    while depth and j < n:
        opening, closing = text.find("/*", j), text.find("*/", j)
        if closing < 0:
            return n
        if 0 <= opening < closing:
            depth, j = depth + 1, opening + 2
        else:
            depth, j = depth - 1, closing + 2
    return j


def string_literal(text: str, m: re.Match) -> tuple[int, str]:
    """(end, replacement) of the string literal `m` opens: its prefix and quotes stay, its body is blanked."""
    tok, n = m.group(), len(text)
    if "r" in tok:
        closing = '"' + "#" * tok.count("#")
        e = text.find(closing, m.end())
        body_end, end = (n, n) if e < 0 else (e, e + len(closing))
    else:
        bm = RUST_STR_BODY.match(text, m.end())
        end = bm.end() if bm else n
        body_end = end - 1
    return end, tok + blank_out(text[m.end():body_end]) + text[body_end:end]


def lex_token(text: str, m: re.Match) -> tuple[int, str, str | None]:
    """(end, replacement, "comment" / "string" / None) of the token `m` starts."""
    tok, start = m.group(), m.start()
    if tok in ("//", "/*"):
        end = (block_comment_end if tok == "/*" else line_end)(text, start)
        return end, blank_out(text[start:end]), "comment"
    if tok.endswith('"'):
        return *string_literal(text, m), "string"
    cm = RUST_CHAR.match(text, start)
    if not cm:
        return start + 1, "'", None  # a lifetime
    return cm.end(), "'" + " " * (cm.end() - start - 2) + "'", "string"


def strip_rust(text: str):
    """Returns (code, comment_spans, string_spans): `code` has the same length and newlines as `text`, with
    comments blanked and string/char literal contents replaced by spaces (the quotes stay)."""
    out = []
    spans = {"comment": [], "string": []}
    i = 0
    while m := RUST_TOKEN.search(text, i):
        end, replacement, kind = lex_token(text, m)
        out += [text[i:m.start()], replacement]
        if kind:
            spans[kind].append((m.start(), end))
        i = end
    out.append(text[i:])
    code = "".join(out)
    assert len(code) == len(text)
    return code, spans["comment"], spans["string"]


class LineIndex:
    def __init__(self, text: str):
        self.nl = [m.start() for m in re.finditer("\n", text)]

    def line(self, pos: int) -> int:
        """1-based line of a character offset."""
        return bisect.bisect_left(self.nl, pos) + 1


class RustSource:
    """A Rust file, lexed. `crate` and `part` are its group and part (areas.py)."""

    def __init__(self, path: str, crate: str, part: str, text: str):
        self.path, self.crate, self.part, self.text = path, crate, part, text
        self.code, self.comments, self.strings = strip_rust(text)
        self.index = LineIndex(text)

    def lines_of(self, spans) -> set[int]:
        return {no for s, e in spans for no in range(self.index.line(s), self.index.line(max(s, e - 1)) + 1)}

    def line_counts(self) -> tuple[int, int, int]:
        """(code, comment, blank): a line inside a string is code, a doc comment is a comment."""
        comment_lines, string_lines = self.lines_of(self.comments), self.lines_of(self.strings)
        c = cm = b = 0
        for no, line in enumerate(split_lines(self.code), 1):
            if line.strip() or no in string_lines:
                c += 1
            elif no in comment_lines:
                cm += 1
            else:
                b += 1
        return c, cm, b
