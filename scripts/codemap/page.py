"""Snapshot JSON written to diff line by line, and the self-contained HTML page of several snapshots."""

import json
import os
import sys

from snapshot import SCHEMA, TEMPLATE, VERSION

PAGE_DROP = (("rust", "functions"), ("rust", "edges"))  # only in the JSON


def flat(v) -> bool:
    """A scalar, or a list of scalars: written on one line."""
    if isinstance(v, list):
        return all(not isinstance(x, (dict, list)) for x in v)
    return not isinstance(v, dict)


def dumps(obj, indent: int = 0) -> str:
    """Deterministic JSON: sorted keys, one line per row of a table, so two snapshots diff line by line."""
    pad = " " * (indent + 1)
    if isinstance(obj, dict) and obj:
        items = [f"{pad}{json.dumps(k, ensure_ascii=False)}: {dumps(obj[k], indent + 1)}" for k in sorted(obj)]
        return "{\n" + ",\n".join(items) + "\n" + " " * indent + "}"
    if isinstance(obj, list) and not flat(obj):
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


def read_snapshot(path: str) -> dict:
    with open(path, encoding="utf-8") as fh:
        snap = json.load(fh)
    if snap.get("schema") != SCHEMA:
        print(f"warning: {path} has schema {snap.get('schema')}, this tool writes {SCHEMA}", file=sys.stderr)
    return snap


def build_page(paths: list[str], out: str, transient: str) -> int:
    with open(TEMPLATE, encoding="utf-8") as fh:
        template = fh.read()
    snaps = [page_view(read_snapshot(p)) for p in paths]
    data = json.dumps(snaps, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    data = data.replace("</", "<\\/").replace("<!--", "<\\u0021--")
    prefixes = json.dumps(read_transient(transient)).replace("</", "<\\/")
    html = (template.replace("/*__SNAPSHOTS__*/[]", data).replace("/*__TRANSIENT__*/[]", prefixes)
            .replace("__TOOL__", f"codemap {VERSION}"))
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    with open(out, "w", encoding="utf-8") as fh:
        fh.write(html)
    return len(html.encode("utf-8"))
