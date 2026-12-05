#!/usr/bin/env python3
"""Sanity checks of the migrated packs/ (not the loader: spec shapes the migration relies on).
Run: python3 -I design/rework/migration/check.py"""
import re
import sys
from pathlib import Path

from ruamel.yaml import YAML

NEW = Path(__file__).resolve().parents[3] / "packs"
y = YAML(typ="safe")
problems = []


def bad(p, what):
    problems.append(f"{p.relative_to(NEW)}: {what}")


docs = {}
for p in sorted(NEW.rglob("*")):
    if p.is_dir():
        if p.name in ("adapters", "builtins", "offers", "init", "languages"):
            bad(p, "v1 directory")
        continue
    if p.name in ("import-names.yaml", "models.tsv", "test-blocks.yaml") and p.parent.name != "data":
        bad(p, "v1 file")
    if p.suffix == ".yaml":
        try:
            docs[p] = y.load(p.read_text())
        except Exception as e:  # noqa: BLE001
            bad(p, f"YAML: {e}")
        if not re.match(r"^[a-z][a-z0-9-]*$", p.stem):
            bad(p, "stem")
packs = {str(p.parent.relative_to(NEW)) for p in docs if p.name == "pack.yaml"}
tools, codes, rules = {}, {}, set()
for p, d in docs.items():
    rel = p.relative_to(NEW)
    if p.parent.name == "tools":
        tools[p.stem] = d
    if p.name == "pack.yaml":
        codes[str(rel.parent)] = {(c["kind"], c["name"]) for c in d.get("code") or []}
    if p.parent.name == "rules":
        rules.add(f"{rel.parent.parent}/{p.stem}")


def owner(p):
    q = p.parent
    while not (q / "pack.yaml").exists():
        q = q.parent
    return str(q.relative_to(NEW))


def walk(x, f):
    f(x)
    if isinstance(x, dict):
        for v in x.values():
            walk(v, f)
    elif isinstance(x, list):
        for v in x:
            walk(v, f)


V1_KEYS = {"id", "detect", "context", "examples", "extensions", "offer_code", "target", "stage", "changed_run",
           "history", "after_edit", "advise", "findings", "ranges", "runner", "forge_config"}
for p, d in docs.items():
    if not isinstance(d, dict) or p.parent.name in ("data",) or p.suffix != ".yaml" or "setups" in p.parts and p.name != "setup.yaml":
        continue
    if p.parent.name == "commands":
        continue
    top = set(d)
    for k in top & V1_KEYS:
        bad(p, f"v1 key {k}")
    pid = owner(p)
    chain = [pid] + [pid.rsplit("/", i)[0] for i in range(1, pid.count("/") + 1)]

    def act(x):
        if not isinstance(x, dict):
            return
        if "tool" in x and "op" in x and isinstance(x.get("op"), str):
            t = tools.get(x["tool"])
            if t is None:
                bad(p, f"unknown tool {x['tool']}")
            elif x["op"] not in (t.get("operations") or {}):
                bad(p, f"unknown op {x['tool']}/{x['op']}")
        if "extension" in x and isinstance(x["extension"], str):
            if not any(("check", x["extension"]) in codes.get(c, set()) for c in chain) and p.parent.name == "rules":
                bad(p, f"extension {x['extension']} not bound in {chain}")
        if "shell" in x and isinstance(x["shell"], str):
            for t, o in re.findall(r"\{op:([a-z0-9-]+)/([a-z0-9-]+)\}", x["shell"]):
                if t not in tools or o not in (tools[t].get("operations") or {}):
                    bad(p, f"unknown {{op:{t}/{o}}}")
        if "rules" in x and isinstance(x["rules"], list) and p.name == "setup.yaml":
            for r in x["rules"]:
                if r not in rules:
                    bad(p, f"unknown rule {r}")
        if "packs" in x and isinstance(x["packs"], list):
            for q in x["packs"]:
                if q not in packs:
                    bad(p, f"unknown pack {q}")
    walk(d, act)
    if p.parent.name == "rules":
        sc = d.get("scope") or {}
        if sc.get("language") == "any":
            bad(p, "language any")
        for e in d.get("enforce") or []:
            r = e.get("run") if isinstance(e, dict) else None
            if r and isinstance(r.get("files"), dict) and "tool" in r["files"]:
                t = tools.get(r["files"]["tool"], {})
                if (t.get("operations") or {}).get(r["files"]["op"], {}).get("files") != "many":
                    bad(p, f"files action op {r['files']['tool']}/{r['files']['op']} takes no files")
print("\n".join(problems) or "ok")
print(f"{len(docs)} yaml files, {len(packs)} packs, {len(rules)} rules, {len(tools)} tools", file=sys.stderr)
