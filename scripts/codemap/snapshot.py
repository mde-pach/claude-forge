"""A snapshot: every file's row and the sums per area, group, part and kind, the Rust measures and the dependencies."""

import glob
import hashlib
import os
from collections import Counter

from areas import classify
from cargo import read_manifests
from lines import count_generic, physical_lines
from rust import analyse_rust
from rust_lexer import RustSource
from sources import read_files, rev_info

SCHEMA = 2  # 2: a pack file's group is its innermost (sub-)pack
VERSION = "1.0.0"
HERE = os.path.dirname(os.path.abspath(__file__))
TEMPLATE = os.path.join(HERE, "page_template.html")
SUMMED = ("bytes", "lines", "code", "comment", "blank")
FILE_COLUMNS = ["path", "area", "group", "part", "kind", "bytes", "lines", "code", "comment", "blank", "fns"]


def tool_info():
    h = hashlib.sha256()
    for p in [*sorted(glob.glob(os.path.join(HERE, "*.py"))), TEMPLATE]:  # transient.txt only affects the page
        with open(p, "rb") as fh:
            h.update(fh.read())
    return {"name": "codemap", "version": VERSION, "source_sha256": h.hexdigest()[:16]}


def file_row(path: str, raw: bytes, pack_dirs: frozenset[str]) -> tuple[dict, RustSource | None]:
    """A file's row, and its lexed source when it is a crate's Rust file. Binary files (a NUL byte in the first
    8 KiB) count bytes only."""
    area, group, part, kind = classify(path, pack_dirs)
    binary = b"\0" in raw[:8192]
    text = "" if binary else raw.decode("utf-8", "replace")
    src = RustSource(path, group, part, text) if path.endswith(".rs") and not binary else None
    if binary:
        counts = (0, 0, 0)
    elif src:
        counts = src.line_counts()
    else:
        counts = count_generic(path, text)
    row = {"path": path, "area": area, "group": group, "part": part, "kind": kind, "bytes": len(raw),
           "lines": physical_lines(text), "code": counts[0], "comment": counts[1], "blank": counts[2]}
    return row, src if area == "crates" else None


def add(acc: dict, row: dict) -> None:
    for k in SUMMED:
        acc[k] = acc.get(k, 0) + row[k]
    acc["files"] = acc.get("files", 0) + 1


def sums(rows: list[dict]) -> tuple[dict, dict, dict]:
    """(totals, per kind, per area with its groups (and their parts), parts and kinds)."""
    totals, kinds, areas = {}, {}, {}
    for row in rows:
        a = areas.setdefault(row["area"], {"groups": {}, "parts": {}, "kinds": {}})
        g = a["groups"].setdefault(row["group"], {"parts": {}})
        for acc in (totals, kinds.setdefault(row["kind"], {}), a, g, g["parts"].setdefault(row["part"], {}),
                    a["parts"].setdefault(row["part"], {}), a["kinds"].setdefault(row["kind"], {})):
            add(acc, row)
    return totals, kinds, areas


def snapshot(repo: str, rev: str | None) -> dict:
    files = read_files(repo, rev)
    deps, layers, closure, reduced = read_manifests(files)
    pack_dirs = frozenset(p.rsplit("/", 1)[0] for p in files if p.startswith("packs/") and p.endswith("/pack.yaml"))
    rows, rust_files = [], {}
    for path in sorted(files):
        row, src = file_row(path, files[path], pack_dirs)
        rows.append(row)
        if src:
            rust_files[path] = src
    rust, functions = analyse_rust(rust_files, deps, closure)
    fns_per_file = Counter(f["file"] for f in functions)
    for row in rows:
        row["fns"] = fns_per_file.get(row["path"], 0)
    totals, kinds, areas = sums(rows)
    return {
        "schema": SCHEMA,
        "tool": tool_info(),
        "rev": rev_info(repo, rev),
        "totals": totals,
        "kinds": kinds,
        "areas": areas,
        "files": {"columns": FILE_COLUMNS, "rows": [[r[c] for c in FILE_COLUMNS] for r in rows]},
        "rust": rust,
        "deps": {"crates": deps, "layers": layers, "reduced_edges": reduced},
    }
