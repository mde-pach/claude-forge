"""Line counts of files other than Rust: lines, and code, comment and blank lines by the file's comment syntax."""

import os

HASH_COMMENT_EXT = {".yaml", ".yml", ".toml", ".py", ".sh", ".bash", ".cfg", ".ini", ".gitignore", ".dockerignore",
                    ".env", ".example"}
C_COMMENT_EXT = {".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".css", ".scss", ".jsonc", ".java", ".kt", ".go",
                 ".c", ".h", ".cpp", ".swift", ".dart", ".cs", ".php", ".scala"}
MARKUP_EXT = {".html", ".astro", ".svg", ".xml", ".vue", ".svelte"}
# (extensions, line comment mark, block comment opener, block comment closer)
COMMENT_SYNTAX = (
    (HASH_COMMENT_EXT, "#", None, None),
    (C_COMMENT_EXT, "//", "/*", "*/"),
    (MARKUP_EXT, None, "<!--", "-->"),
)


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


def comment_syntax(path: str) -> tuple[str | None, str | None, str | None]:
    """(line comment mark, block opener, block closer) of a file, from its extension; a dotfile's name is its
    extension, and Dockerfiles and Makefiles read as shell."""
    name = os.path.basename(path)
    ext = os.path.splitext(name)[1].lower() or ("." + name.lstrip(".").lower() if name.startswith(".") else "")
    if name == "Makefile" or name.startswith("Dockerfile"):
        ext = ".sh"
    return next(((mark, opener, closer) for exts, mark, opener, closer in COMMENT_SYNTAX if ext in exts),
                (None, None, None))


def count_generic(path: str, text: str) -> tuple[int, int, int]:
    """(code, comment, blank) for non-Rust files. Prose files count every non-blank line as content (code)."""
    mark, opener, closer = comment_syntax(path)
    code = comment = blank = 0
    in_block = False
    for line in split_lines(text):
        s = line.strip()
        if in_block:
            comment += 1
            in_block = closer not in s
        elif not s:
            blank += 1
        elif mark and s.startswith(mark):
            comment += 1
        elif opener and s.startswith(opener):
            comment += 1
            in_block = closer not in s[len(opener):]
        else:
            code += 1
    return code, comment, blank
