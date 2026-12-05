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
                decl = (t.get("operations") or {}).get(r["files"]["op"], {})
                if decl.get("selects_files"):
                    if r.get("files_via") != "tool":
                        bad(p, f"files action op {r['files']['tool']}/{r['files']['op']} selects its files: needs files_via: tool")
                elif decl.get("files") != "many":
                    bad(p, f"files action op {r['files']['tool']}/{r['files']['op']} takes no files")
            if r and r.get("files_via") is not None:
                fv = r["files_via"]
                if not (fv == "tool" or (isinstance(fv, dict) and set(fv) == {"data"})):
                    bad(p, f"files_via {fv!r}: {{data: <key>}} or tool (04.129)")
            tl = e.get("tool") if isinstance(e, dict) else None
            if isinstance(tl, dict) and tl.get("options"):
                extra = set(tl["options"]) - set(tl.get("codes") or [])
                if extra:
                    bad(p, f"options of codes not in codes: {sorted(extra)} (04.127)")
            ks = e.get("keys") if isinstance(e, dict) else None
            for a in (ks or {}).get("assert") or []:
                if ("op" in a) == ("present" in a):
                    bad(p, "keys assert needs exactly one of op, present (04.128)")
# R63–R73 forms: nothing left in the v1/v2-gap shapes
for p, d in docs.items():
    text = p.read_text()
    if any(getattr(ev, "anchor", None) for ev in YAML().parse(text)):
        bad(p, "YAML anchor or alias (02.48)")
    if "{lock[" in text:
        bad(p, "{lock[…]}: the engine data is `locks` (03.57)")
    if p.parent.name == "tools":
        ty = ((d or {}).get("serve") or {}).get("types")
        if ty is not None and "code" not in ty:
            bad(p, "serve.types without code (06.143)")
    if p.parent.name == "roles" and isinstance(d, dict):
        for k in ("formatter-config", "formatter_configs"):
            if k in d:
                bad(p, f"role marker {k}: formatter_config (03.51)")
    if p.name == "setup.yaml" and isinstance(d, dict):
        for a in d.get("actions") or []:
            ig = a.get("ignore")
            if ig and "per" in ig and not (isinstance(ig["per"], dict) and set(ig["per"]) == {"role", "file"}):
                bad(p, "ignore.per: {role, file} (05.93)")
            if ig and "unless" in ig and not isinstance(ig["unless"], list):
                bad(p, "ignore.unless: a list of patterns")
            if re.search(r"\{(?!files\})[a-z_]+\}", str(a.get("what", ""))):
                bad(p, f"what with placeholders other than {{files}}: {a['what']}")
names = {p.stem for p in docs if p.parent.name == "data"}
if "lock" in names:
    problems.append("data/lock.yaml: the engine data is `locks` (03.57)")
print("\n".join(problems) or "ok")
print(f"{len(docs)} yaml files, {len(packs)} packs, {len(rules)} rules, {len(tools)} tools", file=sys.stderr)
