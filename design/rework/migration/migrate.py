#!/usr/bin/env python3
"""Migrate Forge's bundled packs from the v1 layout (old/packs/) to the v2 format (packs/).

Run from anywhere: `python3 -I design/rework/migration/migrate.py`. It rebuilds packs/ from
old/packs/ every time (old/packs/ is never written), so the migration is reproducible:

1. Mechanical pass (this file): every pack directory of old/packs/ is converted file by file
   into the v2 layout of spec/02-packs.md, with comments kept (ruamel round-trip):
   - identity fields that repeat the path are dropped (`id`, `name`, `tool`, child `level`);
   - `detect`, norm/capability/rule/offer `when`, signal conditions become one `when:` Condition
     (spec/03, "Condition");
   - `context:` becomes `norms:`; `extensions:`/`offer_code:`/ecosystem `code:` become `code:`;
   - rules split into rules/ and policies/ (permission, guard, sandbox, behaviour);
   - rule targets become enforcements (`ast-grep`, `grep`, `tool`, `keys`, `files`, `run`),
     `examples` become `tests`, `advise`/`mode: advise`/`forge_advise` become `severity`;
   - adapters/ becomes tools/ (+ commands/ for command models); builtins/ becomes data/;
     offers/ + init/ become setups/; languages/ and import-names.yaml become ecosystem.yaml
     sections; models.tsv and test-blocks.yaml become data/ YAML.
2. Model changes (tables in this file): D3 tool placement (MOVES), merged per-runner rules
   (MERGES), shell scripts rewritten into actions/placeholders (SHELL in shell_rules.py).
3. Manual overlay: files under design/rework/migration/manual/ are copied over the result
   (hand-written v2 files for what the tables cannot express); DELETE lists files removed.

Everything the pass could not express is recorded in design/rework/migration/log.json, which
REPORT.md summarises.
"""
from __future__ import annotations

import collections
import copy
import json
import re
import shlex
import shutil
import sys
import tomllib
from pathlib import Path

from ruamel.yaml import YAML
from ruamel.yaml.comments import CommentedMap as CM
from ruamel.yaml.comments import CommentedSeq as CS
from ruamel.yaml.scalarstring import DoubleQuotedScalarString as DQ

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
OLD = REPO / "old" / "packs"
NEW = REPO / "packs"
MANUAL = HERE / "manual"
sys.path.insert(0, str(HERE))

import shell_rules  # noqa: E402  (the hand-made rewrites of shell enforcements)

LOG: dict[str, list] = collections.defaultdict(list)
COUNT: collections.Counter = collections.Counter()


def log(cat: str, where: str, what: str) -> None:
    LOG[cat].append({"file": where, "what": what})


# --------------------------------------------------------------------------------------------
# YAML I/O (comment-preserving)
# --------------------------------------------------------------------------------------------

def yaml_rt() -> YAML:
    y = YAML()
    y.preserve_quotes = True
    y.width = 4096
    y.indent(mapping=2, sequence=4, offset=2)
    return y


Y = yaml_rt()


def load(p: Path):
    with p.open() as f:
        return Y.load(f)


def dump(data, p: Path) -> None:
    p.parent.mkdir(parents=True, exist_ok=True)
    with p.open("w") as f:
        Y.dump(data, f)


def flow(x):
    """Mark a new mapping/sequence for flow style (`{a: 1}`), recursively for small leaves."""
    if isinstance(x, dict):
        m = x if isinstance(x, CM) else CM(x)
        m.fa.set_flow_style()
        for k in list(m):
            m[k] = flow(m[k])
        return m
    if isinstance(x, list):
        s = x if isinstance(x, CS) else CS(x)
        s.fa.set_flow_style()
        for i, v in enumerate(s):
            s[i] = flow(v)
        return s
    return x


def cm(*pairs, **kw) -> CM:
    m = CM()
    for k, v in pairs:
        m[k] = v
    for k, v in kw.items():
        m[k] = v
    return m


def rename(m: CM, old: str, new: str) -> None:
    """Rename a key in place, keeping its position and its comments."""
    if old not in m:
        return
    keys = list(m.keys())
    pos = keys.index(old)
    val = m.pop(old)
    com = m.ca.items.pop(old, None)
    m.insert(pos, new, val)
    if com:
        m.ca.items[new] = com


def replace(m: CM, key: str, new_key: str, value) -> None:
    """Put `value` under `new_key` where `key` was (comments kept)."""
    if key not in m:
        m[new_key] = value
        return
    rename(m, key, new_key)
    m[new_key] = value


def plain(x):
    """A plain Python copy (dict/list/str) of a ruamel value."""
    if isinstance(x, dict):
        return {str(k) if not isinstance(k, (bool, int)) else k: plain(v) for k, v in x.items()}
    if isinstance(x, list):
        return [plain(v) for v in x]
    if hasattr(x, "value") and isinstance(x, str):
        return str(x)
    if isinstance(x, str):
        return str(x)
    return x


def kebab(name: str) -> str:
    return name.replace("_", "-")


# --------------------------------------------------------------------------------------------
# Global indexes, filled by a first read of old/packs
# --------------------------------------------------------------------------------------------

PACK_IDS: list[str] = []
EXTENSIONS: dict[str, str] = {}      # old snake name -> pack id
DATA_RENAME: dict[str, str] = {}     # old builtin data name -> new data name
# R105: data and roles a code entry's code reads that its v1 entry did not list (the request holds only
# what the entry declares, 08.57)
CODE_READS = {
    "squawk-alembic": {"data": ["squawk"]},
    "compose-services": {"data": ["compose-services"]},
    "testcontainers-advice": {"roles": ["packaging-files", "python-tests", "ts-tests", "js-test-setup"]},
}
TOOLS: dict[str, dict] = {}          # tool id -> {'pack': id, 'ops': set, 'versions': bool}
COMMANDS: set[str] = set()
OP_FILES: dict[tuple, str] = {}      # (tool, op) -> 'many' | 'one', from rule usage
FACTS_MACHINE: set[str] = set()      # facts whose signals read the machine
TYPES_TOOL: dict[str, str] = {}      # language engine name -> tool id serving it


def index_old() -> None:
    for p in sorted(OLD.rglob("pack.yaml")):
        pid = str(p.parent.relative_to(OLD))
        PACK_IDS.append(pid)
        d = load(p)
        for e in d.get("extensions") or []:
            EXTENSIONS[e["name"]] = pid
    for p in sorted(OLD.rglob("builtins/*.yaml")):
        DATA_RENAME[p.stem] = kebab(p.stem)
    DATA_RENAME["lock"] = "locks"  # R72: engine data `locks` (03.57)
    for p in sorted(OLD.rglob("adapters/*.yaml")):
        d = load(p)
        pid = str(p.parent.parent.relative_to(OLD))
        ops = set()
        for r in d.get("ranges") or []:
            ops |= set((r.get("ops") or {}).keys())
        if set(d.keys()) - {"tool", "commands"}:
            TOOLS[p.stem] = {"pack": pid, "ops": ops, "versions": "ranges" in d}
        for c in d.get("commands") or {}:
            COMMANDS.add(c)
        te = d.get("types_engine")
        if te:
            TYPES_TOOL[te["engine"]] = p.stem
    for p in sorted(OLD.rglob("ecosystem.yaml")):
        d = load(p)
        for fact, sigs in (d.get("signals") or {}).items():
            for s in sigs:
                if any("env" in a for a in s.get("any") or []) or any(
                    str(a.get("file", "")).startswith(".env") for a in s.get("any") or []
                ):
                    FACTS_MACHINE.add(fact)
        # a fact whose signal names a machine fact is a machine fact (03): db.url -> sql.dialect
    changed = True
    while changed:
        changed = False
        for p in sorted(OLD.rglob("ecosystem.yaml")):
            d = load(p)
            for fact, sigs in (d.get("signals") or {}).items():
                for s in sigs:
                    if fact not in FACTS_MACHINE and set((s.get("facts") or {}).keys()) & FACTS_MACHINE:
                        FACTS_MACHINE.add(fact)
                        changed = True


def is_child(pid: str) -> bool:
    return "/" in pid


# --------------------------------------------------------------------------------------------
# Conditions (spec/03 "Condition")
# --------------------------------------------------------------------------------------------

def dep_atoms(deps, where: str) -> list:
    """[{ecosystem, name, version?}] -> dep atoms, names of one ecosystem and range grouped."""
    groups: dict = collections.OrderedDict()
    for d in deps:
        key = (str(d["ecosystem"]), str(d["version"]) if d.get("version") else None)
        groups.setdefault(key, []).append(str(d["name"]))
    atoms = []
    for (eco, ver), names in groups.items():
        a = cm(("ecosystem", eco), ("name", names[0] if len(names) == 1 else flow(CS(names))))
        if ver:
            a["version"] = ver
        atoms.append(cm(("dep", flow(a))))
    return atoms


def combine(atoms: list, op: str):
    """One condition from atoms: the atom itself, else {op: [...]}."""
    atoms = [a for a in atoms if a is not None]
    if not atoms:
        return None
    if len(atoms) == 1:
        return atoms[0]
    if op == "all":
        # a mapping with several keys is their `all` (03.1), when the keys differ
        keys = [list(a.keys())[0] for a in atoms if len(a) == 1]
        if len(keys) == len(atoms) and len(set(keys)) == len(keys):
            m = CM()
            for a in atoms:
                k = list(a.keys())[0]
                m[k] = a[k]
            return m
    s = CS(atoms)
    return cm((op, s))


def strip_m(rx: str) -> str:
    """A regex for a line-anchored atom: `(?m)` is how lines anchor already."""
    return re.sub(r"^\(\?m\)", "", str(rx))


def conv_detect(d, where: str):
    """v1 `detect` (any one of its facts) -> Condition."""
    if d.get("always"):
        return None  # absent `when` holds (03.2)
    atoms = []
    for k, v in d.items():
        if k == "files_any":
            atoms.append(cm(("files", flow(CS(v)))))
        elif k == "sources_any":
            atoms.append(cm(("sources", flow(CS(v)))))
        elif k == "deps_any":
            atoms.extend(dep_atoms(v, where))
        elif k == "content_any":
            for c in v:
                atoms.append(cm(("content", flow(cm(("files", CS(c["files"])), ("pattern", strip_m(c["pattern"])))))))
        elif k == "facts_any":
            for fk, fv in v.items():
                atoms.append(cm(("facts", flow(cm((fk, fv))))))
        elif k == "library_any":
            for eco in v:
                atoms.append(cm(("library", str(eco))))
        elif k == "always":
            pass
        else:
            log("unmapped", where, f"detect.{k}")
    return combine(atoms, "any")


def conv_context_when(w, where: str):
    """v1 norm/capability `when` {deps (all), files (any), facts (all), packs (any)} -> Condition."""
    parts = []
    if w.get("deps"):
        parts.append(combine(dep_atoms(w["deps"], where), "all"))
    if w.get("files"):
        parts.append(cm(("files", flow(CS(w["files"])))))
    if w.get("facts"):
        parts.append(cm(("facts", flow(CM(w["facts"])))))
    if w.get("packs"):
        parts.append(cm(("packs", flow(CS(w["packs"])))))
    for k in w:
        if k not in ("deps", "files", "facts", "packs"):
            log("unmapped", where, f"when.{k}")
    return combine(parts, "all")


def conv_rule_when(w, where: str):
    """v1 rule `when` {deps (all), facts (all), note} -> (Condition, unmet)."""
    parts = []
    if w.get("deps"):
        parts.append(combine(dep_atoms(w["deps"], where), "all"))
    if w.get("facts"):
        parts.append(cm(("facts", flow(CM(w["facts"])))))
    unmet = None
    if w.get("note"):
        if set(w.get("facts") or {}) & FACTS_MACHINE:
            unmet = str(w["note"])
        else:
            log("dropped", where, f"when.note '{w['note']}': its facts are repo facts (04.13)")
    return combine(parts, "all"), unmet


def signal_atom(a, ins, where: str):
    """One v1 signal `any` entry -> an atom (with `in` from the signal's `in`)."""
    a = dict(a)
    files = a.get("file", a.get("files"))
    if "declares" in a:
        return cm(("declares", a["declares"]))
    if "pin" in a:
        at = cm(("manager", a["pin"]))
        if a.get("version"):
            at["version"] = a["version"]
        if ins:
            at["in"] = flow(CS(ins))
        return cm(("pin", flow(at)))
    if "env" in a:
        at = cm(("var", a["env"]))
        if a.get("regex"):
            at["matches"] = str(a["regex"])
        return cm(("env", flow(at)))
    flist = files if isinstance(files, list) else [files]
    machine = any(str(f).startswith(".env") for f in flist)
    if machine:
        # .env is git-ignored: read on this machine (a run atom), as v1 read it from disk
        outs = []
        for f in flist:
            at = cm(("file", f))
            if a.get("regex"):
                at["pattern"] = strip_m(a["regex"])
            if ins:
                at["in"] = flow(CS(ins))
            outs.append(cm(("local_file", flow(at))))
        return combine(outs, "any")
    if "toml" in a or "json" in a or "yaml" in a:
        fmt = "toml" if "toml" in a else "json" if "json" in a else "yaml"
        outs = []
        for f in flist:
            at = cm(("file", f), ("at", str(a[fmt])))
            if fmt != {"toml": "toml", "json": "json", "yaml": "yaml"}.get(Path(str(f)).suffix.lstrip("."), None):
                at["format"] = fmt
            if a.get("is"):
                at["is"] = str(a["is"])
            if ins:
                at["in"] = flow(CS(ins))
            outs.append(cm(("key", flow(at))))
        return combine(outs, "any")
    if a.get("regex"):
        at = cm(("files", CS(flist)), ("pattern", strip_m(a["regex"])))
        if ins:
            at["in"] = CS(ins)
        return cm(("content", flow(at)))
    if set(a) - {"file", "files"}:
        log("unmapped", where, f"signal atom {sorted(a)}")
    if ins and ins != ["unit"]:
        # R64: the map form of the `files` atom takes `in` (03 Formats)
        COUNT["files atom with in (R64)"] += 1
        return cm(("files", flow(cm(("globs", flow(CS(flist))), ("in", flow(CS(ins)))))))
    return cm(("files", flow(CS(flist))))


IN_MAP = {"package": "unit", "root": "project"}


def conv_signal(s, where: str) -> CM:
    out = CM()
    out["rank"] = s["rank"]
    if s.get("pinned"):
        out["pinned"] = True
        if s.get("in"):
            out["in"] = flow(CS([IN_MAP[str(i)] for i in s["in"]]))
    else:
        out["value"] = s["value"]
    ins = [IN_MAP[str(i)] for i in s.get("in") or []] if not s.get("pinned") else []
    parts = []
    if s.get("any"):
        parts.append(combine([signal_atom(a, ins, where) for a in s["any"]], "any"))
    if s.get("facts"):
        parts.append(cm(("facts", flow(CM(s["facts"])))))
    for k in s:
        if k not in ("rank", "value", "pinned", "in", "any", "facts"):
            log("unmapped", where, f"signal.{k}")
    w = combine(parts, "all")
    if w is not None:
        out["when"] = w
    return flow(out) if len(str(plain(out))) < 160 else out


def conv_lib_cond(c, eco: str, where: str):
    """A v1 library condition item ({key, is, equals, nonempty, item_matches}, files,
    published, all/any/not) -> Condition."""
    if isinstance(c, dict):
        if "all" in c:
            return cm(("all", CS([conv_lib_cond(x, eco, where) for x in c["all"]])))
        if "any" in c:
            return cm(("any", CS([conv_lib_cond(x, eco, where) for x in c["any"]])))
        if "not" in c:
            return cm(("not", conv_lib_cond(c["not"], eco, where)))
        if "published" in c:
            return cm(("published", eco))
        if "files" in c:
            return cm(("files", flow(CS(c["files"]))))
        if "key" in c:
            at = cm(("at", str(c["key"])))
            for k, nk in (("is", "is"), ("equals", "equals"), ("nonempty", "nonempty"), ("item_matches", "matches")):
                if k in c:
                    at[nk] = c[k]
            return cm(("key", flow(at)))
    log("unmapped", where, f"library condition {c}")
    return None


# --------------------------------------------------------------------------------------------
# pack.yaml
# --------------------------------------------------------------------------------------------

SETTINGS_SECTION = {"python": "python", "docker/compose": "docker"}


def conv_settings(s, pid: str, where: str):
    """v1 `settings: {<section>: {description, properties}}` -> one Shape for the pack's own
    section of forge.yaml's settings (keyed by pack id, 07.35)."""
    sec = s[SETTINGS_SECTION[pid]]
    props = sec["properties"]
    if pid == "docker/compose":
        # v1 `docker.compose.not-dependencies` -> settings.docker/compose.not-dependencies
        props = props["compose"]["properties"]
    return cm(("properties", props))


def conv_pack(src: Path, dst: Path, pid: str, eco_code: list) -> None:
    d = load(src)
    where = f"packs/{pid}/pack.yaml"
    if "id" in d:
        if d["id"] != pid:
            log("identity", where, f"id {d['id']} != path")
        del d["id"]
        COUNT["dropped id/name/tool"] += 1
    if "level" in d:
        if is_child(pid) or d["level"] == "project":
            del d["level"]
            COUNT["dropped default/child level"] += 1
    if "detect" in d:
        w = conv_detect(d["detect"], where)
        if w is None:
            del d["detect"]
        else:
            replace(d, "detect", "when", w)
        COUNT["detect -> when"] += 1
    if "context" in d:
        rename(d, "context", "norms")
        for item in d["norms"]:
            if "id" in item:
                del item["id"]
            if "when" in item:
                item["when"] = conv_context_when(item["when"], where)
                COUNT["norm when -> Condition"] += 1
            COUNT["norms"] += 1
    code = CS()

    def reads(entry):
        # R105: a code entry declares every data and role its code reads (the v1 lists missed some)
        for key in ("data", "roles"):
            extra = [x for x in CODE_READS.get(str(entry["name"]), {}).get(key, []) if x not in (entry.get(key) or [])]
            if extra:
                entry[key] = flow(CS(list(entry.get(key) or []) + extra))
        return entry

    for e in d.get("extensions") or []:
        entry = cm(("kind", "check"), ("name", kebab(e["name"])), ("description", e["description"]))
        if e.get("data"):
            entry["data"] = flow(CS([DATA_RENAME.get(x, kebab(x)) for x in e["data"]]))
        if e.get("roles"):
            entry["roles"] = flow(CS(e["roles"]))
        if e.get("tools"):
            entry["tools"] = flow(CS(e["tools"]))
        code.append(reads(entry))
        COUNT["code entries (check)"] += 1
    oc = d.get("offer_code") or {}
    for name, desc in (oc.get("actions") or {}).items():
        code.append(reads(cm(("kind", "setup-action"), ("name", kebab(name)), ("description", desc))))
        COUNT["code entries (setup-action)"] += 1
    for name, desc in (oc.get("services") or {}).items():
        # R49 dropped the setup-service kind; the testcontainers setups use it as a setup action
        code.append(reads(cm(("kind", "setup-action"), ("name", kebab(name)), ("description", desc))))
        log("model", where, f"offer_code.services.{name} -> setup-action (setup-service dropped by R49)")
    sv = OLD / pid / "builtins" / "sandbox_values.yaml"
    if sv.exists():
        for name, v in load(sv).items():
            code.append(cm(("kind", "sandbox-value"), ("name", str(v.get("code", name))),
                           ("description", f"Finds this machine's {{{name}}} for sandbox policies (data/sandbox-values.yaml)."),
                           ("data", flow(CS(["sandbox-values"])))))
            COUNT["code entries (sandbox-value)"] += 1
    for e in eco_code:
        code.append(e)
    if "extensions" in d:
        if code:
            replace(d, "extensions", "code", code)
        else:
            del d["extensions"]
    elif code:
        d["code"] = code
    if "offer_code" in d:
        del d["offer_code"]
    if "settings" in d:
        d["settings"] = conv_settings(d["settings"], pid, where)
    if "tool_off" in d:
        for t in d["tool_off"]:
            rename(t, "expects", "code")
    dump(d, dst)
    COUNT["pack.yaml"] += 1


# --------------------------------------------------------------------------------------------
# Rules and policies
# --------------------------------------------------------------------------------------------

POLICY_TARGETS = {"permission", "guard", "sandbox"}
FILE_FORMS = {"pair", "immutable", "forbidden", "related"}


def shell_words(cmd: str):
    try:
        return shlex.split(cmd)
    except ValueError:
        return None


def conv_action(cmd: str, where: str):
    """A v1 shell command -> (action, flags) when it is one call; else None.

    flags: set of {'advice', 'files', 'file'}."""
    flags = set()
    cmd = str(cmd).strip()
    while True:
        m = re.match(r"^(forge_advise|forge_once)\s+(.*)$", cmd, re.S)
        if not m:
            break
        flags.add("advice")
        cmd = m.group(2).strip()
    w = shell_words(cmd)
    if not w or "\n" in cmd or any(c in cmd for c in ";|&$`<>()"):
        return None, flags
    if w[0] == "forge_do" and len(w) >= 3:
        tool, op, args = w[1], w[2], w[3:]
        a = cm(("tool", tool), ("op", op))
        if "{files}" in args:
            flags.add("files")
            OP_FILES[(tool, op)] = "many"
            args = [x for x in args if x != "{files}"]
        if "{file}" in args:
            flags.add("file")
            OP_FILES[(tool, op)] = "one"
            args = [x for x in args if x != "{file}"]
        if args:
            a["args"] = flow(CS(args))
        return flow(a), flags
    if w[0] == "forge_lock":
        if len(w) == 2:
            return flow(cm(("function", "lock-sync"), ("with", cm(("tool", w[1]))))), flags
        if len(w) == 1:
            return flow(cm(("function", "lock-updated"))), flags
    if w[0] == "forge_test_edits" and len(w) == 1:
        return flow(cm(("function", "test-edits"))), flags
    m = re.match(r"^forge_([a-z_]+)$", w[0])
    if m and m.group(1) in EXTENSIONS:
        rest = w[1:]
        if rest == ["{files}"]:
            flags.add("files")
            rest = []
        a = cm(("extension", kebab(m.group(1))))
        if rest:
            return None, flags
        return flow(a), flags
    return None, flags


SHELL_FIXES = [
    # values reach a command only through placeholders (04.73); the v1 helpers go
    (re.compile(r'"\$FORGE_TMP(/[^"\s$]*)?"'), r"{tmp}\1"),
    (re.compile(r"\$FORGE_TMP\b"), "{tmp}"),
    (re.compile(r"\bforge_do\s+([a-z][a-z0-9-]*)\s+([a-z][a-z0-9-]*)"), r"{op:\1/\2}"),
    (re.compile(r'(^|[;&|]\s*|\b(?:then|do|else)\s+)return(\b)', re.M), r"\1exit\2"),
]


def fix_shell(cmd: str, where: str) -> str | None:
    """A v1 shell command with only mechanical differences -> the v2 shell text; None when it
    uses something only a rewrite can replace (helpers, the forge: note protocol)."""
    s = str(cmd)
    for rx, sub in SHELL_FIXES:
        s = rx.sub(sub, s)
    if re.search(r"\bforge_[a-z_]+|\$\{?FORGE_|\$c_id|forge:", s):
        return None
    return s


def split_forge_files(cmd: str):
    """`${FORGE_FILES:-$(X)}` (the changed files, else all of X) -> (whole with $(X), files with {files})."""
    i = cmd.find("${FORGE_FILES:-$(")
    if i < 0:
        return None
    j, depth = i + len("${FORGE_FILES:-$("), 1
    while depth:
        depth += {"(": 1, ")": -1}.get(cmd[j], 0)
        j += 1
    inner = cmd[i + len("${FORGE_FILES:-"):j]
    assert cmd[j] == "}"
    return cmd[:i] + inner + cmd[j + 1:], cmd[:i] + "{files}" + cmd[j + 1:]


def conv_run_target(t, rule_id: str, where: str, rule: CM, state: dict):
    """A v1 `check` target -> a `run` enforcement (+ rule fix, severity)."""
    e = CM()
    e["phase"] = t["stage"]
    whole_cmd = t.get("run")
    files_cmd = t.get("changed_run")
    split = split_forge_files(str(whole_cmd)) if whole_cmd is not None and files_cmd is None else None
    if split:
        whole_cmd, files_cmd = split
        COUNT["run: ${FORGE_FILES:-…} split into whole + files"] += 1
    for key, cmd in (("whole", whole_cmd), ("files", files_cmd)):
        if cmd is None:
            continue
        act, flags = conv_action(cmd, where)
        if "advice" in flags:
            state["advice"] = True
        if act is None:
            # a shell command: mechanical fixes, else a hand rewrite (shell_rules.SHELL)
            body = re.sub(r"^(forge_advise|forge_once)\s+", "", str(cmd).strip())
            fixed = fix_shell(body, where)
            if fixed is None:
                state["manual"] = True
                act = cm(("shell", body))
            else:
                if key == "files" and "{files}" not in fixed:
                    pass
                act = cm(("shell", fixed))
                COUNT["run: shell kept (mechanical fixes)"] += 1
        else:
            COUNT[f"run: {list(act.keys())[0]} action"] += 1
        if key == "files" and "file" in flags:
            pass
        e[key] = act
    if "format_stdin" in t:
        act, flags = conv_action(t["format_stdin"], where)
        e["format_stdin"] = act if act is not None else cm(("shell", fix_shell(t["format_stdin"], where) or t["format_stdin"]))
    for k in ("when_changed", "config_files", "fail_on_warnings", "timeout", "base"):
        if k in t:
            e[k] = t[k]
    if "fix_run" in t:
        act, _ = conv_action(t["fix_run"], where)
        fix = CM()
        fix["apply"] = act if act is not None else cm(("shell", t["fix_run"]))
        if t.get("fix_lints"):
            fix["reports"] = True
        state["fix"] = fix
    for k in t:
        if k not in ("target", "stage", "run", "changed_run", "format_stdin", "when_changed", "config_files",
                     "fail_on_warnings", "timeout", "base", "fix_run", "fix_lints"):
            log("unmapped", where, f"check.{k}")
    return cm(("run", e))


def conv_pattern_target(t, kind: str, where: str, state: dict, has_tool: bool):
    e = CM()
    for k, v in t.items():
        if k == "target":
            continue
        if k == "mode":
            if v == "advise":
                state["advice"] = True
            elif v != "forbid":
                e["mode"] = v
            continue
        if k == "table":
            e["table"] = "models" if str(v) == "models.tsv" else v
            continue
        if k == "records":
            e["records"] = v
            continue
        e[k] = v
    # keep the comments that sat in the v1 target
    e.ca.items.update({k: c for k, c in t.ca.items.items() if k in e})
    if has_tool:
        e["stand_in"] = True
        COUNT["stand_in (ast-grep beside tool)"] += 1
    return cm((kind, e))


def parse_snippet(tool: str, snippet: str, where: str):
    """A v1 tool target's `snippet` (text shown to the person) -> a settings map relative to
    the tool's table, without the code switch itself (04.46)."""
    s = str(snippet)
    if tool in ("ruff", "ty"):
        import tomllib
        text = re.sub(r"\]\s+(?=[A-Za-z\"])", "]\n", s)  # `[tool.ruff.lint] extend-select = …`
        text = re.sub(r"(\])\s*(\[tool\.)", r"\1\n\2", text)
        text = re.sub(r"\s+#.*$", "", text, flags=re.M)
        text = re.sub(r"(\])\s+(\[)", r"\1\n\2", text)
        text = text.replace("] [", "]\n[")
        try:
            data = tomllib.loads(text)
        except Exception as e:  # noqa: BLE001
            log("unmapped", where, f"snippet not TOML: {s[:80]} ({e})")
            return None
        data = data.get("tool", {}).get(tool, {})
        if tool == "ruff":
            lint = data.get("lint", {})
            lint.pop("extend-select", None)
            lint.pop("select", None)
            if not lint:
                data.pop("lint", None)
        if tool == "ty":
            data.pop("rules", None)
        return data or None
    try:
        data = json.loads("{" + s + "}")
    except Exception:  # noqa: BLE001
        log("unmapped", where, f"snippet not JSON: {s[:80]}")
        return None
    return data


def strip_codes(tool: str, data: dict, codes: list[str], where: str):
    """Remove the entries that only switch an expected code on (apply writes those, 04.45)."""
    if not data:
        return None
    if tool == "biome":
        rules = data.get("linter", {}).get("rules", {})
        for c in codes:
            parts = c.split("/")
            if len(parts) == 3 and parts[0] == "lint":
                grp = rules.get(parts[1])
                if isinstance(grp, dict) and parts[2] in grp:
                    v = grp[parts[2]]
                    if isinstance(v, str):
                        del grp[parts[2]]
                    elif isinstance(v, dict):
                        v.pop("level", None)
                    if not grp:
                        del rules[parts[1]]
        # a group's level (`a11y: error`) switches every code of the group on: codes are switched on only through
        # `codes` (04.46)
        for grp in [g for g, v in rules.items() if isinstance(v, str)]:
            log("model", where, f"biome: linter.rules.{grp}: {rules[grp]} dropped: a group level switches codes on (04.46)")
            del rules[grp]
        if "linter" in data and not rules:
            data["linter"].pop("rules", None)
            if not data["linter"]:
                del data["linter"]
    if tool in ("oxlint", "eslint"):
        rules = data.get("rules", {})
        for k in list(rules):
            if isinstance(rules[k], str):
                del rules[k]
        if not rules:
            data.pop("rules", None)
    if tool == "tsc":
        pass  # tsc's codes are switched on by compiler options: those are its settings
    return data or None


def merge_settings(a, b):
    if a is None:
        return copy.deepcopy(b)
    if b is None:
        return a
    if isinstance(a, dict) and isinstance(b, dict):
        out = dict(a)
        for k, v in b.items():
            out[k] = merge_settings(out.get(k), v) if k in out else copy.deepcopy(v)
        return out
    if isinstance(a, list) and isinstance(b, list):
        return a + [x for x in b if x not in a]
    if a != b:
        LOG["settings-conflicts"].append({"file": "", "what": f"{a} vs {b}"})
    return b


def to_cm(x):
    if isinstance(x, dict):
        m = CM()
        for k, v in x.items():
            m[k] = to_cm(v)
        return m
    if isinstance(x, list):
        return CS([to_cm(v) for v in x])
    return x


# R98, R99: where a tool file puts the codes rules switch on (`audit.effective.at`: its first pointer is
# where apply writes the code's level, or appends the code to a list for a pointer ending in `/-`) and a
# code's options (`config.options_at`: a pointer with `{code}` and the `at` pattern's groups).
# ESLint and oxlint take `[<level>, <options>]`; Biome `{level, options}`; ruff appends to extend-select.
# oxlint's rules are written `plugin/rule` (`eslint/no-console` for its eslint plugin).
CODE_WRITES = {
    "ruff": {"at": [{"code": "^.+$", "pointers": ["/lint/extend-select/-"]}]},
    "eslint": {"options_at": "/rules/{rule}/1"},
    "oxlint": {"at": [{"code": "^(?P<plugin>[^(]+)\\((?P<name>[^)]+)\\)$", "pointers": ["/rules/{plugin}~1{name}", "/rules/{name}"]}],
               "options_at": "/rules/{plugin}~1{name}/1"},
    "biome": {"at": [{"code": "^lint/(?P<group>[^/]+)/(?P<name>.+)$",
                      "pointers": ["/linter/rules/{group}/{name}/level", "/linter/rules/{group}/{name}", "/linter/rules/{group}"]}],
              "options_at": "/linter/rules/{group}/{name}/options"},
}

# R98: tools whose codes a rule cannot write (no `audit.effective.at`): tsc's codes follow from compiler
# options, which are the rule's settings
CODES_NOWHERE = {"tsc"}


def conv_tool_targets(ts, where: str):
    """All v1 `tool` targets of one rule -> one `tool` enforcement per tool (04.44)."""
    by_tool: dict = collections.OrderedDict()
    for t in ts:
        by_tool.setdefault(str(t["tool"]), []).append(t)
    out = []
    for tool, group in by_tool.items():
        codes = []
        settings = None
        for t in group:
            exp = t["expects"]
            for c in (exp if isinstance(exp, list) else [exp]):
                if str(c) not in codes:
                    codes.append(str(c))
            sn = parse_snippet(tool, t["snippet"], where)
            sn = strip_codes(tool, sn, [str(x) for x in (exp if isinstance(exp, list) else [exp])], where)
            settings = merge_settings(settings, sn)
        # 04.46: codes are switched on only through `codes`; merged snippets may switch on another target's code
        settings = strip_codes(tool, settings, codes, where)
        e = cm(("tool", tool))
        if tool in CODES_NOWHERE:
            log("model", where, f"{tool}: codes {codes} dropped: its tool file declares no place for codes (R98); its settings switch them on")
            COUNT["tool enforcement codes dropped (R98)"] += 1
        else:
            e["codes"] = flow(CS(codes))
        options = None
        if tool in ("eslint", "oxlint", "biome") and settings:
            settings, options = split_options(tool, settings, codes, where)
        if settings:
            e["settings"] = to_cm(settings)
            COUNT["tool enforcement with settings"] += 1
        if options:
            e["options"] = to_cm(options)
            COUNT["tool enforcement with options (R65)"] += 1
        COUNT["tool targets merged"] += len(group)
        COUNT["tool enforcements"] += 1
        out.append(cm(("tool", flow(e) if not settings and not options else e)))
    return out


def split_options(tool: str, settings: dict, codes: list[str], where: str):
    """R65: a code's options leave `settings` for the enforcement's `options: {<code>: <value>}`
    (ESLint/oxlint `rules.<code>: [<level>, <value>…]`, Biome `linter.rules.<group>.<rule>:
    {level, options}`); apply writes them beside the code's level (04.127)."""
    settings = copy.deepcopy(settings)
    options = {}
    if tool in ("eslint", "oxlint"):
        rules = settings.get("rules") or {}
        for code in list(rules):
            v = rules[code]
            if isinstance(v, list) and len(v) >= 2:
                key = code
                if tool == "oxlint" and code not in codes:
                    # oxlint's config names `plugin/rule` (`rule` for its eslint plugin); its codes `plugin(rule)`
                    plug, _, name = code.rpartition("/")
                    code = f"{plug or 'eslint'}({name})"
                if code not in codes:
                    log("model", where, f"{tool}: options of {code}, a code the rule does not switch on, stay in settings")
                    continue
                options[code] = v[1] if len(v) == 2 else v[1:]
                del rules[key]
        if "rules" in settings and not rules:
            del settings["rules"]
    if tool == "biome":
        rules = (settings.get("linter") or {}).get("rules") or {}
        for grp in list(rules):
            if not isinstance(rules[grp], dict):
                continue
            for name in list(rules[grp]):
                v = rules[grp][name]
                code = f"lint/{grp}/{name}"
                if isinstance(v, dict) and "options" in v:
                    if code not in codes:
                        log("model", where, f"biome: options of {code}, a code the rule does not switch on, stay in settings")
                        continue
                    options[code] = v["options"]
                    rest = {k: x for k, x in v.items() if k not in ("options", "level")}
                    if rest:
                        rules[grp][name] = rest
                    else:
                        del rules[grp][name]
            if not rules[grp]:
                del rules[grp]
        if "linter" in settings and not rules:
            settings["linter"].pop("rules", None)
            if not settings["linter"]:
                del settings["linter"]
    for k, v in options.items():
        COUNT["code options moved to `options` (R65)"] += 1
    return (settings or None), (options or None)


def conv_keys_target(t, where: str, rule: CM, state: dict):
    e = CM()
    for k, v in t.items():
        if k == "target":
            continue
        if k == "advise":
            if v:
                state["advice"] = True
            continue
        if k == "hint":
            if v == "accept":
                state["accept_hint"] = True
            else:
                state["hint"] = v
            continue
        if k == "setup":
            e["setup"] = flow(cm(("setup", v["offer"]), ("action", v["step"])))
            continue
        e[k] = v
    e.ca.items.update({k: c for k, c in t.ca.items.items() if k in e})
    return cm(("keys", e))


def conv_file_target(t, where: str, state: dict):
    kind = str(t["target"])
    form = CM()
    outer = CM()
    for k, v in t.items():
        if k == "target":
            continue
        if k == "advise":
            if v:
                state["advice"] = True
            continue
        if k == "hint":
            state["hint"] = v
            continue
        if k == "stage":
            outer["phase"] = v
            continue
        if k in ("base", "says"):
            outer[k] = v
            continue
        form[k] = v
    e = CM()
    e[kind] = form
    for k, v in outer.items():
        e[k] = v
    return cm(("files", e))


def policy_from_rule(d: CM, pid: str, name: str, ts: list, where: str) -> CM:
    p = CM()
    p["description"] = d["description"]
    if "when" in d:
        w, _ = conv_rule_when(d["when"], where)
        if w is not None:
            p["when"] = w
    if "review" in d:
        p["review"] = d["review"]
    perms, guards, sandbox = CS(), CS(), CS()
    for t in ts:
        kind = str(t["target"])
        if t.get("once"):
            log("model", where, "once -> behaviour policy (hand-written)")
        if kind == "permission":
            e = cm(("decision", t["decision"]), ("rule", t["rule"]))
            if t.get("via") and t["via"] != "settings":
                e["via"] = t["via"]
            perms.append(flow(e))
        elif kind == "guard":
            e = cm(("decision", t["decision"]))
            if "command" in t:
                e["command"] = t["command"]
            if "check" in t:
                e["decider"] = t["check"]
            if "fact" in t:
                e["fact"] = t["fact"]
            e.ca.items.update({k: c for k, c in t.ca.items.items() if k in e})
            guards.append(e)
        elif kind == "sandbox":
            e = cm(("key", t["path"]), ("value", t["value"]))
            if "os" in t:
                e["os"] = t["os"]
            sandbox.append(flow(e) if not isinstance(t["value"], list) else e)
    if perms:
        p["permissions"] = perms
    if guards:
        p["guards"] = guards
    if sandbox:
        p["sandbox"] = sandbox
    if d.get("notes"):
        p["os_notes"] = d["notes"]
    if "examples" in d:
        p["tests"] = conv_examples(d["examples"], where)
    COUNT["policies"] += 1
    return p


def conv_examples(ex, where: str) -> CM:
    out = CM()
    for k in ("match", "no_match", "deps"):
        if k in ex:
            out[k] = fix_fixture_forge_yaml(ex[k], where)
    return out


def fix_fixture_forge_yaml(cases, where: str):
    """A test fixture's forge.yaml in the v1 format -> v2 (07: no `forge:` key, accept `text`)."""
    if not isinstance(cases, list):
        return cases
    for c in cases:
        if not isinstance(c, dict):
            continue
        for side in ("head", "files"):
            fs = c.get(side)
            if isinstance(fs, dict) and "forge.yaml" in fs:
                import yaml as pyyaml
                v = pyyaml.safe_load(str(fs["forge.yaml"])) or {}
                v.pop("forge", None)
                for a in v.get("accept") or []:
                    if "change" in a:
                        a["text"] = a.pop("change")
                if "enforce" in v:
                    v["decisions"] = v.pop("enforce")
                if "files" in v:
                    v["roles"] = v.pop("files")
                # v1 settings sections at the top level -> settings keyed by pack id (07.35)
                sets = {}
                if isinstance(v.get("docker"), dict) and "compose" in v["docker"]:
                    sets["docker/compose"] = v.pop("docker")["compose"]
                if isinstance(v.get("python"), dict):
                    sets["python"] = v.pop("python")
                if sets:
                    v["settings"] = sets
                fs["forge.yaml"] = pyyaml.safe_dump(v, sort_keys=False, width=4096)
                COUNT["test fixtures: forge.yaml updated"] += 1
    return cases


def conv_rule(src: Path, pid: str, outdir: Path) -> None:
    d = load(src)
    name = src.stem
    rid = f"{pid}/{name}"
    where = f"packs/{pid}/rules/{name}.yaml"
    if d.get("id") and d["id"] != rid:
        log("identity", where, f"id {d['id']} != path")
    d.pop("id", None)
    COUNT["dropped id/name/tool"] += 1
    if "deprecated" in d:
        log("deleted", where, f"deprecated rule (replaced by {d['deprecated'].get('replaced_by')}): R14 drops `deprecated`")
        COUNT["rules deleted (deprecated)"] += 1
        return
    targets = list(d["enforce"])
    kinds = {str(t["target"]) for t in targets}
    pol_ts = [t for t in targets if str(t["target"]) in POLICY_TARGETS]
    rule_ts = [t for t in targets if str(t["target"]) not in POLICY_TARGETS]
    if d.get("history") or d.get("after_edit"):
        log("manual", where, "history/after_edit: hand-written (manual/)")
    if pol_ts:
        pname = name if not rule_ts else f"{name}-command"
        if rule_ts:
            log("model", where, f"split: the guard part is policy {pid}/{pname}")
        p = policy_from_rule(d, pid, pname, pol_ts, where)
        if rule_ts:
            p.pop("tests", None)
            p["tests"] = split_tests(d.get("examples"), policy=True)
        dump(p, outdir / "policies" / f"{pname}.yaml")
        if not rule_ts:
            return
        d["enforce"] = CS(rule_ts)
        if "examples" in d:
            d["examples"] = split_tests(d["examples"], policy=False)
    state: dict = {}
    has_tool = any(str(t["target"]) == "tool" for t in rule_ts)
    enf = CS()
    tool_done = False
    for t in rule_ts:
        k = str(t["target"])
        if k == "tool":
            if not tool_done:
                for e in conv_tool_targets([x for x in rule_ts if str(x["target"]) == "tool"], where):
                    enf.append(e)
                tool_done = True
            continue
        if k in ("ast-grep", "grep"):
            enf.append(conv_pattern_target(t, k, where, state, has_tool and k == "ast-grep"))
        elif k == "check":
            enf.append(conv_run_target(t, rid, where, d, state))
        elif k == "keys":
            enf.append(conv_keys_target(t, where, d, state))
        elif k in FILE_FORMS:
            enf.append(conv_file_target(t, where, state))
        else:
            log("unmapped", where, f"target {k}")
    # comments on the v1 targets (each target's own comment line) move with the list
    enf.ca.items.update(d["enforce"].ca.items)
    d["enforce"] = enf
    # scope
    sc = d.get("scope")
    if sc is not None:
        if sc.get("language") == "any":
            del sc["language"]
        if "paths" in sc:
            paths = list(sc["paths"])
            # v1's `paths` scoped the path targets (forbidden, …) and `files` the content targets. Spec 04 has one
            # scope, drops a finding outside it (04.10), and its wildcards never reach a hidden or vendored path
            # (03.15: `/**` misses `.env`, `.DS_Store`, `node_modules/`), so the path targets' file sets join it.
            extra = [f for t in rule_ts if str(t["target"]) in FILE_FORMS for f in (t.get("files") or [])]
            base = list(sc["files"]) if "files" in sc else paths
            sc["files"] = flow(CS(base + [f for f in extra if f not in base]))
            if extra:
                log("manual-check", where, f"scope.paths {paths} folded into scope.files with the path targets' sets {extra}")
            del sc["paths"]
            COUNT["scope.paths -> scope.files"] += 1
        if not sc:
            del d["scope"]
    # when
    if "when" in d:
        w, unmet = conv_rule_when(d["when"], where)
        if w is None:
            del d["when"]
        else:
            d["when"] = w
            if unmet:
                d.insert(list(d.keys()).index("when") + 1, "unmet", unmet)
        COUNT["rule when -> Condition"] += 1
    # severity, hint, fix
    if state.get("advice"):
        pos = list(d.keys()).index("enforce")
        d.insert(pos, "severity", "advice")
        COUNT["severity: advice"] += 1
    if state.get("accept_hint"):
        d.insert(list(d.keys()).index("enforce"), "accept_hint", True)
    if state.get("hint"):
        d.insert(list(d.keys()).index("enforce"), "hint", state["hint"])
    if state.get("fix"):
        d.insert(list(d.keys()).index("enforce") + 1, "fix", state["fix"])
        COUNT["fix (from fix_run)"] += 1
    if "examples" in d:
        replace(d, "examples", "tests", conv_examples(d["examples"], where))
        COUNT["examples -> tests"] += 1
    if state.get("manual"):
        SHELL_PENDING[rid] = where
    dump(d, outdir / "rules" / f"{name}.yaml")
    COUNT["rules"] += 1


SHELL_PENDING: dict[str, str] = {}


def split_tests(ex, policy: bool):
    """A mixed rule's examples: command cases go to the policy, file cases stay."""
    if not ex:
        return ex
    out = CM()
    for k in ("match", "no_match"):
        cases = [c for c in ex.get(k) or [] if is_command_case(c) == policy]
        if cases:
            out[k] = CS(cases)
    if not policy and "deps" in ex:
        out["deps"] = ex["deps"]
    return out


def is_command_case(c) -> bool:
    if isinstance(c, dict):
        return "command" in c
    s = str(c)
    if "\n" in s.strip() or s.endswith("\n"):
        return False
    # R96: a one-line JSON object is a file's text (package.json), not a command
    try:
        return not isinstance(json.loads(s), dict)
    except ValueError:
        return True


# --------------------------------------------------------------------------------------------
# Capabilities, roles
# --------------------------------------------------------------------------------------------

def conv_capability(src: Path, pid: str, outdir: Path) -> None:
    d = load(src)
    where = f"packs/{pid}/capabilities/{src.name}"
    d.pop("id", None)
    COUNT["dropped id/name/tool"] += 1
    if "when" in d:
        d["when"] = conv_context_when(d["when"], where)
        COUNT["capability when -> Condition"] += 1
    if "examples" in d:
        rename(d, "examples", "tests")
        COUNT["examples -> tests"] += 1
    dump(d, outdir / "capabilities" / src.name)
    COUNT["capabilities"] += 1


# role markers (03.51): the roles the v1 engine read by name
MARKERS = {
    "vendored": "vendored",
    "non-sources": "non_source",
    "generated-sources": "non_source",
    "installed-dependencies": "excluded",
    "test-files": "tests",
    "prose": "prose",
    "tool-caches": "tool_cache",
    "type-environment": "type_environment",
    "packaging-files": "packaging",
    "formatter-configs": "formatter_config",  # R73 (08.14)
}


def conv_role(src: Path, pid: str, outdir: Path) -> None:
    d = load(src)
    where = f"packs/{pid}/roles/{src.name}"
    d.pop("name", None)
    COUNT["dropped id/name/tool"] += 1
    if "default" in d:
        if list(d["default"]) == []:
            del d["default"]
        else:
            rename(d, "default", "files")
    for part in d.get("config") or []:
        rename(part, "when", "needs")
        if "each" in part:
            rename(part["each"], "when", "needs")
    if src.stem in MARKERS:
        d[MARKERS[src.stem]] = True
        COUNT["role markers"] += 1
    dump(d, outdir / "roles" / src.name)
    COUNT["roles"] += 1


# --------------------------------------------------------------------------------------------
# ecosystem.yaml (+ languages/, import-names.yaml)
# --------------------------------------------------------------------------------------------

ECO_CODE_KIND = {"forms": "form", "locks": "lock-reader", "prepare": "prepare", "modules": "modules",
                 "names": "names", "types": "type-service"}


def eco_code_entries(src: Path) -> list:
    """An ecosystem's v1 `code:` -> the pack's `code:` entries (spec 02 "Code kinds")."""
    d = load(src)
    out = []
    for eid, e in (d.get("ecosystems") or {}).items():
        for sec, entries in (e.get("code") or {}).items():
            kind = ECO_CODE_KIND[sec]
            for name, v in entries.items():
                entry = cm(("kind", kind), ("name", name))
                if isinstance(v, dict):
                    entry["description"] = v["description"]
                    if v.get("shape"):
                        entry["shape"] = v["shape"]
                else:
                    entry["description"] = v
                out.append(entry)
                COUNT[f"code entries ({kind})"] += 1
    return out


def conv_language(src: Path, where: str) -> CM:
    d = load(src)
    d.pop("name", None)
    COUNT["dropped id/name/tool"] += 1
    t = d.get("types")
    if t:
        nt = CM()
        nt["tool"] = TYPES_TOOL.get(str(t["engine"]), str(t["engine"]))
        if "edits" in t:
            nt["edits"] = t["edits"]
        for k in t:
            if k not in ("engine", "edits"):
                log("dropped", where, f"language types.{k} ({t[k]}): no field in 03 Language.types")
        d["types"] = flow(nt)
    return d


def conv_ecosystem(src: Path | None, pid: str, dst: Path, languages: list, import_names) -> None:
    where = f"packs/{pid}/ecosystem.yaml"
    d = load(src) if src else CM()
    for eid, e in (d.get("ecosystems") or {}).items():
        code = e.pop("code", None)
        if code and "modules" in code and "modules" not in e:
            pos = list(e.keys()).index("manager") + 1 if "manager" in e else len(e)
            e.insert(pos, "modules", list(code["modules"].keys())[0])
        if import_names is not None and eid == "pypi":
            m = CM()
            for k, v in import_names.items():
                m[k] = flow(CS(v if isinstance(v, list) else [v]))
            pos = list(e.keys()).index("modules") + 1 if "modules" in e else len(e)
            e.insert(pos, "import_names", m)
            COUNT["import-names.yaml -> ecosystem import_names"] += 1
    if "signals" in d:
        for fact, sigs in d["signals"].items():
            d["signals"][fact] = CS([conv_signal(s, where) for s in sigs])
            COUNT["signals -> when"] += len(sigs)
    if "launchers" in d:
        rename(d, "launchers", "tool_runs")
        COUNT["launchers -> tool_runs"] += 1
    for lib in d.get("libraries") or []:
        eco = str(lib["ecosystem"])
        conds = [conv_lib_cond(c, eco, where) for c in lib.get("all") or []]
        if "all" in lib:
            del lib["all"]
            lib["when"] = combine(conds, "all") if len(conds) > 1 else conds[0]
            if len(conds) > 1:
                lib["when"] = cm(("all", CS(conds)))
        COUNT["libraries -> when"] += 1
    for k in list(d.keys()):
        if k not in ("ecosystems", "facts", "signals", "dependencies", "locks", "tool_runs", "workspaces",
                     "libraries", "publish", "languages"):
            log("unmapped", where, f"ecosystem.{k}")
    if languages:
        langs = CM()
        for lp in languages:
            langs[lp.stem] = conv_language(lp, where)
            COUNT["languages/ -> ecosystem languages"] += 1
        d["languages"] = langs
    dump(d, dst)
    COUNT["ecosystem.yaml"] += 1


# --------------------------------------------------------------------------------------------
# data/ (builtins/, models.tsv, test-blocks.yaml)
# --------------------------------------------------------------------------------------------

def conv_data(src: Path, pid: str, outdir: Path) -> None:
    d = load(src)
    new = DATA_RENAME[src.stem]
    if src.stem == "records":
        # 04.38: `records: <name>` reads data/<name>.yaml as the record syntax
        for key, val in d.items():
            dump(val, outdir / "data" / f"{key}.yaml")
            log("model", f"packs/{pid}/builtins/records.yaml", f"records key {key} -> data/{key}.yaml (04.38)")
        COUNT["builtins -> data"] += 1
        return
    if src.stem == "sandbox_values":
        for k, v in d.items():
            v.pop("code", None)  # the code entry `sandbox-value: docker-socket` binds it (pack.yaml)
    dump(d, outdir / "data" / f"{new}.yaml")
    if new != src.stem:
        COUNT["data names kebab-cased"] += 1
    COUNT["builtins -> data"] += 1


def conv_models_tsv(src: Path, outdir: Path) -> None:
    """models.tsv -> data/models.yaml: one record per model id (the key), `-` as null."""
    header = None
    comments = []
    m = CM()
    for line in src.read_text().splitlines():
        if line.startswith("#") and "\t" in line:
            header = line[1:].split("\t")
            continue
        if line.startswith("#"):
            comments.append(line[1:].strip())
            continue
        if not line.strip():
            continue
        cells = line.split("\t")
        rec = CM()
        for h, c in zip(header[1:], cells[1:]):
            if c == "-":
                rec[h] = None
            elif h == "rejects":
                rec[h] = flow(CS(c.split(",")))
            else:
                rec[h] = c
        m[cells[0]] = flow(rec)
    text = "\n".join(("# " + c).replace("`table: models.tsv`", "`table: models`") if c else "#" for c in comments
                     if "FORGE_BLESS" not in c and "regenerate them" not in c and "they differ" not in c)
    p = outdir / "data" / "models.yaml"
    p.parent.mkdir(parents=True, exist_ok=True)
    import io
    buf = io.StringIO()
    Y.dump(m, buf)
    p.write_text(text + "\n# The key is the model id (`{key}` in a table pattern, 04.33).\n" + buf.getvalue())
    COUNT["models.tsv -> data/models.yaml"] += 1
    COUNT["data table as map (R67)"] += 1


def conv_test_blocks(src: Path, lang: str, outdir: Path) -> None:
    """test-blocks.yaml (several ast-grep rule documents) -> data/test-blocks.yaml, key per language."""
    import io
    docs = list(YAML().load_all(src.read_text()))
    head = [l for l in src.read_text().splitlines() if l.startswith("#")]
    head = head[: next((i for i, l in enumerate(head) if not l.startswith("#")), len(head))]
    seq = CS()
    for doc in docs:
        doc.pop("language", None)
        seq.append(doc)
    m = cm((lang, seq))
    buf = io.StringIO()
    Y.dump(m, buf)
    p = outdir / "data" / "test-blocks.yaml"
    p.parent.mkdir(parents=True, exist_ok=True)
    lead = "\n".join(l for l in src.read_text().splitlines()[:6] if l.startswith("#"))
    p.write_text(lead + "\n" + buf.getvalue())
    COUNT["test-blocks.yaml -> data/test-blocks.yaml"] += 1


# --------------------------------------------------------------------------------------------
# adapters/ -> tools/ + commands/
# --------------------------------------------------------------------------------------------

def write_commands(cmds, pid: str, outdir: Path, where: str) -> None:
    """v1 `commands: {name: model}` -> one commands/<cmd>.yaml per distinct model, the other
    names sharing it as `aliases` (06 Formats)."""
    groups: dict = collections.OrderedDict()
    for name, model in cmds.items():
        groups.setdefault(json.dumps(plain(model), sort_keys=True), []).append((name, model))
    for _, members in groups.items():
        name, model = members[0]
        m = CM()
        if len(members) > 1:
            m["aliases"] = flow(CS([n for n, _ in members[1:]]))
        for k, v in model.items():
            m[k] = v
        m.ca.items.update(model.ca.items)
        if name in TOOLS:
            COUNT["command models sharing a tool's id (R63)"] += 1
        dump(m, outdir / "commands" / f"{name}.yaml")
        COUNT["command models"] += 1
        if len(members) > 1:
            COUNT["command models: aliases"] += len(members) - 1


def words(t):
    if t is None:
        return None
    w = shlex.split(str(t))
    return flow(CS(w))


def candidate(c, tool: str):
    """A v1 launch candidate -> v2 (06 "Launch candidate")."""
    if isinstance(c, str):
        if c == "pinned":
            return flow(cm(("tool", tool)))
        return c
    c = CM(c)
    if "program" in c:
        return flow(cm(("tool", c["program"])))
    return flow(c) if len(str(plain(c))) < 120 else c


def conv_reader(r, tool: str, where: str):
    out = CM()
    for k, v in r.items():
        if k == "read":
            out["lines"] = v
        elif k == "requires":
            conds = []
            for q in v:
                q = dict(q)
                if "exists" in q:
                    conds.append(cm(("files", flow(CS(q["exists"] if isinstance(q["exists"], list) else [q["exists"]])))))
                elif "files" in q and "line" in q:
                    conds.append(cm(("content", flow(cm(("files", CS(q["files"])), ("pattern", strip_m(q["line"])))))))
                else:
                    log("unmapped", where, f"reader requires {q}")
            # v1 read `requires` as alternatives (old forge-check readers.rs: `requires.iter().any(...)`)
            out["when"] = combine(conds, "any")
        else:
            out[k] = v
    out.ca.items.update({("lines" if k == "read" else k): c for k, c in r.ca.items.items()})
    return out


def conv_types_engine(te, tool: str, where: str):
    s = CM()
    s["language"] = te["engine"]
    for k, v in te.items():
        if k in ("engine",):
            continue
        if k == "code":
            s.insert(0, "code", v)  # R66: serve.types names its type-service code (06.143)
            COUNT["serve.types.code (R66)"] += 1
            continue
        if k == "server":
            log("dropped", where, f"types_engine.server ({v}): no field in 06 serve.types")
            continue
        if k == "examples":
            s["tests"] = v
            continue
        if k == "servers":
            for sv in v:
                if "run" in sv:
                    sv["run"] = CS([candidate(c, tool) for c in sv["run"]])
            s["servers"] = v
            continue
        s[k] = v
    return s


def conv_lsp(l, tool: str, where: str):
    s = CM()
    for k, v in l.items():
        if k == "paths":
            for name, p in v.items():
                if "candidates" in p:
                    p["candidates"] = CS([candidate(c, tool) for c in p["candidates"]])
        s[k] = v
    return s


def op_placeholders(word: str) -> list[str]:
    """The `{name}` placeholders of an operation template's word (06.38); a `{{…}}` span is literal text."""
    out, i = [], 0
    while (s := word.find("{", i)) >= 0:
        if word.startswith("{{", s):
            e = word.find("}}", s + 2)
            i = len(word) if e < 0 else e + 2
            continue
        m = re.match(r"\{([^{}\s]+)\}", word[s:])
        if m:
            out.append(m.group(1))
            i = s + m.end()
        else:
            i = s + 1
    return out


def tool_description(d, tool: str) -> str:
    """Tool files need a one-line description (02); v1 adapters had none: their first comment."""
    lines = []
    if d.ca.comment and d.ca.comment[1]:
        for tok in d.ca.comment[1]:
            lines.extend(x.strip().lstrip("#").strip() for x in tok.value.splitlines())
    first = next((l for l in lines if l), "")
    m = re.match(r"^([^.(:§]+?)[.(:]", first)
    desc = (m.group(1) if m else first).strip().rstrip(",;")
    if not desc or len(desc) > 100:
        desc = tool
    return desc


def conv_adapter(src: Path, pid: str, outdir: Path) -> None:
    d = load(src)
    tool = src.stem
    where = f"packs/{pid}/tools/{tool}.yaml"
    d.pop("tool", None)
    cmds = d.pop("commands", None)
    if cmds:
        write_commands(cmds, pid, outdir, f"packs/{pid}/adapters/{src.name}")
    if not d:
        COUNT["adapters -> commands only"] += 1
        return
    t = CM()
    # the file's leading comment block stays at the top
    if d.ca.comment:
        t.ca.comment = d.ca.comment
    t["description"] = DESCRIPTIONS.get(tool) or tool_description(d, tool)
    log("generated", where, f"description '{t['description']}' (v1 adapters had none)")
    if "label" in d:
        t["label"] = d["label"]
    # source (06.17-06.24; R35)
    src_list = CS()
    runner = str(d.get("runner", "project"))
    if "fallback" in d:
        src_list.append(flow(cm(("project", cm(("configured", True))))))
        src_list.append("pinned")
    elif runner == "pinned" or ("pinned" in d and runner != "path"):
        src_list.append("pinned")
    elif runner == "path":
        if "path_names" in d:
            src_list.append(flow(cm(("path", cm(("path_names", d["path_names"]))))))
        else:
            src_list.append("path")
    else:
        if d.get("node"):
            src_list.append(flow(cm(("project", cm(("runtime", "node"))))))
        else:
            src_list.append("project")
        if "path_names" in d:
            src_list.append(flow(cm(("path", cm(("path_names", d["path_names"]))))))
    t["source"] = src_list
    if "pick" in d:
        subs = CS()
        for p in d["pick"]:
            if "missing" in p:
                subs.append(flow(cm(("tool", p["tool"]), ("when_unavailable", True))))
                continue
            globs = CS(["**/" + f if "/" not in f else f for f in p.get("files") or []])
            w = cm(("content", flow(cm(("files", globs), ("pattern", re.escape(str(p["contains"]))))))) if p.get("contains") \
                else cm(("files", flow(globs)))
            subs.append(flow(cm(("tool", p["tool"]), ("when", w))))
        t["substitutes"] = subs
        COUNT["pick -> substitutes"] += 1
    if "packages" in d:
        t["packages"] = d["packages"]
    ver = CM()
    if "version_args" in d:
        ver["args"] = words(d["version_args"])
    if d.get("plugin"):
        ver["cached"] = False
        COUNT["plugin -> version.cached: false"] += 1
    if d.get("present") == "covered":
        ver["uncovered"] = "absent"
    if ver:
        t["version"] = flow(ver)
    if "ranges" in d:
        vs = CM()
        vs["verified"] = d["verified"]
        rs = CS()
        decl: dict = collections.OrderedDict()
        for r in d["ranges"]:
            nr = CM()
            for k in ("from", "to", "source"):
                if k in r:
                    nr[k] = r[k]
            ops = CM()
            for op, tmpl in r["ops"].items():
                if tmpl is None:
                    ops[op] = None
                    decl.setdefault(op, set())
                    continue
                # v1 split a template on spaces; shlex would also take a Go template's quotes and backslashes
                # (actionlint's `{{"\x20"}}`, `\n`) away
                w = str(tmpl).split() if "{{" in str(tmpl) else shlex.split(str(tmpl))
                use = OP_FILES.get((tool, op))
                dl = decl.setdefault(op, set())
                if "{args}" in w:
                    dl.add("rest")
                if "stdin" in op or w[-1:] == ["-"]:
                    dl.add("stdin")
                if use == "one" or "stdin" in op:
                    w = ["{file}" if x == "{args}" else x for x in w]
                    dl.discard("rest")
                    dl.add("one")
                elif use == "many":
                    if "{args}" in w:
                        w = [x for x in w]  # {args} stays before the files
                    if "{files}" not in w:  # v1's own `{files}` stays where it was (squawk, sqlfluff: no second list)
                        w.append("{files}")
                    dl.add("many")
                    dl.add("rest")
                else:
                    dl.add("rest")
                # R97: a template's placeholders are declared by its operation (06.38)
                for x in w:
                    for name in op_placeholders(x):
                        if name in ("file", "files") and not ({"one", "many"} & dl):
                            dl.add("one" if name == "file" else "many")
                        elif name == "base":
                            dl.add("base")
                        elif name.isdigit():
                            dl.add(f"params:{name}")
                ops[op] = flow(CS(w))
            nr["ops"] = ops
            nr.ca.items.update({k: c for k, c in r.ca.items.items() if k in nr})
            rs.append(nr)
        vs["ranges"] = rs
        t["versions"] = vs
        opd = CM()
        engine = d.get("engine")
        for op, flags in decl.items():
            o = CM()
            params = max((int(f[7:]) for f in flags if f.startswith("params:")), default=0)
            if params:
                o["params"] = params
            if "rest" in flags:
                o["rest"] = True
            if "one" in flags:
                o["files"] = "one"
            elif "many" in flags:
                o["files"] = "many"
            if "stdin" in flags:
                o["stdin"] = True
            if "base" in flags:
                o["base"] = True
            if engine and op in engine["ops"]:
                o["settled_by"] = "types"
                o["settle"] = flow(cm(("files", engine["files"]), ("whole", engine["whole"]), ("line", engine["line"])))
                COUNT["engine -> settled_by: types"] += 1
            opd[op] = flow(o)
        t["operations"] = opd
        COUNT["ranges -> versions + operations"] += 1
    if "usage" in d:
        t["usage"] = d["usage"]
    if "direct" in d:
        m = re.search(r"\\s\+\(\?:([a-z|-]+)\)", str(d["direct"]))
        if m:
            t["direct"] = flow(cm(("subcommands", flow(CS(m.group(1).split("|"))))))
        COUNT["direct regex dropped or -> subcommands"] += 1
    for k in ("run_by", "named"):
        if k in d:
            log("dropped", where, f"{k}: {plain(d[k])} (the guard and 04.75 read parsed command positions)")
    if "codes" in d:
        c = CM()
        if d["codes"].get("op"):
            c["list"] = d["codes"]["op"]
        renames = CS()
        for code, h in (d["codes"].get("history") or {}).items():
            codes = list(h["codes"])
            since = str(h["since"])
            if len(codes) > 1:
                since = RENAME_SINCE.get((tool, str(code)), since)
                if (tool, str(code)) not in RENAME_SINCE and tool != "biome":
                    log("data-check", where, f"rename {code} <- {codes[1:]}: `since` {since} is v1's availability release, not the rename's")
                renames.append(flow(cm(("code", str(code)), ("since", since), ("earlier", flow(CS(list(reversed(codes[1:]))))))))
                if str(h["since"]) != since:
                    c[str(code)] = flow(cm(("since", str(h["since"]))))
            else:
                c[str(code)] = flow(cm(("since", since)))
        if renames:
            c["renames"] = renames
            COUNT["codes.history -> codes.renames"] += len(renames)
        t["codes"] = c
    cfg = CM()
    if "config" in d:
        cfg["locations"] = d["config"]["places"]
        if d["config"].get("unprefixed"):
            cfg["unprefixed"] = d["config"]["unprefixed"]
    fc = d.get("forge_config")
    if fc:
        cfg["dialect"] = fc["format"]
        if "table" in fc:
            cfg["table"] = fc["table"]
        if "include" in fc:
            cfg["layering"] = cm(("include", flow(CM(fc["include"]))))
        if "owned" in fc:
            owned = CM(fc["owned"])
            if isinstance(owned.get("level"), str):
                # R103: an owned key's value is written in the file's own types: v1 wrote it as TOML text
                owned["level"] = tomllib.loads(f"v = {owned['level']}")["v"]
            cfg["layering"] = cm(("owned_keys", flow(owned)))
        for k in ("base", "create", "replaces"):
            if k in fc:
                cfg[k] = fc[k]
        pers = CM()
        if "local_arg" in fc:
            pers["arg"] = fc["local_arg"]
        if "local_env" in fc:
            pers["env"] = fc["local_env"]
        if pers:
            cfg["personal"] = flow(pers)
        for k in fc:
            if k not in ("format", "table", "include", "owned", "base", "create", "replaces", "local_arg", "local_env"):
                log("unmapped", where, f"forge_config.{k}")
        COUNT["forge_config -> config"] += 1
    if "switch_off" in d:
        so = d["switch_off"]
        off = CM()
        off["form"] = so["expects"]
        for k in ("files", "path", "value"):
            off[k] = so[k]
        cfg["off"] = off
        COUNT["switch_off -> config.off"] += 1
    if cfg:
        t["config"] = cfg
    if "audit" in d:
        a = d["audit"]
        na = CM()
        for k, v in a.items():
            if k == "places":
                na["applies"] = v
            elif k == "report":
                na["report"] = conv_reader(v, tool, where)
            else:
                na[k] = v
        t["audit"] = na
    if tool in CODE_WRITES:
        # R98, R99: where rules' codes (audit.effective.at; the first pointer is where apply writes) and a
        # code's options (config.options_at) go
        cw = CODE_WRITES[tool]
        if "at" in cw:
            eff = t["audit"].setdefault("effective", CM())
            eff["at"] = CS([flow(cm(("code", a["code"]), ("pointers", flow(CS(a["pointers"]))))) for a in cw["at"]])
        if "options_at" in cw:
            t["config"]["options_at"] = cw["options_at"]
        COUNT["code places declared (R98, R99)"] += 1
    if "findings" in d:
        rd = CM()
        for op, r in d["findings"].items():
            rd[op] = conv_reader(r, tool, where)
        rd.ca.items.update(d["findings"].ca.items)
        t["read"] = rd
        COUNT["findings -> read"] += len(rd)
    if "diagnostics" in d:
        dg = d["diagnostics"]
        rename(dg, "totals", "summary")
        t["diagnostics"] = dg
    prov = d.get("provision")
    if prov is not None:
        p = CM()
        version = prov.get("version") or d.get("pinned") or d.get("fallback")
        if version:
            p["version"] = version
        for k, v in prov.items():
            if k != "version":
                p[k] = v
        if "session_path" in d:
            p["expose"] = cm(("when", cm(("facts", flow(CM(d["session_path"]["facts"]))))))
            COUNT["session_path -> provision.expose.when"] += 1
        t["provision"] = p
    elif "pinned" in d:
        log("unmapped", where, "pinned without provision")
    serve = CM()
    if "types_engine" in d:
        serve["types"] = conv_types_engine(d["types_engine"], tool, where)
    if "lsp" in d:
        serve["lsp"] = conv_lsp(d["lsp"], tool, where)
    if "mcp" in d:
        serve["mcp"] = d["mcp"]
    if serve:
        t["serve"] = serve
    if "environment" in d and str(d["environment"]) != "pypi":
        log("unmapped", where, f"environment: {d['environment']}")
    if "environment" in d and isinstance(d["environment"], dict):
        pass
    known = {"runner", "pinned", "verified", "usage", "ranges", "findings", "provision", "pick", "version_args",
             "plugin", "packages", "environment", "config", "run_by", "diagnostics", "fallback", "codes",
             "forge_config", "audit", "types_engine", "lsp", "path_names", "direct", "session_path", "switch_off",
             "named", "node", "label", "present", "engine", "mcp"}
    for k in d:
        if k not in known:
            log("unmapped", where, f"adapter.{k}")
    dump(t, outdir / "tools" / f"{tool}.yaml")
    COUNT["tools"] += 1


# where the first comment line of the v1 adapter does not make a one-line description
DESCRIPTIONS = {
    "tflint-ruleset-aws": "tflint's AWS ruleset, a plugin the tflint extension enables where the AWS provider is used",
    "tflint-ruleset-azurerm": "tflint's AzureRM ruleset, a plugin the tflint extension enables where the AzureRM provider is used",
    "tflint-ruleset-google": "tflint's Google ruleset, a plugin the tflint extension enables where the Google provider is used",
    "typescript-native": "TypeScript 7, the native compiler, and its language server",
    "editorconfig-checker": "editorconfig-checker, Forge's own pinned EditorConfig checker",
    "serena": "Serena, the code-navigation MCP server",
    "lint-imports": "import-linter, the project's own",
    "depcruise": "dependency-cruiser, the project's own",
    "graphql-codegen": "GraphQL Code Generator, the project's own",
    "mikro-orm": "MikroORM's CLI, the project's own",
    "yarn": "Yarn, the project's package manager, found on PATH",
}


# The release a code got its current name, where the v1 file's own comments say it (ruff's
# changelog lines quoted in python/adapters/ruff.yaml): TCH -> TC in 0.8.0; flake8-trio merged
# into flake8-async in 0.5.0 (TRIO1xx -> ASYNC1xx, old ASYNC100 -> ASYNC210).
RENAME_SINCE = {
    ("ruff", "TC004"): "0.8.0",
    ("ruff", "ASYNC100"): "0.5.0",
    ("ruff", "ASYNC105"): "0.5.0",
    ("ruff", "ASYNC110"): "0.5.0",
    ("ruff", "ASYNC210"): "0.5.0",
}


# --------------------------------------------------------------------------------------------
# offers/ + init/ -> setups/
# --------------------------------------------------------------------------------------------

def offer_when(w, where: str):
    """v1 offer / step `when` {rules, packs, facts, exists, exists_any, absent, roles, lacks,
    services, after} -> (Condition, after)."""
    parts, after = [], None
    for k, v in w.items():
        if k == "rules":
            parts.append(cm(("rules", flow(CS(v)))))
        elif k == "packs":
            parts.append(cm(("packs", flow(CS(v)))))
        elif k == "facts":
            parts.append(cm(("facts", flow(CM(v)))))
        elif k == "roles":
            parts.append(cm(("roles", flow(CS(v)))))
        elif k == "exists":
            for f in v:
                parts.append(cm(("files", flow(CS([f])))))
        elif k == "exists_any":
            parts.append(cm(("files", flow(CS(v)))))
        elif k == "absent":
            parts.append(cm(("not", cm(("files", flow(CS(v)))))))
        elif k == "lacks":
            for a in dep_atoms(v, where):
                parts.append(cm(("not", a)))
        elif k == "after":
            after = flow(CS(v))
        elif k == "pins":
            at = cm(("manager", v["name"]))
            if v.get("version"):
                at["version"] = v["version"]
            parts.append(cm(("pin", flow(at))))
        elif k == "services":
            log("model", where, "when.services: the compose-services setup action decides (setup-service dropped, R49)")
        else:
            log("unmapped", where, f"offer when.{k}")
    # several `files` atoms cannot share one mapping: combine as `all`
    return (combine(parts, "all") if parts else None), after


def conv_step(st, where: str, setup_dir: Path):
    a = CM()
    if "id" in st:
        a["id"] = st["id"]
    if "when" in st:
        w, after = offer_when(st["when"], where)
        if w is not None:
            a["when"] = w
        if after is not None:
            a["after"] = after
    key = None
    if "toml" in st:
        a["toml"] = st["toml"]
        key = "toml"
    elif "run" in st:
        argv = list(st["run"])
        # `[uv, lock, --quiet]` is uv's `lock` operation
        a["operation"] = flow(cm(("tool", argv[0]), ("op", argv[1])))
        key = "run"
    elif "tool" in st:
        tl = st["tool"]
        op = cm(("tool", tl["name"]), ("op", tl["op"]))
        if "creates" in tl:
            op["creates"] = tl["creates"]
        a["operation"] = flow(op)
        for k in ("shown", "check", "error_lines"):
            if k in tl:
                log("dropped", where, f"tool step {k}: {tl[k]}")
        key = "tool"
    elif "add" in st:
        ad = st["add"]
        pk = ad.get("packages") or []
        if "services" in ad:
            a["extension"] = cm(("name", "compose-services"), ("value", cm(*[(k, v) for k, v in ad.items() if k != "with"])))
        elif len(pk) == 1 and isinstance(pk[0], dict) and pk[0]["name"] in ADD_TOOL:
            a["add"] = flow(cm(("tool", ADD_TOOL[pk[0]["name"]])))
        else:
            pkgs = CS()
            for p in pk:
                if isinstance(p, dict):
                    v = re.sub(r"^[^<>=~^]*?(@(?=[<>=~^])|(?=[<>=~^]))", "", str(p.get("spec", "")))
                    pkgs.append(flow(cm(("name", p["name"]), ("version", DQ(v)))))
                else:
                    pkgs.append(flow(cm(("name", p))))
            a["add"] = cm(("packages", pkgs))
        if "with" in ad:
            log("model", where, "add.with: the unit's package manager's `add-dev` operation adds (05.82)")
        key = "add"
    elif "lines" in st:
        ln = st["lines"]
        if "per" in ln:
            # R71: `per: {role, file: [templates]}` (05.93): the first template naming an existing
            # file, else the last; one action per v1 group, each with its own `unless` (05 Formats),
            # v1's `skip` (a file excluding everything is left alone) an `unless` of each
            per = ln["per"]
            files = CS([*per.get("first", []), per["otherwise"]] if "otherwise" in per else list(per.get("first", [])))
            groups = []
            for g in ln["groups"]:
                ig = CM()
                ig["per"] = flow(cm(("role", per["role"]), ("file", flow(copy.deepcopy(files)))))
                if "header" in ln:
                    ig["header"] = ln["header"]
                ig["patterns"] = flow(CS(list(g["add"])))
                unl = [str(x) for x in ([ln["skip"]] if "skip" in ln else []) + ([g["unless"]] if g.get("unless") else [])]
                if unl:
                    ig["unless"] = flow(CS(unl))
                groups.append(ig)
            COUNT["ignore.per with file (R71)"] += 1
            if len(groups) > 1:
                COUNT["ignore actions split per v1 group"] += len(groups) - 1
            a["ignore"] = groups[0]
            a["__more_ignores"] = groups[1:]
        elif str(ln["file"]).endswith((".yml", ".yaml")):
            import yaml as pyyaml
            kv = {}
            for g in ln["groups"]:
                for line in g["add"]:
                    kv.update(pyyaml.safe_load(line))
            (k, v), = kv.items()
            a["yaml"] = flow(cm(("file", ln["file"]), ("key", k), ("value", v)))
            COUNT["yaml top-level key (R71)"] += 1
        else:
            keys = CM()
            for g in ln["groups"]:
                for line in g["add"]:
                    k, _, v = line.partition("=")
                    keys[k] = v
            a["ini"] = flow(cm(("file", ln["file"]), ("section", ""), ("keys", keys)))
            COUNT["ini with section '' (key=value lines, 05 Formats)"] += 1
        key = "lines"
    elif "json" in st:
        js = st["json"]
        a["json"] = cm(("file", js["file"]), ("pointer", "/" + str(js["key"]).replace(".", "/")), ("value", to_cm(json.loads(js["value"]))))
        if js.get("unless"):
            cond = combine([cm(("key", flow(cm(("file", js["file"]), ("at", u))))) for u in js["unless"]], "any")
            a["when"] = cm(("all", CS([a["when"], cm(("not", cond))]))) if "when" in a else cm(("not", cond))
        key = "json"
    elif "yaml_items" in st:
        yi = st["yaml_items"]
        import yaml as pyyaml
        val = pyyaml.safe_load(yi["block"])
        a["yaml"] = cm(("file", yi["file"]), ("list", yi["list"]), ("key", yi["key"]), ("value", to_cm(val[yi["key"]])))
        key = "yaml_items"
    elif "delete" in st:
        a["delete"] = st["delete"]
        key = "delete"
    elif "settings" in st:
        a["extension"] = cm(("name", "settings"), ("value", st["settings"]))
        key = "settings"
    elif "test_runners" in st:
        a["extension"] = cm(("name", "test-runners"), ("value", st["test_runners"]))
        key = "test_runners"
    else:
        log("unmapped", where, f"offer step {sorted(st)}")
    what = st.get("what") or (st.get("settings") or st.get("test_runners") or {}).get("what") if isinstance(
        st.get("settings") or st.get("test_runners"), dict) else st.get("what")
    if what is None:
        if "add" in a and "tool" in a["add"]:
            what = f"add {a['add']['tool']} as a development dependency"
        elif "add" in a:
            what = "add " + ", ".join(str(p["name"]) for p in a["add"]["packages"]) + " as development dependencies"
        elif "extension" in a and a["extension"]["name"] == "compose-services":
            what = "add testcontainers, with the modules of the Compose services, as a development dependency"
        elif "delete" in a:
            what = f"delete {a['delete']}"
        elif "operation" in a:
            what = f"run {a['operation']['tool']}'s {a['operation']['op']}"
        else:
            what = st.get("done") or "set up"
        log("generated", where, f"action without `what`: '{what}'")
    if re.search(r"\{(?!files\})[a-z_]+\}", str(what)):
        if str(what) in WHAT_REWRITE:
            log("model", where, f"`what` '{what}' -> '{WHAT_REWRITE[str(what)]}' (05: only {{files}}; the extension's own texts keep theirs)")
            what = WHAT_REWRITE[str(what)]
        else:
            log("spec-gap", where, f"`what` uses placeholders beyond {{files}} (05): {what}")
    a["what"] = what
    for k in ("why", "failed"):
        if k in st:
            a[k] = st[k]
    for k in ("done", "added", "what_created"):
        if k in st:
            log("dropped", where, f"step {k}: {st[k]}")
    return a


ADD_TOOL = {"ruff": "ruff", "@biomejs/biome": "biome", "typescript": "tsc"}

# the `what` of each action a v1 `lines` step with several groups became, in group order
SPLIT_WHAT = {
    "packs/docker/setups/dockerignore/setup.yaml": [
        "exclude in {files} .env files (not the templates)",
        "exclude in {files} private keys, keystores and credential files",
    ],
}

# an action's `what` names only {files} (05); these v1 texts named the setup extension's own values
WHAT_REWRITE = {
    "set {settings} in {file}": "set pytest's plugins, strictness and warning filters in {files}",
    "add {added} to {file}": "make the test runners shuffle the tests and load the setup that refuses other hosts, in {files}",
}


def conv_offer(src: Path, pid: str, outdir: Path) -> None:
    d = load(src)
    name = src.stem
    sid = f"{pid}/{name}"
    where = f"packs/{pid}/setups/{name}/setup.yaml"
    sdir = outdir / "setups" / name
    s = CM()
    if d.ca.comment:
        s.ca.comment = d.ca.comment
    s["title"] = d["name"]
    if "order" in d:
        s["order"] = d["order"]
    if "when" in d:
        w, _ = offer_when(d["when"], where)
        if w is not None:
            s["when"] = w
    if "why" in d:
        s["why"] = d["why"]
    acts = CS()
    for st in d["steps"]:
        a = conv_step(st, where, sdir)
        more = a.pop("__more_ignores", [])
        acts.append(a)
        whats = SPLIT_WHAT.get(where)
        if more and whats:
            a["what"] = whats[0]
        for i, ig in enumerate(more, 1):
            b = CM()
            b["ignore"] = ig
            for k in ("when", "after", "what", "why", "failed"):
                if k in a:
                    b[k] = copy.deepcopy(a[k])
            if whats:
                b["what"] = whats[i]
            acts.append(b)
    s["actions"] = acts
    dump(s, sdir / "setup.yaml")
    COUNT["offers -> setups"] += 1


INIT_SETUPS = {
    # init template -> (pack, setup name, title, file, when)
    ("python", "ruff.toml"): ("python", "ruff-config", "ruff", "ruff.toml",
                              {"all": [{"rules": ["python/lint"]},
                                       {"not": {"any": [{"files": ["ruff.toml", ".ruff.toml"]},
                                                        {"key": {"file": "pyproject.toml", "at": "tool.ruff"}}]}}]}),
    ("typescript", "tsconfig.json"): ("typescript", "tsconfig", "TypeScript", "tsconfig.json",
                                      {"all": [{"rules": ["typescript/typecheck"]}, {"not": {"files": ["tsconfig.json"]}}]}),
    ("typescript", "biome.json"): ("typescript/biome", "biome-config", "Biome", "biome.json",
                                   {"all": [{"rules": ["typescript/biome/format-lint"]},
                                            {"not": {"files": ["biome.json", "biome.jsonc"]}}]}),
}


def conv_init(src: Path, pid: str) -> None:
    pack, name, title, file, when = INIT_SETUPS[(pid, src.name)]
    sdir = NEW / pack / "setups" / name
    sdir.mkdir(parents=True, exist_ok=True)
    shutil.copy(src, sdir / src.name)
    s = CM()
    s["title"] = title
    s["order"] = 5
    s["when"] = to_cm(when)
    s["actions"] = CS([cm(("template", flow(cm(("file", file), ("template", src.name)))),
                          ("what", f"create {file} with Forge's starting settings"))])
    dump(s, sdir / "setup.yaml")
    COUNT["init/ -> setups (template)"] += 1
    log("model", f"packs/{pack}/setups/{name}/setup.yaml", f"init/{src.name} (forge init) -> a setup with a template action")


# --------------------------------------------------------------------------------------------
# Model changes: D3 placement, merged per-runner rules
# --------------------------------------------------------------------------------------------

# A tool's file is in the pack of that tool (D3, 02.32); its command models go with it.
MOVES = [
    ("python/tools/uv.yaml", "python/uv/tools/uv.yaml"),
    ("python/commands/uv.yaml", "python/uv/commands/uv.yaml"),
    ("docker/compose/tools/docker.yaml", "docker/tools/docker.yaml"),
    ("docker/compose/commands/docker.yaml", "docker/commands/docker.yaml"),
    ("typescript/tools/node.yaml", "typescript/node/tools/node.yaml"),
    ("typescript/commands/node.yaml", "typescript/node/commands/node.yaml"),
    # Biome as ESLint, oxlint and Prettier are: a pack of its own holding its tool, the rules
    # that run it and its setups (typescript/biome, active wherever typescript is: no `when`)
    ("typescript/tools/biome.yaml", "typescript/biome/tools/biome.yaml"),
    ("typescript/rules/format-lint.yaml", "typescript/biome/rules/format-lint.yaml"),
    ("typescript/rules/no-unused-suppressions.yaml", "typescript/biome/rules/no-unused-suppressions.yaml"),
    ("typescript/setups/install-biome", "typescript/biome/setups/install"),
    # the Testcontainers setups need the compose-services setup action of docker/compose (02.44)
    ("python/setups/testcontainers", "docker/compose/setups/python-testcontainers"),
    ("typescript/setups/testcontainers", "docker/compose/setups/typescript-testcontainers"),
]

# rule/setup ids that moved, rewritten wherever they are named
ID_RENAMES = {
    "typescript/format-lint": "typescript/biome/format-lint",
    "typescript/no-unused-suppressions": "typescript/biome/no-unused-suppressions",
    "typescript/install-biome": "typescript/biome/install",
    "python/testcontainers": "docker/compose/python-testcontainers",
    "typescript/testcontainers": "docker/compose/typescript-testcontainers",
}

NEW_PACKS = {
    "typescript/biome": "Biome, the project's formatter and linter for TypeScript and JavaScript: its tool, the rules that run it and its setups.",
}

RUNNERS = {
    "python/pytest": "python", "typescript/vitest": "typescript", "typescript/jest": "typescript",
    "typescript/bun": "typescript", "typescript/playwright": "typescript", "typescript/node-test": "typescript",
}


def apply_moves() -> None:
    for pid, desc in NEW_PACKS.items():
        p = NEW / pid / "pack.yaml"
        dump(cm(("description", desc)), p)
        COUNT["packs created (D3)"] += 1
    for a, b in MOVES:
        src, dst = NEW / a, NEW / b
        if not src.exists():
            log("manual-check", a, "move source missing")
            continue
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(src), str(dst))
        COUNT["files moved (D3 placement)"] += 1
    for p in NEW.rglob("*.yaml"):
        t = p.read_text()
        n = t
        for a, b in ID_RENAMES.items():
            n = re.sub(r"(?<![\w/-])" + re.escape(a) + r"(?![\w/-])", b, n)
        if n != t:
            p.write_text(n)
            COUNT["files with moved ids rewritten"] += 1


def merge_rules(name: str, members: list[str], into: str, kind: str, description: str | None = None,
                review: str | None = None) -> None:
    """Merge one rule (or policy) duplicated per test runner into one item of `into`, active
    where one of the runner packs is (`when: {packs: […]}`), its tests the union."""
    loaded = []
    for pid in members:
        p = NEW / pid / kind / f"{name}.yaml"
        if p.exists():
            loaded.append((pid, load(p), p))
    if not loaded:
        return
    base = loaded[0][1]
    out = CM()
    out["description"] = description or base["description"]
    if review or "review" in base:
        out["review"] = review or base["review"]
    out["when"] = cm(("packs", flow(CS([pid for pid, _, _ in loaded]))))
    if kind == "rules":
        pos, neg = [], []
        langs = {str((d.get("scope") or {}).get("language")) for _, d, _ in loaded}
        for _, d, _ in loaded:
            fs = [str(f) for f in (d.get("scope") or {}).get("files") or []]
            lang = (d.get("scope") or {}).get("language")
            if len(langs) > 1 and lang and not any(not f.startswith("!") for f in fs):
                # the member's scope was its language's files: say them, since the merge has no language
                fs = ["**/" + g for g in LANG_FILES[str(lang)]] + fs
            for f in fs:
                (neg if f.startswith("!") else pos).append(f)
        sc = CM()
        if len(langs) == 1 and None not in langs and "None" not in langs:
            sc["language"] = langs.pop()
        files = list(dict.fromkeys(pos)) + [n for n in dict.fromkeys(neg) if n[1:] not in pos]
        if files:
            sc["files"] = flow(CS(files))
        if sc:
            out["scope"] = sc
        for k in ("severity", "hint", "accept_hint"):
            if k in base:
                out[k] = base[k]
        out["enforce"] = base["enforce"]
    else:
        guards = CS()
        for _, d, _ in loaded:
            for g in d.get("guards") or []:
                guards.append(g)
        out["guards"] = guards
    tests = CM()
    for key in ("match", "no_match"):
        cases = CS()
        for _, d, _ in loaded:
            for c in (d.get("tests") or {}).get(key) or []:
                cases.append(c)
        if cases:
            tests[key] = cases
    deps = CS()
    for _, d, _ in loaded:
        for c in (d.get("tests") or {}).get("deps") or []:
            if plain(c) not in plain(deps):
                deps.append(c)
    if deps:
        tests["deps"] = deps
    out["tests"] = tests
    dst = NEW / into / kind / f"{name}.yaml"
    for _, _, p in loaded:
        p.unlink()
    dump(out, dst)
    COUNT[f"{kind} merged (per-runner duplicates)"] += len(loaded)
    COUNT[f"{kind} from merges"] += 1
    for pid, _, _ in loaded:
        ID_RENAMES_MERGED[f"{pid}/{name}"] = f"{into}/{name}"


ID_RENAMES_MERGED: dict[str, str] = {}
LANG_FILES = {"typescript": ["*.ts", "*.tsx", "*.mts", "*.cts", "*.js", "*.jsx", "*.mjs", "*.cjs"], "python": ["*.py"]}

MERGES = [
    # (name, runner packs, host pack, kind, description, review)
    ("no-test-edits", list(RUNNERS), "code", "rules",
     "Changing a test that existed at the start of the turn (anything in it, formatting aside, input data, parameter "
     "tables and control flow included), or removing it, needs approval; adding tests is fine. Edits ask when made, "
     "unapproved changes are blocked at Stop. Changed test support code (fakes, mocks, fixtures, helpers, conftest.py, "
     "test utils) is reported once.", None),
    ("untested-change", ["python/pytest", "typescript/jest", "typescript/node-test", "typescript/vitest"], "code",
     "rules", None, None),
    ("snapshot-stale", ["typescript/jest", "typescript/vitest"], "typescript", "rules", None, None),
    ("no-snapshot-update", ["typescript/bun", "typescript/jest", "typescript/node-test", "typescript/playwright",
                            "typescript/vitest"], "typescript", "policies",
     "Snapshots are not rewritten to make a test pass (no update flag on the test command): a changed snapshot is "
     "reviewed and updated on purpose.", None),
    ("no-pass-with-no-tests", ["typescript/bun", "typescript/jest", "typescript/playwright", "typescript/vitest"],
     "typescript", "policies", None, None),
]

NOT_MERGED = ["no-new-skip", "no-mock-increase", "no-fewer-expects", "no-conditional-expect", "no-tautological-expect"]


# Setups' `add: {packages}` actions run the unit's package manager's `add-dev` operation (05.82);
# v1 had a hard-coded per-manager command line for it. Added to every range of each manager.
ADD_DEV = {
    "python/uv/tools/uv.yaml": ["add", "--dev"],
    "typescript/npm/tools/npm.yaml": ["install", "--save-dev"],
    "typescript/pnpm/tools/pnpm.yaml": ["add", "--save-dev"],
    "typescript/yarn/tools/yarn.yaml": ["add", "--dev"],
    "typescript/bun/tools/bun.yaml": ["add", "--dev"],
}


def add_dev_ops() -> None:
    for rel, argv in ADD_DEV.items():
        p = NEW / rel
        d = load(p)
        for r in d["versions"]["ranges"]:
            r["ops"]["add-dev"] = flow(CS(argv))
        d["operations"]["add-dev"] = flow(cm(("rest", True)))
        dump(d, p)
        COUNT["add-dev operations added"] += 1
        log("model", f"packs/{rel}", f"add-dev operation {argv} added to every range (05.82; versions unverified)")


# --------------------------------------------------------------------------------------------
# Driver
# --------------------------------------------------------------------------------------------

def apply_resolutions() -> None:
    """R0 resolutions 63–73 on files the converters above do not own."""
    # R67: a data table is a map; its record's key is `{key}`, a null field `{present: false}`
    for rel in ("ai-models/rules/model-ids.yaml", "ai-models/rules/deprecated-model-ids.yaml"):
        p = NEW / rel
        d = load(p)
        for e in d["enforce"]:
            for pat in (e.get("grep") or {}).get("patterns") or []:
                for f, v in list((pat.get("rows") or {}).items()):
                    if v == "-":
                        pat["rows"][f] = flow(cm(("present", False)))
                    elif v == "!-":
                        pat["rows"][f] = flow(cm(("present", True)))
                for k in ("pattern", "says"):
                    if k in pat:
                        pat[k] = type(pat[k])(str(pat[k]).replace("{id}", "{key}")) if not isinstance(pat[k], str) else pat[k].replace("{id}", "{key}")
        dump(d, p)
        COUNT["table rules: rows `-` -> {present} and {id} -> {key} (R67)"] += 1
    # R72: the engine data `lock` is `locks`
    for p in NEW.rglob("*.yaml"):
        t = p.read_text()
        n = t.replace("{lock[", "{locks[")
        if n != t:
            p.write_text(n)
            COUNT["{lock[…]} -> {locks[…]} (R72)"] += 1
    # R68: related data has no `turn` (04.129 maps by `named` and `related`)
    p = NEW / "python/pytest/data/related.yaml"
    d = load(p)
    for entry in d["pytest"]:
        if entry.pop("turn", None) is not None:
            log("dropped", "packs/python/pytest/data/related.yaml", "`turn: true` (at Stop, the turn's reverted edits of the entry's files count too): 04.129 has no such mapping")
    if d.ca.comment:
        d.ca.comment = None
    # R110: the data `pytest` (its file name) holds the `related` key 04.129 reads
    p.unlink()
    p = p.with_name("pytest.yaml")
    dump(cm(related=d["pytest"]), p)
    p.write_text("# The test files pytest runs for a change (`files_via: {data: pytest}`, 04.129): a changed file\n"
                 "# takes the first entry whose `named` its file name matches; `related` are path templates\n"
                 "# ({file}, {dir}, {name}, {stem}; a glob lists the project's files it matches). A project's\n"
                 "# .forge/data/pytest.yaml replaces a key (02.31).\n" + p.read_text())
    # R68: jest's and vitest's `test-changed` select their own files (`files_via: tool`)
    for tool, rel in (("jest", "typescript/jest"), ("vitest", "typescript/vitest"), ("pytest", "python/pytest")):
        tp = NEW / rel / "tools" / f"{tool}.yaml"
        t = load(tp)
        t["operations"]["test-changed"]["selects_files"] = True
        dump(t, tp)
        COUNT["operations declared selects_files (R68)"] += 1
    for p in NEW.rglob("rules/*.yaml"):
        d = load(p)
        changed = False
        for e in d.get("enforce") or []:
            r = e.get("run") if isinstance(e, dict) else None
            fa = (r or {}).get("files")
            if isinstance(fa, dict) and fa.get("op") == "test-changed" and fa.get("tool") in ("jest", "vitest"):
                r["files_via"] = "tool"
                changed = True
        if changed:
            dump(d, p)
            COUNT["files_via: tool (R68)"] += 1


POSIX_CLASS = re.compile(r"\[:[a-z]+:\]")
POSIX_NAMES = {"space": "\\s", "alnum": "A-Za-z0-9", "alpha": "A-Za-z", "digit": "0-9", "upper": "A-Z",
               "lower": "a-z", "xdigit": "0-9A-Fa-f"}
# the marker fields some v1 files wrote `false` (R78: a marker is only ever `true`)
FALSE_MARKERS = {"ignored", "touched", "all"}


def rust_regex(rx: str) -> str:
    """R77: a POSIX bracket expression rewritten in Rust `regex` syntax: `[[:space:]]` -> `\\s`,
    `[^[:space:]]` -> `\\S`, a class inside brackets by its ranges or `\\s` (`[:alnum:]` ->
    `A-Za-z0-9`), and a literal `[` (anywhere in a class) or `]` (first in a class) escaped. Backslash escapes keep their Rust meaning."""
    out, i, n = [], 0, len(rx)
    while i < n:
        c = rx[i]
        if c == "\\" and i + 1 < n:
            out.append(rx[i:i + 2])
            i += 2
            continue
        if c != "[":
            out.append(c)
            i += 1
            continue
        j, neg = i + 1, False
        if j < n and rx[j] == "^":
            neg, j = True, j + 1
        items, first = [], True
        while j < n and (first or rx[j] != "]"):
            m = POSIX_CLASS.match(rx, j)
            if m:
                items.append(POSIX_NAMES.get(m.group()[2:-2], m.group()))
                j = m.end()
            elif rx[j] == "\\" and j + 1 < n:
                items.append(rx[j:j + 2])
                j += 2
            elif rx[j] in "[]":
                items.append("\\" + rx[j])
                j += 1
            else:
                items.append(rx[j])
                j += 1
            first = False
        if items == ["\\s"]:
            out.append("\\S" if neg else "\\s")
        else:
            out.append("[" + ("^" if neg else "") + "".join(items) + "]")
        i = j + 1
    return "".join(out)


def posix_to_rust(x, under_shell: bool = False):
    """Every regex string holding a POSIX class, outside shell scripts (run by `sh`, whose greps
    stay POSIX), rewritten with rust_regex. Returns whether anything changed."""
    changed = False
    items = x.items() if isinstance(x, dict) else enumerate(x) if isinstance(x, list) else ()
    for k, v in list(items):
        if isinstance(v, str):
            if not under_shell and k != "shell" and POSIX_CLASS.search(v):
                new = rust_regex(v)
                if new != v:
                    x[k] = type(v)(new) if type(v) is not str else new
                    changed = True
        else:
            changed |= posix_to_rust(v, under_shell or k == "shell")
    return changed


def drop_false_markers(x) -> bool:
    changed = False
    if isinstance(x, dict):
        for k in list(x.keys()):
            if k in FALSE_MARKERS and x[k] is False:
                del x[k]
                changed = True
            else:
                changed |= drop_false_markers(x[k])
    elif isinstance(x, list):
        for v in x:
            changed |= drop_false_markers(v)
    return changed


def apply_r2_resolutions() -> None:
    """R0 resolutions 75–80 (from forge-packs, R2) and the shapes the loader refuses."""
    for p in sorted(NEW.rglob("*.yaml")):
        if "[:" not in p.read_text() and ": false" not in p.read_text():
            continue
        d = load(p)
        rel = str(p.relative_to(REPO))
        changed = False
        if posix_to_rust(d):
            COUNT["POSIX classes -> Rust regex syntax (R77)"] += 1
            changed = True
        if drop_false_markers(d):
            COUNT["`false` markers dropped (R78)"] += 1
            log("rewritten", rel, "a marker written `false` is dropped (R78: absent means not marked)")
            changed = True
        if changed:
            dump(d, p)
    # R67/R80: a grep `unless` compares with the record's key when it names no `field`; v1's
    # `column: id` named the TSV column that is now the key
    for p in NEW.rglob("rules/*.yaml"):
        if "column: id" not in p.read_text():
            continue
        d = load(p)
        for e in d.get("enforce") or []:
            for pat in (e.get("grep") or {}).get("patterns") or []:
                u = pat.get("unless")
                if isinstance(u, dict) and u.get("column") == "id":
                    del u["column"]
                    COUNT["grep unless `column: id` -> the record's key (R67)"] += 1
        dump(d, p)
    # R76: a pack id and an item id are never one string. The rules of a language pack holding the
    # codes Forge switches on in a tool (`typescript/eslint`) meet the tool's own pack: `<tool>-checks`
    packs = {str(p.parent.relative_to(NEW)) for p in NEW.rglob("pack.yaml")}
    for p in sorted(NEW.rglob("rules/*.yaml")):
        rid = f"{p.parent.parent.relative_to(NEW)}/{p.stem}"
        if rid in packs:
            dst = p.with_name(f"{p.stem}-checks.yaml")
            p.rename(dst)
            log("renamed", f"packs/{p.relative_to(NEW)}",
                f"rule {rid} -> {rid}-checks: {rid} is also a pack id (R76)")
            COUNT["rules renamed off a pack id (R76)"] += 1
    # 06's `fails_on` takes `machine` (an error that is the machine's, not the change's)
    p = NEW / "supply-chain/tools/osv-scanner.yaml"
    d = load(p)
    if d["read"]["scan"].get("fails_on") == "environment":
        d["read"]["scan"]["fails_on"] = "machine"
        dump(d, p)
        COUNT["fails_on: environment -> machine"] += 1
    # 03's Tool run has no per-runtime launch: `node_run` is dropped (06.21 has no format yet)
    p = NEW / "typescript/bun/ecosystem.yaml"
    d = load(p)
    for tr in d.get("tool_runs") or []:
        if tr.pop("node_run", None) is not None:
            log("dropped", "packs/typescript/bun/ecosystem.yaml",
                "tool_runs `node_run: [bun, run, {tool}]` (a tool whose source.runtime is node runs without --bun, "
                "06.21): 03's Tool run has no field for a runtime's launch")
    dump(d, p)
    t = p.read_text()
    t = re.sub(r"\n *# node_run:[^\n]*", "", t)
    p.write_text(t)


def apply_guard_resolutions() -> None:
    """R0 resolutions 89–96 (from forge-guard, R2): what the guard knew by name is command-model data."""
    # R89: nested commands and interpreters are the models' (`nested`, `interprets`), not engine literals
    cmds = NEW / "code" / "commands"
    dump(cm(nested=flow(cm(after=["-exec", "-execdir", "-ok", "-okdir"], until=[";", "+"]))), cmds / "find.yaml")
    (cmds / "find.yaml").write_text("# `find . -exec rm {} ;`: the words after -exec up to ; or + run (04.99)\n"
                                    + (cmds / "find.yaml").read_text())
    dump(cm(interprets="argument"), cmds / "eval.yaml")
    (cmds / "eval.yaml").write_text("# the shell's eval: its arguments run as a command line in this shell (04.99)\n"
                                    + (cmds / "eval.yaml").read_text())
    COUNT["command models for find -exec and eval (R89)"] += 2
    for p in sorted(NEW.rglob("commands/*.yaml")):
        d = load(p)
        if "shell" in d and "interprets" not in d:
            d["interprets"] = "stdin"
            dump(d, p)
            COUNT["shells interpret stdin (R89)"] += 1


def apply_extension_resolutions() -> None:
    """R0 resolution 106 (from forge-extensions, R3): pack code runs a tool through its operations and readers,
    never with an argv or output parsing of its own; what the v1 extensions knew of a tool is its tool file's."""
    def patch(rel: str, fn) -> None:
        p = NEW / rel
        d = load(p)
        fn(d)
        dump(d, p)
        COUNT["tool files given what pack code knew (R106)"] += 1

    def env(values):
        def f(d):
            d["env"] = cm(*values.items())
        return f

    # tflint's rulesets are plugin processes reached through a Unix socket under TMPDIR, whose path macOS caps
    # at 104 bytes
    patch("terraform/tools/tflint.yaml", env({"TMPDIR": "/tmp"}))
    # rich wraps import-linter's report at 80 columns when it is not a terminal: one chain, one line
    patch("python/import-linter/tools/lint-imports.yaml", env({"COLUMNS": "10000"}))

    def helm(d):
        d["read"] = cm(lint=cm(
            ("exit", flow(cm(ok=[0], found=[1]))),
            ("skips", [cm(pattern="chart directory is missing these dependencies",
                          says="{dir}: its dependencies are not built (helm dependency build {dir})")]),
            ("lines", [cm(pattern=r"^(?P<message>\[(ERROR|WARNING)\].*)$", says="helm lint: {message}"),
                       cm(pattern=r"^(?P<message>Error(?!: [0-9]+ chart\(s\) linted).*)$",
                          says="helm lint: {message}")]),
        ))
    patch("kubernetes/helm/tools/helm.yaml", helm)

    def kubeconform(d):
        # the documents that are not valid, each with its status; the check tells a removed apiVersion from a
        # custom resource without a schema
        d["read"] = cm(validate=cm(
            ("exit", flow(cm(ok=[0], found=[1]))),
            ("format", "json"),
            ("json", cm(items="resources[]", fields=flow(cm(kind="kind", name="name", version="version",
                                                            status="status", message="msg")))),
        ))
    patch("kubernetes/tools/kubeconform.yaml", kubeconform)

    def condor(d):
        # an array of {code, confidence, end_line, kind, line, message, name, path, size}; exit 1 (a path that
        # does not exist, or only files that do not parse) could not scan
        d["read"] = cm(**{"dead-code": cm(
            ("exit", flow(cm(ok=[0], found=[3]))),
            ("format", "json"),
            ("json", cm(items="[]", fields=flow(cm(path="path", line="line", kind="kind", name="name",
                                                   message="message")))),
        )})
    patch("python/tools/condor.yaml", condor)


def migrate() -> None:
    if NEW.exists():
        shutil.rmtree(NEW)
    NEW.mkdir()
    index_old()
    # pass 1: rules (which operations take files is read from them)
    for pid in PACK_IDS:
        src = OLD / pid
        for f in sorted((src / "rules").glob("*.yaml")):
            conv_rule(f, pid, NEW / pid)
    # pass 2: everything else
    for pid in PACK_IDS:
        src = OLD / pid
        out = NEW / pid
        eco = src / "ecosystem.yaml"
        conv_pack(src / "pack.yaml", out / "pack.yaml", pid, eco_code_entries(eco) if eco.exists() else [])
        for f in sorted((src / "capabilities").glob("*.yaml")):
            conv_capability(f, pid, out)
        for f in sorted((src / "roles").glob("*.yaml")):
            conv_role(f, pid, out)
        for f in sorted((src / "adapters").glob("*.yaml")):
            conv_adapter(f, pid, out)
        for f in sorted((src / "builtins").glob("*.yaml")):
            conv_data(f, pid, out)
        for f in sorted((src / "offers").glob("*")):
            if f.suffix == ".yaml":
                conv_offer(f, pid, out)
        for f in sorted((src / "offers").glob("*")):
            if f.suffix != ".yaml":
                # templates of the test-runner setup action
                dst = out / "setups" / "test-runner" / f.name
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(f, dst)
                COUNT["setup templates"] += 1
        for f in sorted((src / "init").glob("*")):
            conv_init(f, pid)
        langs = sorted((src / "languages").glob("*.yaml"))
        imp = src / "import-names.yaml"
        if eco.exists() or langs:
            conv_ecosystem(eco if eco.exists() else None, pid, out / "ecosystem.yaml", langs,
                           load(imp) if imp.exists() else None)
        if (src / "models.tsv").exists():
            conv_models_tsv(src / "models.tsv", out)
        if (src / "test-blocks.yaml").exists():
            conv_test_blocks(src / "test-blocks.yaml", "python" if pid.startswith("python") else "typescript", out)
        known = {"pack.yaml", "ecosystem.yaml", "rules", "capabilities", "roles", "adapters", "builtins", "offers",
                 "init", "languages", "import-names.yaml", "models.tsv", "test-blocks.yaml"}
        for f in src.iterdir():
            if f.name not in known and not (f / "pack.yaml").exists():
                log("unmapped", f"packs/{pid}/{f.name}", "unknown pack file")
    # model changes
    shell_rules.apply(NEW, load, dump, Y, LOG, COUNT, SHELL_PENDING)
    apply_moves()
    add_dev_ops()
    for name, members, into, kind, desc, review in MERGES:
        merge_rules(name, members, into, kind, desc, review)
    for name in NOT_MERGED:
        log("not-merged", name, "runner-specific ast-grep patterns and scopes (04.29: one ast-grep enforcement per rule)")
    for p in NEW.rglob("*.yaml"):
        t = p.read_text()
        n = t
        for a, b in ID_RENAMES_MERGED.items():
            n = re.sub(r"(?<![\w/-])" + re.escape(a) + r"(?![\w/-])", b, n)
        if n != t:
            p.write_text(n)
    apply_resolutions()
    apply_r2_resolutions()
    apply_guard_resolutions()
    apply_extension_resolutions()
    apply_apply_resolutions()
    apply_pack_test_resolutions()
    apply_serve_runtime()
    apply_role_composition()
    apply_pin_resolutions()
    apply_write_deps()
    apply_round2_pack_fixes()
    apply_round3_pack_fixes()
    overlay()
    apply_added_tests()
    apply_text_case_paths()
    apply_round5_tool_fixes()
    apply_round5_finding_fixes()
    apply_round6_fixes()
    apply_round7_fixes()
    apply_case_deps()
    write_log()


# R166 (04.82 over 02.60): a rule without `tests` is refused at load unless all its enforcements are `tool`
# enforcements without `settings` or its `when` reads a machine fact. The bundled rules below had no v1 examples
# (old/packs has none for them): their cases are written here from each rule's own description, as fixtures (the
# path is the case's). `match` cases must be reported, `no_match` cases must not (04.84).
PKG = '{"name": "shop", "private": true}\n'
PKG_ZOD = '{"name": "shop", "private": true, "dependencies": {"zod": "4.1.12"}}\n'
NPM_LOCK = ('{\n  "name": "shop",\n  "lockfileVersion": 3,\n  "requires": true,\n  "packages": {\n    "": {\n'
            '      "name": "shop"\n    }\n  }\n}\n')
BUN_LOCK = '{\n  "lockfileVersion": 1,\n  "workspaces": {\n    "": {\n      "name": "shop",\n    },\n  },\n  "packages": {},\n}\n'
PNPM_LOCK = ("lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\n"
             "importers:\n\n  .: {}\n")
YARN_LOCK = ("# This file is generated by running \"yarn install\" inside your project.\n# Manual changes might be lost - "
             "proceed with caution!\n\n__metadata:\n  version: 8\n  cacheKey: 10c0\n\n\"shop@workspace:.\":\n  version: "
             "0.0.0-use.local\n  resolution: \"shop@workspace:.\"\n  languageName: unknown\n  linkType: soft\n")
PYPROJECT = '[project]\nname = "shop"\nversion = "0.1.0"\nrequires-python = ">=3.12"\ndependencies = []\n'
UV_LOCK = ('version = 1\nrevision = 3\nrequires-python = ">=3.12"\n\n[[package]]\nname = "shop"\nversion = "0.1.0"\n'
           'source = { virtual = "." }\n')


def fixture(files: dict, head: dict | None = None) -> dict:
    return {"head": head, "files": files} if head else {"files": files}


def stale_lock(lock: str, text: str, extra: dict | None = None) -> dict:
    """A JS lock-sync rule's cases: a dependency added to package.json leaves the committed lock stale (match);
    a change the lock does not depend on is not run (no_match)."""
    head = {"package.json": PKG, lock: text, **(extra or {})}
    return {"match": [fixture({"package.json": PKG_ZOD}, head)],
            "no_match": [fixture({"src/index.ts": "export const x = 1;\n"}, head)]}


ALEMBIC = {"alembic.ini": "[alembic]\nscript_location = migrations\n",
           "migrations/env.py": ("from alembic import context\n\ncontext.configure(url=\"postgresql://localhost/shop\", "
                                 "literal_binds=True)\nwith context.begin_transaction():\n    context.run_migrations()\n"),
           "migrations/script.py.mako": "${upgrades if upgrades else \"pass\"}\n"}


def revision(rev: str, down: str | None, body: str) -> str:
    return (f"import sqlalchemy as sa\nfrom alembic import op\n\nrevision = \"{rev}\"\n"
            f"down_revision = {repr(down) if down else None}\n\n\ndef upgrade():\n    {body}\n")


DJANGO = {"manage.py": ("import os\nimport sys\n\nif __name__ == \"__main__\":\n    os.environ.setdefault("
                        "\"DJANGO_SETTINGS_MODULE\", \"shop.settings\")\n    from django.core.management import "
                        "execute_from_command_line\n\n    execute_from_command_line(sys.argv)\n"),
          "shop/__init__.py": "",
          "shop/settings.py": ("SECRET_KEY = \"test\"\nINSTALLED_APPS = [\"orders\"]\nDATABASES = {\"default\": {\"ENGINE\": "
                               "\"django.db.backends.sqlite3\", \"NAME\": \"db.sqlite3\"}}\n"),
          "orders/__init__.py": "",
          "orders/migrations/__init__.py": ""}
MODEL = "from django.db import models\n\n\nclass Order(models.Model):\n    total = models.IntegerField()\n"
JS_FAIL = "test(\"sum\", () => {\n  expect(1 + 1).toBe(3);\n});\n"
JS_PASS = "test(\"sum\", () => {\n  expect(1 + 1).toBe(2);\n});\n"

ADDED_TESTS = {
    "git/large-files": {
        "match": [fixture({"assets/big.bin": "x" * 1048577 + "\n"})],
        "no_match": [fixture({"assets/small.bin": "x\n"})],
    },
    "python/django/makemigrations": {
        "match": [fixture({"orders/models.py": MODEL}, DJANGO)],
        "no_match": [fixture({"orders/models.py": "from django.db import models\n"}, DJANGO)],
        "deps": [{"ecosystem": "pypi", "name": "django", "version": "5.2.0"}],
    },
    "python/pytest/run": {
        "match": [fixture({"tests/test_total.py": "def test_total():\n    assert 1 + 1 == 3\n"})],
        "no_match": [fixture({"tests/test_total.py": "def test_total():\n    assert 1 + 1 == 2\n"})],
        "deps": [{"ecosystem": "pypi", "name": "pytest", "version": "8.4.0"}],
    },
    "python/ruff": {
        "match": [fixture({"src/calc.py": "def run(text):\n    return eval(text)\n"})],
        # annotated: the rule's ANN codes report an unannotated function (s06_111_a)
        "no_match": [fixture({"src/calc.py": "def run(a: int, b: int) -> int:\n    return a + b\n"})],
    },
    "python/sqlalchemy/alembic/migration-lint": {
        "match": [fixture({"migrations/versions/a1.py": revision("a1", None, "op.add_column(\"users\", sa.Column(\"age\", sa.Integer(), nullable=False))")}, ALEMBIC)],
        "no_match": [fixture({"migrations/versions/a1.py": revision("a1", None, "op.add_column(\"users\", sa.Column(\"age\", sa.Integer(), nullable=True))")}, ALEMBIC)],
        "deps": [{"ecosystem": "pypi", "name": "alembic", "version": "1.16.0"}],
    },
    "python/sqlalchemy/alembic/single-head": {
        "match": [fixture({"migrations/versions/b2.py": revision("b2", None, "pass")},
                          {**ALEMBIC, "migrations/versions/a1.py": revision("a1", None, "pass")})],
        "no_match": [fixture({"migrations/versions/b2.py": revision("b2", "a1", "pass")},
                             {**ALEMBIC, "migrations/versions/a1.py": revision("a1", None, "pass")})],
        "deps": [{"ecosystem": "pypi", "name": "alembic", "version": "1.16.0"}],
    },
    "python/uv/lock-sync": {
        "match": [fixture({"pyproject.toml": PYPROJECT.replace("dependencies = []", "dependencies = [\"httpx>=0.28\"]")},
                          {"pyproject.toml": PYPROJECT, "uv.lock": UV_LOCK})],
        "no_match": [fixture({"src/shop/__init__.py": "x = 1\n"}, {"pyproject.toml": PYPROJECT, "uv.lock": UV_LOCK})],
    },
    "typescript/angular/typecheck": {
        "match": [fixture({"src/app/app.component.ts": (
            "import { Component } from \"@angular/core\";\n\n@Component({ selector: \"app-root\", standalone: true, "
            "template: \"<p>{{ missing }}</p>\" })\nexport class AppComponent {}\n")},
            {"tsconfig.app.json": "{\"compilerOptions\": {\"strict\": true, \"experimentalDecorators\": true}, "
                                  "\"angularCompilerOptions\": {\"strictTemplates\": true}, \"files\": [\"src/app/app.component.ts\"]}\n"})],
        "no_match": [fixture({"src/app/app.component.ts": (
            "import { Component } from \"@angular/core\";\n\n@Component({ selector: \"app-root\", standalone: true, "
            "template: \"<p>{{ title }}</p>\" })\nexport class AppComponent {\n  title = \"shop\";\n}\n")},
            {"tsconfig.app.json": "{\"compilerOptions\": {\"strict\": true, \"experimentalDecorators\": true}, "
                                  "\"angularCompilerOptions\": {\"strictTemplates\": true}, \"files\": [\"src/app/app.component.ts\"]}\n"})],
        "deps": [{"ecosystem": "npm", "name": "@angular/compiler-cli", "version": "20.3.0"},
                 {"ecosystem": "npm", "name": "@angular/core", "version": "20.3.0"},
                 {"ecosystem": "npm", "name": "typescript", "version": "5.9.2"}],
    },
    "typescript/astro/check": {
        "match": [fixture({"src/pages/index.astro": "---\nconst n: number = \"x\";\n---\n<p>{n}</p>\n"})],
        "no_match": [fixture({"src/pages/index.astro": "---\nconst n: number = 1;\n---\n<p>{n}</p>\n"})],
        "deps": [{"ecosystem": "npm", "name": "astro", "version": "5.13.0"},
                 {"ecosystem": "npm", "name": "@astrojs/check", "version": "0.9.4"},
                 {"ecosystem": "npm", "name": "typescript", "version": "5.9.2"}],
    },
    "typescript/better-auth/schema-check": {
        "match": [fixture({"src/lib/auth.ts": (
            "import { betterAuth } from \"better-auth\";\nimport { prismaAdapter } from \"better-auth/adapters/prisma\";\n"
            "import { PrismaClient } from \"@prisma/client\";\n\nexport const auth = betterAuth({ database: "
            "prismaAdapter(new PrismaClient(), { provider: \"sqlite\" }) });\n"),
            "prisma/schema.prisma": "datasource db {\n  provider = \"sqlite\"\n  url = \"file:dev.db\"\n}\n"})],
        "no_match": [fixture({"src/index.ts": "export const x = 1;\n"})],
        "deps": [{"ecosystem": "npm", "name": "better-auth", "version": "1.7.6"},
                 {"ecosystem": "npm", "name": "@prisma/client", "version": "6.16.0"}],
    },
    "typescript/bun/lock-sync": stale_lock("bun.lock", BUN_LOCK),
    "typescript/bun/test": {
        "match": [fixture({"src/sum.test.ts": "import { expect, test } from \"bun:test\";\n\n" + JS_FAIL})],
        "no_match": [fixture({"src/sum.test.ts": "import { expect, test } from \"bun:test\";\n\n" + JS_PASS})],
    },
    "typescript/jest/run": {
        "match": [fixture({"src/sum.test.js": JS_FAIL}, {"package.json": "{\"name\": \"shop\", \"private\": true, \"scripts\": {\"test\": \"jest\"}}\n"})],
        "no_match": [fixture({"src/sum.test.js": JS_PASS}, {"package.json": "{\"name\": \"shop\", \"private\": true, \"scripts\": {\"test\": \"jest\"}}\n"})],
        "deps": [{"ecosystem": "npm", "name": "jest", "version": "30.0.0"}],
    },
    "typescript/nextjs/react/oxlint": {
        "match": [fixture({"app/page.tsx": "\"use client\";\n\nexport default async function Page() {\n  return <div />;\n}\n"})],
        "no_match": [fixture({"app/page.tsx": "\"use client\";\n\nexport default function Page() {\n  return <div />;\n}\n"})],
    },
    "typescript/nextjs/oxlint": {
        "match": [fixture({"app/logo.tsx": "export function Logo() {\n  return <img src=\"/logo.png\" alt=\"logo\" />;\n}\n"})],
        "no_match": [fixture({"app/logo.tsx": "export function Logo() {\n  return <span>logo</span>;\n}\n"})],
    },
    "typescript/npm/lock-sync": stale_lock("package-lock.json", NPM_LOCK),
    "typescript/playwright/run": {
        "match": [fixture({"e2e/sum.spec.ts": "import { expect, test } from \"@playwright/test\";\n\n" + JS_FAIL},
                          {"playwright.config.ts": "export default { testDir: \"e2e\" };\n"})],
        "no_match": [fixture({"e2e/sum.spec.ts": "import { expect, test } from \"@playwright/test\";\n\n" + JS_PASS},
                             {"playwright.config.ts": "export default { testDir: \"e2e\" };\n"})],
        "deps": [{"ecosystem": "npm", "name": "@playwright/test", "version": "1.55.0"}],
    },
    "typescript/pnpm/lock-sync": stale_lock("pnpm-lock.yaml", PNPM_LOCK),
    "typescript/prisma/validate": {
        "match": [fixture({"prisma/schema.prisma": "datasource db {\n  provider = \"sqlite\"\n  url = \"file:dev.db\"\n}\n\nmodel User {\n  id    Int    @id\n  posts Post[]\n}\n"})],
        "no_match": [fixture({"prisma/schema.prisma": "datasource db {\n  provider = \"sqlite\"\n  url = \"file:dev.db\"\n}\n\nmodel User {\n  id Int @id\n}\n"})],
        "deps": [{"ecosystem": "npm", "name": "prisma", "version": "6.16.0"}],
    },
    "typescript/react/biome": {
        "match": [fixture({"src/list.tsx": "export function List({ xs }: { xs: string[] }) {\n  return <ul>{xs.map((x, i) => <li key={i}>{x}</li>)}</ul>;\n}\n"})],
        "no_match": [fixture({"src/list.tsx": "export function List({ xs }: { xs: string[] }) {\n  return <ul>{xs.map((x) => <li key={x}>{x}</li>)}</ul>;\n}\n"})],
    },
    "typescript/react/oxlint": {
        "match": [fixture({"src/list.tsx": "export function List({ xs }: { xs: string[] }) {\n  return <ul>{xs.map((x, i) => <li key={i}>{x}</li>)}</ul>;\n}\n"})],
        "no_match": [fixture({"src/list.tsx": "export function List({ xs }: { xs: string[] }) {\n  return <ul>{xs.map((x) => <li key={x}>{x}</li>)}</ul>;\n}\n"})],
    },
    "typescript/biome-checks": {
        "match": [fixture({"src/log.ts": "export function log(x: string) {\n  console.log(x);\n}\n"})],
        "no_match": [fixture({"src/log.ts": "export function log(x: string) {\n  console.error(x);\n}\n"})],
    },
    "typescript/oxlint-checks": {
        "match": [fixture({"src/log.ts": "export function log(x: string) {\n  console.log(x);\n}\n"})],
        "no_match": [fixture({"src/log.ts": "export function log(x: string) {\n  console.error(x);\n}\n"})],
    },
    "typescript/tsc": {
        "match": [fixture({"src/first.ts": "export function first(xs: number[]): number {\n  return xs[0];\n}\n"},
                          {"tsconfig.json": "{\"include\": [\"src\"]}\n"})],
        "no_match": [fixture({"src/first.ts": "export function first(xs: number[]): number {\n  return xs[0] ?? 0;\n}\n"},
                             {"tsconfig.json": "{\"include\": [\"src\"]}\n"})],
    },
    "typescript/svelte/biome": {
        "match": [fixture({"src/App.svelte": "<script lang=\"ts\">\n  let n = 1;\n</script>\n\n{@debug n}\n<p>{n}</p>\n"})],
        "no_match": [fixture({"src/App.svelte": "<script lang=\"ts\">\n  let n = 1;\n</script>\n\n<p>{n}</p>\n"})],
    },
    "typescript/t3-env/biome": {
        "match": [fixture({"src/db.ts": "export const url = process.env.DATABASE_URL;\n"})],
        "no_match": [fixture({"src/env.ts": "export const url = process.env.DATABASE_URL;\n"})],
    },
    "typescript/t3-env/oxlint": {
        "match": [fixture({"src/db.ts": "export const url = process.env.DATABASE_URL;\n"})],
        "no_match": [fixture({"src/env.ts": "export const url = process.env.DATABASE_URL;\n"})],
    },
    "typescript/vitest/run": {
        "match": [fixture({"src/sum.test.ts": "import { expect, test } from \"vitest\";\n\n" + JS_FAIL})],
        "no_match": [fixture({"src/sum.test.ts": "import { expect, test } from \"vitest\";\n\n" + JS_PASS})],
        "deps": [{"ecosystem": "npm", "name": "vitest", "version": "3.2.4"}],
    },
    "typescript/vue/biome": {
        "match": [fixture({"src/List.vue": "<script setup lang=\"ts\">\nconst xs = [1, 2];\n</script>\n\n<template>\n  <ul><li v-for=\"x in xs\">{{ x }}</li></ul>\n</template>\n"})],
        "no_match": [fixture({"src/List.vue": "<script setup lang=\"ts\">\nconst xs = [1, 2];\n</script>\n\n<template>\n  <ul><li v-for=\"x in xs\" :key=\"x\">{{ x }}</li></ul>\n</template>\n"})],
    },
    "typescript/yarn/lock-sync": stale_lock("yarn.lock", YARN_LOCK, {".yarnrc.yml": "nodeLinker: node-modules\n"}),
}

# R166: a policy has tests unless it is made only of sandbox entries (04.125); these had no v1 examples. A behaviour
# case is a call list; `match` means the behaviour decides its last call (04.126).
ADDED_POLICY_TESTS = {
    "code/use-serena": {
        # the call that brings `search` to its limit (3) is decided (04.119; v1 06-rules the same); a 4th is quiet
        "match": [[{"tool": "Grep", "input": {"pattern": "def total"}}] * 3],
        "no_match": [[{"command": "ls"}]],
    },
}


def apply_added_tests() -> None:
    """R166: the rules and policies listed above (hand-written overlay files included) get their cases."""
    def add(kind: str, table: dict) -> None:
        for rid, cases in table.items():
            pack, name = rid.rsplit("/", 1)
            p = NEW / pack / kind / f"{name}.yaml"
            if not p.exists():
                log("manual-check", f"packs/{pack}/{kind}/{name}.yaml", "R166 cases: no such file")
                continue
            d = load(p)
            tests = d.get("tests")
            if tests is None:
                tests = d["tests"] = CM()
            for key in ("match", "no_match", "deps"):
                if key in cases and not tests.get(key):
                    tests[key] = to_cm(copy.deepcopy(cases[key]))
                elif key in cases and key == "no_match":
                    tests[key].extend(to_cm(copy.deepcopy(cases[key])))
            dump(d, p)
            COUNT[f"{kind} given cases (R166)"] += 1
    add("rules", ADDED_TESTS)
    add("policies", ADDED_POLICY_TESTS)


def apply_serve_runtime() -> None:
    """R176: a server facet names its runtime-state directories (`serve.mcp.runtime`, 10.33)."""
    for tool, dirs in {"code/tools/serena.yaml": [".serena/cache"]}.items():
        p = NEW / tool
        d = load(p)
        mcp = (d.get("serve") or {}).get("mcp")
        if mcp is None:
            log("manual-check", f"packs/{tool}", "R176: no serve.mcp")
            continue
        mcp["runtime"] = flow(CS(dirs))
        dump(d, p)
        COUNT["serve.mcp runtime (R176)"] += 1


def apply_role_composition() -> None:
    """03.44: roles compose only through `part_of`; a role pattern never names a role. v1's `@role` in a role's
    `files` becomes `part_of` on the named role; `!@role` takes the named role's patterns, negated."""
    roles = {p.stem: p for p in NEW.rglob("roles/*.yaml")}
    docs = {n: load(p) for n, p in roles.items()}
    touched = set()
    for name, d in docs.items():
        pats = list(d.get("files") or [])
        if not any(str(x).startswith(("@", "!@")) for x in pats):
            continue
        out = []
        for x in pats:
            x = str(x)
            if x.startswith("!@"):
                other = x[2:]
                out += ["!" + str(y) for y in (docs[other].get("files") or []) if not str(y).startswith("!")]
                log("manual-check", f"packs/{roles[name].relative_to(NEW)}", f"{x}: {other}'s patterns negated (03.44)")
            elif x.startswith("@"):
                other = x[1:]
                parts = docs[other].get("part_of")
                if parts is None:
                    docs[other]["part_of"] = flow(CS([name]))
                elif name not in parts:
                    parts.append(name)
                touched.add(other)
                log("manual-check", f"packs/{roles[other].relative_to(NEW)}", f"part_of {name} (was {name}'s {x}, 03.44)")
            else:
                out.append(x)
        d["files"] = flow(CS(out))
        touched.add(name)
        COUNT["role patterns naming a role -> part_of / negated patterns (03.44)"] += 1
    for n in sorted(touched):
        dump(docs[n], roles[n])


# The path a `no-decrease` rule's text case is written at, as the fixture's file: in the rule's scope.
RATCHET_CASE_PATHS = {
    "docker/dockerignore-ratchet": ".dockerignore",
    "python/pytest/no-fewer-asserts": "tests/test_example.py",
    "terraform/protection-ratchet": "main.tf",
    "typescript/bun/no-fewer-expects": "src/example.test.ts",
    "typescript/bun/test-setup-ratchet": "bunfig.toml",
    "typescript/jest/no-fewer-expects": "src/example.test.ts",
    "typescript/node-test/no-fewer-asserts": "src/example.test.ts",
    "typescript/no-network-setup": "test/no-network.ts",
    "typescript/playwright/no-fewer-expects": "e2e/example.spec.ts",
    "typescript/pulumi/protect-ratchet": "index.ts",
    "typescript/vitest/no-fewer-expects": "src/example.test.ts",
    "typescript/vitest/setup-ratchet": "vitest.config.ts",
}

# A `no-decrease` rule's jest setup cases: the first is package.json's `jest` key, the second jest.config.js.
RATCHET_CASE_PATHS_EACH = {"typescript/jest/setup-ratchet": ["package.json", "jest.config.js"]}


# Text cases of a rule whose scope holds files of several formats, written where their format belongs: (rule,
# a regex the text starts with, the fixture's path). A text left as a string is written at the scope's first file,
# whose facts would parse it (a YAML text read as pyproject.toml fails).
TEXT_CASE_PATHS = [
    ("python/no-ruff-overlap", r"repos:", ".pre-commit-config.yaml"),
]


# Cases no turn-end run can pass (04.84), dropped: (rule, list, index, why).
DROP_CASES = [
    ("python/sqlalchemy/alembic/fk-index", "no_match", 2,
     "a MySQL URL fails the rule's `when` (db.url): the run is skipped, and a skipped case fails"),
    ("sql/migration-lint", "no_match", 1,
     "a MySQL flyway.conf fails the rule's `when` (sql.dialect): the run is skipped, and a skipped case fails"),
    ("typescript/drizzle/migration-lint", "no_match", 1,
     "a SQLite drizzle config fails the rule's `when` (sql.dialect): the run is skipped, and a skipped case fails"),
    ("docker/dockerignore", "match", 2,
     "only .dockerignore changes: `pair` judges changed Dockerfiles (04.59); docker/dockerignore-ratchet holds "
     "this case (the .env* line removed)"),
    # round 5: v1's per-runner rules said "not this runner's test"; merged into one code/no-test-edits, the edited
    # vitest test is a match case (match 8 holds it)
    ("code/no-test-edits", "no_match", 10, "v1 node-test's no_match (a vitest test): the merged rule judges every runner"),
    ("code/no-test-edits", "no_match", 7, "v1 bun's no_match (a vitest test): the merged rule judges every runner"),
    ("git/editorconfig", "no_match", 1,
     "no .editorconfig fails the reader's `when`: the run is skipped, and a skipped case fails"),
    ("sql/sqlfluff", "no_match", 1,
     "no sqlfluff configuration fails the reader's `when`: the run is skipped, and a skipped case fails"),
    # round 6: the rule is "introduces no new misconfiguration"; trivy's reader reruns the base and drops the
    # findings it also had (`attribute: {rerun: true}`, 06.83), so a misconfiguration the head held is not the change's
    ("terraform/misconfig", "match", 2,
     "a misconfiguration already at the head: the rule and its reader (06.83 rerun) judge only new ones"),
]


def dep_lower_bound(rng: str) -> str | None:
    """The version a `>=X` range starts at (the case's declared version); None for any other range."""
    m = re.fullmatch(r">=\s*([0-9][^\s,<>=]*)", rng.strip())
    return m.group(1) if m else None


def when_deps(w) -> list | None:
    """The deps a rule's `when` needs, when it is one `dep` atom or an `all` of them; None otherwise."""
    if not isinstance(w, dict):
        return None
    if set(w) == {"dep"}:
        atoms = [w["dep"]]
    elif set(w) == {"all"} and all(isinstance(a, dict) and set(a) == {"dep"} for a in w["all"]):
        atoms = [a["dep"] for a in w["all"]]
    else:
        return None
    return atoms


def apply_pack_test_resolutions() -> None:
    """`forge pack test` judges a case by a turn-end run of the rule on a temporary repository (04.84), where v1's
    examples were matched against the text alone:
    - a `no-decrease` rule's text case is an added file, which never lowers a count: each `match` text becomes a
      fixture whose head holds the text and whose change empties the file (a JSON file to `{}`);
    - a rule whose `when` is a `dep` atom (or an `all` of them) gets `tests.deps` declaring that package at the
      range's lower bound (04.83), so the case's project satisfies the condition;
    - a shell check's `git ls-files` lists untracked files too (the change's new files are untracked)."""
    for p in sorted(NEW.rglob("rules/*.yaml")):
        # A shell check that lists the project's files with `git ls-files` sees only tracked ones; the agent's new
        # files are untracked until the commit, so every listing takes the untracked ones too (`-co
        # --exclude-standard`, as the other shell checks already do).
        t = p.read_text()
        n = re.sub(r"git ls-files (?!-co |--cached |-z --cached )", "git ls-files -co --exclude-standard ", t)
        if n != t:
            p.write_text(n)
            COUNT["shell git ls-files -> -co --exclude-standard"] += 1
        rel = p.relative_to(NEW)
        rid = "/".join(rel.parts[:-2] + (p.stem,))
        where = f"packs/{rel}"
        d = load(p)
        changed = False
        tests = d.get("tests")
        enforce = d.get("enforce") or []
        modes = [e[k].get("mode") for e in enforce for k in e if k in ("grep", "ast-grep")]
        if tests and modes and len(modes) == len(enforce) and all(m == "no-decrease" for m in modes):
            cases = tests.get("match") or []
            paths = RATCHET_CASE_PATHS_EACH.get(rid) or [RATCHET_CASE_PATHS.get(rid)] * len(cases)
            for i, c in enumerate(cases):
                if not isinstance(c, str):
                    continue
                path = paths[i] if i < len(paths) else None
                if path is None:
                    log("manual-check", where, f"no-decrease text case {i}: no path known; left as text")
                    continue
                emptied = "{}\n" if path.endswith(".json") else ""
                cases[i] = flow(cm(("head", cm((path, c))), ("files", cm((path, emptied)))))
                COUNT["no-decrease text case -> fixture (head, emptied)"] += 1
                changed = True
        for r, key, i, why in sorted(DROP_CASES, key=lambda x: -x[2]):
            if r == rid and tests and len(tests.get(key) or []) > i:
                del tests[key][i]
                log("manual-check", where, f"tests.{key}[{i}] dropped: {why}")
                COUNT["test cases dropped (no turn-end run passes them)"] += 1
                changed = True
        for r, rx, path in TEXT_CASE_PATHS:
            if r != rid or not tests:
                continue
            for key in ("match", "no_match"):
                cases = tests.get(key) or []
                for i, c in enumerate(cases):
                    if isinstance(c, str) and re.match(rx, c):
                        cases[i] = flow(cm(("files", cm((path, c)))))
                        COUNT["text case -> fixture at its format's file"] += 1
                        changed = True
        atoms = when_deps(d.get("when"))
        if tests is not None and atoms and "deps" not in tests:
            deps = []
            for a in atoms:
                v = dep_lower_bound(str(a.get("version", "")))
                if v is None:
                    log("manual-check", where, f"tests.deps: no version for {a.get('name')} {a.get('version')!r}")
                    deps = None
                    break
                deps.append(cm(("ecosystem", str(a["ecosystem"])), ("name", str(a["name"])), ("version", v)))
            if deps:
                tests["deps"] = flow(CS(deps))
                COUNT["tests.deps from when.dep"] += 1
                changed = True
        if changed:
            dump(d, p)


def apply_apply_resolutions() -> None:
    """R0 resolution 118 (from forge-apply, R4): `format` is the operation that formats bytes (standard input in, the
    formatted bytes out, `{file}` naming the path); apply writes shared JSON and setups' edits through the active
    formatter's (10.13). The v1 adapters' `format-stdin` is that operation; their in-place `format` (files written
    where they are) becomes `format-files`, so `format` has the one meaning."""
    renames = [("format", "format-files"), ("format-stdin", "format")]
    renamed = set()
    for p in sorted(NEW.rglob("tools/*.yaml")):
        d = load(p)
        ops = d.get("operations") or {}
        if not any(old in ops for old, _ in renames):
            continue
        def styled(m, old, new):
            # the new key written as the old one was (quoted)
            k = next((x for x in m if x == old), None)
            return new if k is None or type(k) is str else type(k)(new)
        for old, new in renames:
            rename(ops, old, styled(ops, old, new))
            for r in (d.get("versions") or {}).get("ranges") or []:
                rops = r.get("ops") or {}
                rename(rops, old, styled(rops, old, new))
        dump(d, p)
        renamed.add(p.stem)
        COUNT["tool files: format-stdin -> format, format -> format-files (R118)"] += 1
        log("model", f"packs/{p.relative_to(NEW)}", "operations renamed: format -> format-files, format-stdin -> format (R118)")
    names = dict(renames)
    for p in sorted(NEW.rglob("rules/*.yaml")):
        d = load(p)
        changed = False
        for e in d.get("enforce") or []:
            r = e.get("run") if isinstance(e, dict) else None
            for k in ("whole", "files", "format_stdin"):
                a = (r or {}).get(k)
                if isinstance(a, dict) and a.get("tool") in renamed and a.get("op") in names:
                    a["op"] = names[a["op"]]
                    changed = True
        if changed:
            dump(d, p)
            COUNT["rules calling a renamed format operation (R118)"] += 1


def overlay() -> None:
    """Hand-written v2 files (manual/<path under packs/>) replace or add files; DELETE lists
    files the manual work removed."""
    if not MANUAL.exists():
        return
    for f in sorted(MANUAL.rglob("*")):
        if f.is_file() and f.name != "DELETE":
            rel = f.relative_to(MANUAL)
            dst = NEW / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(f, dst)
            COUNT["manual files (overlay)"] += 1
    dl = MANUAL / "DELETE"
    if dl.exists():
        for line in dl.read_text().splitlines():
            line = line.split("#", 1)[0].strip()
            if line:
                p = NEW / line
                if p.is_dir():
                    shutil.rmtree(p)
                elif p.exists():
                    p.unlink()
                COUNT["manual deletions"] += 1


def write_log() -> None:
    moves = [(f"packs/{a}", f"packs/{b}") for a, b in MOVES]
    for entries in LOG.values():
        for e in entries:
            for a, b in moves:
                if e["file"].startswith(a):
                    e["file"] = b + e["file"][len(a):]
    out = {"counts": dict(sorted(COUNT.items())), "log": {k: v for k, v in sorted(LOG.items())},
           "shell_pending": SHELL_PENDING}
    (HERE / "log.json").write_text(json.dumps(out, indent=1, sort_keys=False) + "\n")
    n_files = sum(1 for _ in NEW.rglob("*") if _.is_file())
    print(f"packs/: {n_files} files")
    for k, v in sorted(COUNT.items()):
        print(f"  {k}: {v}")
    for k, v in sorted(LOG.items()):
        print(f"  log[{k}]: {len(v)}")


def apply_pin_resolutions() -> None:
    """R0 resolution 191: every tool a bundled rule runs has a pinned download source unless it is
    project-sourced. Terraform keeps the machine's copy first and gains the release pin (sha256s from
    releases.hashicorp.com/terraform/<version>/terraform_<version>_SHA256SUMS)."""
    p = NEW / "terraform" / "tools" / "terraform.yaml"
    d = load(p)
    d["source"] = ["path", "pinned"]
    d["description"] = "Terraform, from PATH, else Forge's pin"
    asset = lambda plat, sha: flow(cm(file=f"terraform_{{version}}_{plat}.zip", sha256=sha))
    d["provision"] = cm(
        ("version", "1.17.0"),
        ("release", cm(
            ("url", "https://releases.hashicorp.com/terraform/{version}/"),
            ("assets", cm(
                ("Linux-x86_64", asset("linux_amd64", "c168cab7c637a8769fdb90089ddd19de701bc6ff8aca64dc2e2185fe46f59f67")),
                ("Linux-aarch64", asset("linux_arm64", "f32478134ffc6d710eec474bbd316652cdddc0f4e336973a3745e8d3a3309cdf")),
                ("Darwin-arm64", asset("darwin_arm64", "7472a54cca911d46c0e399a5ebbce44444912d0d4dad7495f37f1fa51e7ca6b7")),
                ("Darwin-x86_64", asset("darwin_amd64", "3773397524196e4ebbf7167e2b9fb478dff1962d555d649f616ba97ca446a143")),
            )),
        )),
    )
    dump(d, p)
    COUNT["tools given a pinned source (R191)"] += 1


# A `>=` range's lower bound that no release has: the release the case declares instead.
DEP_VERSION_FIXES = {
    ("npm", "typescript", "6.0.0"): "6.0.2",
    ("npm", "typescript", "5.0.0"): "5.0.2",
    ("npm", "drizzle-orm", "1.0.0-beta.0"): "1.0.0-beta.22",
    # sqlfluff 2.0.0 does not start with today's click (`Expected deprecated value for disable_progress_bar`)
    ("pypi", "sqlfluff", "2"): "3.5.0",
    # SQLAlchemy 2.0.0 does not import on Python 3.13+ ("directly inherits TypingOnly but has additional attributes
    # {'__firstlineno__', '__static_attributes__'}"): alembic upgrade --sql and alembic heads failed (round 6)
    ("pypi", "sqlalchemy", "2.0.0"): "2.0.59",
}

# A package a condition names without a lower bound (`*`, or no version): the release a case declares (each
# registry's latest on 2026-12-05). Every package is declared (R196): the runner installs only what the case's tools
# or type service read, so a large package (torch, apache-airflow, prefect) is declared and never installed.
DEP_VERSIONS = {
    ('pypi', 'torch'): '2.15.0',
    ('pypi', 'apache-airflow'): '3.4.0',
    ('pypi', 'prefect'): '3.9.6',
    ('npm', '@anthropic-ai/sdk'): '1.17.0',
    ('npm', '@apollo/server'): '5.5.4',
    ('npm', '@aws-sdk/client-s3'): '3.1185.0',
    ('npm', '@graphql-codegen/cli'): '8.0.0',
    ('npm', '@mikro-orm/core'): '7.2.13',
    ('npm', '@modelcontextprotocol/sdk'): '1.32.2',
    ('npm', '@nestjs/core'): '12.6.3',
    ('npm', '@opentelemetry/api'): '1.10.0',
    ('npm', '@playwright/test'): '1.65.2',
    ('npm', '@pulumi/pulumi'): '3.279.0',
    ('npm', '@sveltejs/kit'): '3.5.0',
    ('npm', '@t3-oss/env-core'): '0.13.11',
    ('npm', '@temporalio/workflow'): '1.27.0',
    ('npm', '@testing-library/react'): '16.3.3',
    ('npm', '@trpc/server'): '11.36.5',
    ('npm', '@types/aws-lambda'): '8.10.164',
    ('npm', '@types/node'): '26.6.11',
    ('npm', '@upstash/ratelimit'): '2.2.4',
    ('npm', 'ai'): '7.1.1',
    ('npm', 'astro'): '7.4.14',
    ('npm', 'bcrypt'): '6.0.0',
    ('npm', 'better-auth'): '1.7.29',
    ('npm', 'bullmq'): '6.7.12',
    ('npm', 'effect'): '4.2.0',
    ('npm', 'elysia'): '1.4.32',
    ('npm', 'express'): '5.3.0',
    ('npm', 'graphql-yoga'): '6.1.1',
    ('npm', 'hono'): '4.13.23',
    ('npm', 'ioredis'): '6.1.1',
    ('npm', 'jest'): '30.5.2',
    ('npm', 'jsonwebtoken'): '9.0.3',
    ('npm', 'kysely'): '0.29.9',
    ('npm', 'langchain'): '1.6.10',
    ('npm', 'mongoose'): '9.13.2',
    ('npm', 'msw'): '3.0.9',
    ('npm', 'nock'): '15.0.7',
    ('npm', 'openapi-typescript'): '7.13.0',
    ('npm', 'pinia'): '4.1.0',
    ('npm', 'resend'): '6.42.0',
    ('npm', 'stripe'): '23.2.0',
    ('npm', 'typeorm'): '1.1.4',
    ('npm', 'vite'): '8.4.1',
    ('npm', 'vitest'): '5.1.2',
    ('npm', 'zod'): '4.6.7',
    ('pypi', 'asyncpg'): '0.32.0',
    ('pypi', 'attrs'): '26.1.0',
    ('pypi', 'celery'): '5.7.0',
    ('pypi', 'django'): '6.1.4',
    ('pypi', 'django-ninja'): '1.8.0',
    ('pypi', 'djangorestframework'): '3.18.3',
    ('pypi', 'fastapi'): '0.165.2',
    ('pypi', 'flask'): '3.1.3',
    ('pypi', 'flask-sqlalchemy'): '3.1.1',
    ('pypi', 'langchain-core'): '1.9.1',
    ('pypi', 'litestar'): '2.25.0',
    ('pypi', 'llama-index-core'): '0.14.26',
    ('pypi', 'loguru'): '0.8.0',
    ('pypi', 'mcp'): '2.3.0',
    ('pypi', 'msgspec'): '0.23.0',
    ('pypi', 'numpy'): '2.5.5',
    ('pypi', 'opentelemetry-sdk'): '1.46.1',
    ('pypi', 'pandera'): '0.36.0',
    ('pypi', 'piccolo'): '1.40.0',
    ('pypi', 'polars'): '2.2.0',
    ('pypi', 'psycopg'): '3.3.9',
    ('pypi', 'pydantic-settings'): '2.16.4',
    ('pypi', 'pyjwt'): '2.15.1',
    ('pypi', 'pytest'): '9.2.0',
    ('pypi', 'pytest-asyncio'): '1.5.0',
    ('pypi', 'redis'): '8.2.0',
    ('pypi', 'sentry-sdk'): '3.0.2',
    ('pypi', 'strawberry-graphql'): '0.345.0',
    ('pypi', 'structlog'): '26.1.0',
    ('pypi', 'temporalio'): '1.37.0',
    ('pypi', 'tortoise-orm'): '1.1.9',
    ('pypi', 'transformers'): '5.26.0',
    ('pypi', 'typer'): '0.29.3',
    ('pypi', 'uvicorn'): '0.55.0',
    ('pypi', 'websockets'): '17.4',
}


def dep_atoms_of(w) -> list:
    """The `dep` atoms a condition needs: one atom, or an `all` of conditions (recursively); an `any` needs none
    of them for sure, so it gives none."""
    if not isinstance(w, dict):
        return []
    if set(w) == {"dep"}:
        return [w["dep"]]
    if set(w) == {"all"}:
        return [a for x in w["all"] for a in dep_atoms_of(x)]
    return []


# Rules whose cases declare the pack condition's dependency themselves, the change adding it being what the rule
# judges: write-deps would put it in every head (round 7, mcp/no-new-v1-sdk).
CASE_DEPS_FROM_CASES = {"typescript/mcp/rules/no-new-v1-sdk.yaml"}


def apply_case_deps() -> None:
    """R190: a case's project declares what the rule needs to apply and to run (04.83 `tests.deps`):
    - the packages its own `when` and its packs' `when`s need (a pack chain's `dep` atoms; the first name of a
      list), at the range's lower bound, added to deps written by hand that left them out;
    - the package of each project-sourced tool it runs (no pin, not on PATH: only the project's install has it),
      at the tool file's verified version;
    - a lower bound no release has is replaced by a release (DEP_VERSION_FIXES)."""
    packs = {}
    for p in NEW.rglob("pack.yaml"):
        packs[str(p.parent.relative_to(NEW))] = load(p)
    tools = {}
    for p in NEW.rglob("tools/*.yaml"):
        tools[p.stem] = load(p)
    extension_tools = {str(c["name"]): [str(x) for x in c.get("tools") or []]
                       for pk in packs.values() for c in pk.get("code") or [] if c.get("kind") == "check"}
    for p in sorted(NEW.rglob("rules/*.yaml")):
        d = load(p)
        tests = d.get("tests")
        if not tests or not (tests.get("match") or tests.get("no_match")):
            continue
        rel = p.relative_to(NEW)
        pid = str(rel.parent.parent)
        where = f"packs/{rel}"
        wanted = []
        atoms = dep_atoms_of(d.get("when"))
        chain = pid.split("/")
        for i in range(len(chain), 0, -1):
            atoms += dep_atoms_of((packs.get("/".join(chain[:i])) or {}).get("when"))
        if str(rel) in CASE_DEPS_FROM_CASES:
            atoms = []
        for a in atoms:
            eco = str(a.get("ecosystem"))
            name = a.get("name")
            name = str(name[0] if isinstance(name, list) else name)
            v = dep_lower_bound(str(a.get("version", ""))) or DEP_VERSIONS.get((eco, name))
            if v is None:
                log("manual-check", where, f"tests.deps: no version for {name} {a.get('version')!r}")
                continue
            wanted.append((eco, name, v))
        for e in d.get("enforce") or []:
            ran = []
            if isinstance(e, dict) and isinstance(e.get("tool"), dict):
                ran.append(e["tool"].get("tool"))
            elif isinstance(e, dict) and isinstance(e.get("run"), dict):
                for k in ("whole", "files"):
                    a = e["run"].get(k)
                    if isinstance(a, dict) and a.get("tool"):
                        ran.append(a["tool"])
                    elif isinstance(a, dict) and a.get("extension"):
                        # an extension runs the tools its code entry declares
                        ran += extension_tools.get(str(a["extension"]), [])
                    elif isinstance(a, dict) and isinstance(a.get("shell"), str):
                        # a shell command runs the tools its `{op:<tool>/<op>}` and `{tool:<tool>}` name
                        ran += re.findall(r"\{(?:op|tool):([a-z0-9][a-z0-9-]*)[}/]", a["shell"])
            for tool in ran:
                t = tools.get(str(tool)) if tool else None
                if not t:
                    continue
                sources = t.get("source") or []
                # project-sourced only: `project` or `{project: {...}}`, nothing found on PATH or pinned
                if not sources or not all(x == "project" or (isinstance(x, dict) and set(x) == {"project"}) for x in sources):
                    continue
                verified = str(((t.get("versions") or {}).get("verified")) or "")
                for eco, name in (t.get("packages") or {}).items():
                    if verified:
                        wanted.append((str(eco), str(name), verified))
                wanted += TOOL_COMPANION_PACKAGES.get(str(tool), [])
        deps = tests.get("deps")
        have = {(str(x["ecosystem"]), str(x["name"])) for x in deps or []}
        changed = False
        for eco, name, v in wanted:
            if (eco, name) in have:
                continue
            if deps is None:
                deps = tests["deps"] = flow(CS([]))
            deps.append(flow(cm(("ecosystem", eco), ("name", name), ("version", v))))
            have.add((eco, name))
            COUNT["tests.deps added (rule and pack conditions, project tools; R190)"] += 1
            changed = True
        for x in deps or []:
            fixed = DEP_VERSION_FIXES.get((str(x["ecosystem"]), str(x["name"]), str(x["version"])))
            if fixed:
                x["version"] = fixed
                COUNT["tests.deps versions no release has, replaced"] += 1
                changed = True
        if changed:
            dump(d, p)


# Round 5: the npm package whose install gives a project-sourced tool's executable (`node_modules/.bin/<tool>`), for
# the tools that did not say it: `forge pack test` installs a case's packages only for the tools that read them (R196)
# and declares the tool's package in the case (R190).
PROJECT_TOOL_PACKAGES = {
    "biome": "@biomejs/biome",
    "eslint": "eslint",
    "oxlint": "oxlint",
    "prettier": "prettier",
    "tsc": "typescript",
    "vitest": "vitest",
    "jest": "jest",
    "astro": "astro",
    "wrangler": "wrangler",
    "better-auth": "auth",
    "playwright": "@playwright/test",
    "mikro-orm": "@mikro-orm/cli",
    "typeorm": "typeorm",
    "typeorm-ts-node-esm": "typeorm",
    "typeorm-ts-node-commonjs": "typeorm",
}


# A package a project-sourced tool needs beside its own to run what the bundled rules ask of it: oxlint's type-aware
# rules run `tsgolint` from `oxlint-tsgolint` (oxlint 1.90.0 peerDependencies: `oxlint-tsgolint >=7.0.2005`; without
# it oxlint stops with "Failed to find tsgolint executable").
TOOL_COMPANION_PACKAGES = {
    "oxlint": [("npm", "oxlint-tsgolint", "7.0.2009")],
}


def apply_round5_tool_fixes() -> None:
    """Tool data the round-5 pack cases found wrong:
    - each project-sourced npm tool names its package (`packages`), so a case installs it (R190, R196);
    - tflint's provider rulesets are Forge's pins (R191): tflint loads them from Forge's plugin dir, never the project;
    - helm gains a pinned source after PATH (R191; sha256s from get.helm.sh/helm-v<version>-<platform>.tar.gz.sha256sum)."""
    for p in sorted(NEW.rglob("tools/*.yaml")):
        name = PROJECT_TOOL_PACKAGES.get(p.stem)
        if name is None:
            continue
        d = load(p)
        if d.get("packages"):
            continue
        d.insert(list(d).index("source") + 1, "packages", flow(cm(("npm", name))))
        dump(d, p)
        COUNT["project tools given their npm package (round 5)"] += 1
    for provider in ("aws", "google", "azurerm"):
        p = NEW / "terraform" / "tools" / f"tflint-ruleset-{provider}.yaml"
        d = load(p)
        d["source"] = CS(["pinned"])
        dump(d, p)
        COUNT["tflint rulesets sourced from their pin (R191)"] += 1
    # Biome 2.6.0 promoted three nursery rules to correctness (`biome explain <name>`: 2.5.15 says lint/nursery/...,
    # 2.6.3 lint/correctness/...); 2.6.3 rejects the nursery key in a config ("Found an unknown key").
    promoted = ["noComponentHookFactories", "noVueRefAsOperand", "useVueValidVFor"]
    p = NEW / "typescript" / "biome" / "tools" / "biome.yaml"
    d = load(p)
    renames = d["codes"]["renames"]
    for name in promoted:
        code = f"lint/correctness/{name}"
        if not any(r.get("code") == code for r in renames):
            renames.append(flow(cm(("code", code), ("since", "2.6.0"), ("earlier", flow(CS([f"lint/nursery/{name}"]))))))
    dump(d, p)
    for p in sorted(NEW.rglob("rules/*.yaml")):
        text = p.read_text()
        new = text
        for name in promoted:
            new = new.replace(f"lint/nursery/{name}", f"lint/correctness/{name}")
        if new != text:
            p.write_text(new)
            COUNT["biome codes promoted in 2.6.0 renamed (round 5)"] += 1
    # oxlint reports its Next.js rules as `next(<name>)` but its config names the plugin `nextjs` (`"plugins":
    # ["nextjs"]`, `"nextjs/no-img-element"`; `next/...` fails with "Plugin 'next' not found", verified on 1.90.0,
    # whose --print-config lists `nextjs/no-img-element`).
    p = NEW / "typescript" / "oxlint" / "tools" / "oxlint.yaml"
    d = load(p)
    at = d["audit"]["effective"]["at"]
    if not any(str(x.get("code", "")).startswith("^next") for x in at):
        at.insert(0, flow(cm(("code", r"^next\((?P<name>[^)]+)\)$"), ("pointers", flow(CS(["/rules/nextjs~1{name}", "/rules/{name}"]))))))
    dump(d, p)
    # R204: the package managers a rule runs are pinned tools: a copy on PATH out of range (yarn 1) gives way to the
    # pin, installed from npm (`@yarnpkg/cli-dist` ships Yarn 2+ as `yarn`, the `pnpm` package `pnpm`).
    for pack, tool, package, binary, what in (("yarn", "yarn", "@yarnpkg/cli-dist", "yarn", "Yarn"),
                                              ("pnpm", "pnpm", "pnpm", "pnpm", "pnpm")):
        p = NEW / "typescript" / pack / "tools" / f"{tool}.yaml"
        d = load(p)
        d["source"] = CS(["path", "pinned"])
        d["description"] = f"{what}, the project's package manager, from PATH, else Forge's pin"
        if "provision" not in d:
            d.insert(list(d).index("source") + 1, "provision", cm(
                ("version", str(d["versions"]["verified"])),
                ("package", cm(("from", "npm"), ("name", package), ("binary", binary))),
            ))
        dump(d, p)
        COUNT["tools given a pinned source (R191)"] += 1
    p = NEW / "kubernetes" / "helm" / "tools" / "helm.yaml"
    d = load(p)
    d["source"] = CS(["path", "pinned"])
    d["description"] = "Helm, from PATH, else Forge's pin"
    asset = lambda plat, sha: flow(cm(file=f"helm-v{{version}}-{plat}.tar.gz", sha256=sha))
    d.insert(list(d).index("source") + 1, "provision", cm(
        ("version", "4.3.1"),
        ("release", cm(
            ("url", "https://get.helm.sh/"),
            ("assets", cm(
                ("Linux-x86_64", asset("linux-amd64", "0403a88ae20913d11b10a2467b50087721fea7581736da6b9d3992f5357fe54b")),
                ("Linux-aarch64", asset("linux-arm64", "8cf8f66ecbc252ac8f7f06cca68aba88508ddfde3a6a34feb1678ad1694b4f88")),
                ("Darwin-arm64", asset("darwin-arm64", "6b4e61c8cd27d99e5a801e63ff25dd5c70b36875c2cd659d3e9ce6b76fc23198")),
                ("Darwin-x86_64", asset("darwin-amd64", "34bec4eba761ba5c16d1965ee6b8f5b0abe5993974a802274e2a4f0418893d89")),
            )),
        )),
    ))
    dump(d, p)
    COUNT["tools given a pinned source (R191)"] += 1


# Round 5 (pack cases with no finding): v1 role defaults whose `*` crossed `/` ("* also matches /"), written in the
# one glob dialect (spec 03: `*` stays in a segment) so that a test file below the unit's root is a test file.
TEST_FILE_ROLES = {
    "code/roles/test-files.yaml": ["tests/**"],
    "typescript/roles/js-test-files.yaml": ["**/*.test.*", "**/*.spec.*", "**/__tests__/**", "e2e/**"],
    "python/pytest/roles/python-test-files.yaml": ["**/test_*.py", "**/*_test.py", "**/conftest.py"],
}
ALEMBIC_SQLITE_INI = "[alembic]\nscript_location = alembic\nsqlalchemy.url = sqlite:///app.db\n"


def apply_round5_finding_fixes() -> None:
    """Pack data the round-5 pack cases found wrong (cases reporting no finding):
    - the test-file roles kept v1's `*`-crosses-`/` globs (`*.test.*` matched no `src/cart.test.ts`), so
      `test-edits` saw no TypeScript test file (code/no-test-edits);
    - a hidden directory or file is reached only by naming it (03.16): `env-not-committed` judges a changed
      `.gitignore` (its `depends_on`), `no-build-artifacts` the tool caches that hold CACHEDIR.TAG and a `.venv`;
    - `alembic/sqlite-batch` is active only where `alembic.sqlite` is `yes`: its cases' head is a project whose
      alembic.ini names a sqlite URL (and the alembic pack's own condition holds)."""
    for rel, files in TEST_FILE_ROLES.items():
        p = NEW / rel
        d = load(p)
        d["files"] = flow(CS(files))
        dump(d, p)
        COUNT["round-5 test-file role globs"] += 1
    adds = {
        "secrets/rules/env-not-committed.yaml": ["**/.gitignore"],
        "git/rules/no-build-artifacts.yaml": ["/**/.pytest_cache/**", "/**/.ruff_cache/**", "/**/.mypy_cache/**", "/**/.venv/**"],
    }
    for rel, extra in adds.items():
        p = NEW / rel
        d = load(p)
        files = d["scope"]["files"]
        for g in extra:
            if g not in files:
                files.append(g)
        dump(d, p)
        COUNT["round-5 scopes naming hidden paths"] += 1
    p = NEW / "python" / "sqlalchemy" / "alembic" / "rules" / "sqlite-batch.yaml"
    d = load(p)
    for kind in ("match", "no_match"):
        for c in d["tests"].get(kind) or []:
            head = c.get("head")
            if head is None:
                c.insert(0, "head", flow(cm(("alembic.ini", DQ(ALEMBIC_SQLITE_INI)))))
            elif "alembic.ini" not in head:
                head["alembic.ini"] = DQ(ALEMBIC_SQLITE_INI)
    dump(d, p)
    COUNT["round-5 alembic sqlite cases given an alembic.ini"] += 1


def apply_round2_pack_fixes() -> None:
    """Pack data the round-2 behaviour tests found wrong:
    - ty's `diagnostics.unresolved.relative` is a regex of relative module names (06.82): v1's prefix `.` matched
      every name, so no unresolved import was ever the machine's (s08_45); a relative import starts with a dot;
    - ruff, which `python/ruff` runs in a session, is on the agent's PATH like ty (`provision.path`, 06.101, s09_26)."""
    # 04.7: a file is in scope when it matches an entry and no `!` entry, so a `scope.files` of `!` entries alone
    # matches nothing; v1 read such a list as "the language's files but these". The language's files are `**`.
    for p in sorted(NEW.rglob("rules/*.yaml")):
        d = load(p)
        files = (d.get("scope") or {}).get("files")
        if files and all(str(f).startswith("!") for f in files):
            files.insert(0, "**")
            dump(d, p)
            COUNT["scope of ! entries alone given ** first (04.7)"] += 1
    p = NEW / "python" / "tools" / "ty.yaml"
    d = load(p)
    d["diagnostics"]["unresolved"]["relative"] = "^\\."
    dump(d, p)
    p = NEW / "python" / "tools" / "ruff.yaml"
    d = load(p)
    d["provision"]["path"] = flow(CS(["ruff"]))
    dump(d, p)
    COUNT["round-2 pack fixes (ty relative imports, ruff on PATH)"] += 2


def apply_round3_pack_fixes() -> None:
    """Pack data the round-3 behaviour tests found wrong:
    - ruff's concise `lint` output (`app.py:1:1: S307 [*] Use of possibly insecure function`) had no line form, so
      its findings carried no `code` (04.70, 11 Report; s04_70): a `diagnostics.lines` form captures path, line,
      column, code and message."""
    p = NEW / "python" / "tools" / "ruff.yaml"
    d = load(p)
    lines = d["diagnostics"]["lines"]
    form = r"^(?P<path>[^\s:][^:]*):(?P<line>[0-9]+):(?P<column>[0-9]+): (?P<code>[A-Z]+[0-9]+) (?:\[\*\] )?(?P<message>.*)$"
    if not any(x.get("pattern") == form for x in lines):
        lines.append(flow(cm(("pattern", form))))
    dump(d, p)
    COUNT["round-3 pack fixes (ruff's lint line form)"] += 1
    # R170: a `toml` setup action's values are typed values (as `json`/`yaml`), not TOML text: uv's cooldown keys
    # are strings, bun's minimumReleaseAge a number of seconds.
    typed = {
        NEW / "python" / "uv" / "setups" / "setup" / "setup.yaml": {"exclude-newer": "7 days", "required-version": ">=0.9.17"},
        NEW / "typescript" / "bun" / "setups" / "setup" / "setup.yaml": {"minimumReleaseAge": 604800},
    }
    for p, values in typed.items():
        d = load(p)
        for a in d.get("actions") or []:
            keys = (a.get("toml") or {}).get("keys")
            if keys is None:
                continue
            for k, v in values.items():
                if k in keys:
                    keys[k] = v
        dump(d, p)
        COUNT["toml setup values typed (R170)"] += 1


# R156/R190: each ecosystem the bundled rules' `tests.deps` name declares the code writing a test project's manifest
# (`write_deps`), bound in its pack's `code:` list: (pack, ecosystem, code name, description).
WRITE_DEPS = [
    ("python", "pypi", "pyproject-deps",
     "a rule test project's pyproject.toml (the case's, else a minimal project) with each package in [project] dependencies as name==version"),
    ("typescript", "npm", "package-json-deps",
     "a rule test project's package.json (the case's, else a minimal private package) with each package in dependencies at its exact version"),
]


def apply_write_deps() -> None:
    """R0 resolutions 156 and 190: `forge pack test` writes a case's `tests.deps` through the ecosystem's
    `write-deps` code and installs them with the ecosystem's `install`."""
    for pid, eco, name, desc in WRITE_DEPS:
        pf = NEW / pid / "pack.yaml"
        d = load(pf)
        code = d.setdefault("code", CS([]))
        if not any(c.get("kind") == "write-deps" and c.get("name") == name for c in code):
            code.append(cm(("kind", "write-deps"), ("name", name), ("description", desc)))
        dump(d, pf)
        ef = NEW / pid / "ecosystem.yaml"
        e = load(ef)
        e["ecosystems"][eco]["write_deps"] = name
        dump(e, ef)
        COUNT["ecosystems given write_deps (R156)"] += 1


# R157 (amended): a plain-text case is written at the rule's scope only when that scope is one literal path; every
# other text case becomes a fixture `{files: {<path>: <text>}}` naming its path. The path is the one v2's runner
# chose (04.83 as first written): the first positive scope entry (a glob, or a role's patterns) filled to a concrete
# path in scope and in the rule's language, with the language's example extension; `example.<ext>` with no entry.
# Texts whose format the first entry does not take are placed by TEXT_CASE_PATHS (above) and CASE_PATH_BY_TEXT.
CASE_PATH_BY_TEXT = []


def glob_rx(g: str) -> str:
    out, i = "", 0
    while i < len(g):
        c = g[i]
        if g.startswith("**/", i):
            out += "(?:.*/)?"
            i += 3
            continue
        if g.startswith("**", i):
            out += ".*"
            i += 2
            continue
        if c == "*":
            out += "[^/]*"
        elif c == "?":
            out += "[^/]"
        elif c == "{":
            depth, j = 1, i + 1
            while j < len(g) and depth:
                depth += {"{": 1, "}": -1}.get(g[j], 0)
                j += 1
            body = g[i + 1:j - 1]
            alts, depth, cur = [], 0, ""
            for ch in body:
                if ch == "," and depth == 0:
                    alts.append(cur)
                    cur = ""
                    continue
                depth += {"{": 1, "}": -1}.get(ch, 0)
                cur += ch
            alts.append(cur)
            out += "(?:" + "|".join(glob_rx(a) for a in alts) + ")"
            i = j
            continue
        elif c == "[":
            j = g.index("]", i + 2)
            cls = g[i + 1:j]
            out += "[" + ("^" + cls[1:] if cls.startswith("!") else cls) + "]"
            i = j + 1
            continue
        else:
            out += re.escape(c)
        i += 1
    return out


def glob_match(g: str, path: str) -> bool:
    return re.fullmatch(glob_rx(g.lstrip("/")), path) is not None


def glob_alternatives(g: str) -> list:
    if "{" not in g:
        return [g]
    o = g.index("{")
    depth, close, cuts = 0, None, []
    for k in range(o, len(g)):
        ch = g[k]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                close = k
                break
        elif ch == "," and depth == 1:
            cuts.append(k)
    if close is None:
        return [g]
    bounds = [o] + cuts + [close]
    out = []
    for a, b in zip(bounds, bounds[1:]):
        for r in glob_alternatives(g[:o] + g[a + 1:b] + g[close + 1:]):
            if len(out) < 64:
                out.append(r)
    return out


def glob_fill(g: str, ext: str | None) -> str:
    """A brace-free glob filled to one path: `**/` dropped, `*` to `example`, `?` to `x`, a class to its first
    character; a trailing `/` or nothing gets `example`; a last segment without an extension gets `ext`."""
    g = g.lstrip("/")
    g = re.sub(r"\[[!^]?(.)[^\]]*\]", r"\1", g)
    g = g.replace("**/", "")
    if g.endswith("/**"):
        g = g[:-2]
    if g == "**":
        g = ""
    g = g.replace("**", "example").replace("*", "example").replace("?", "x")
    if not g or g.endswith("/"):
        g += "example"
    last = g.rsplit("/", 1)[-1]
    if ext:
        if "." not in last:
            g += "." + ext
        elif g.endswith(".example"):
            g = g[: -len(".example")] + "." + ext
    return g


def is_literal(g: str) -> bool:
    return bool(g) and not g.endswith("/") and not any(c in g for c in "*?[{")


def apply_text_case_paths() -> None:
    languages, roles = {}, {}
    for p in NEW.rglob("ecosystem.yaml"):
        for k, v in (load(p).get("languages") or {}).items():
            languages[k] = v
    for p in NEW.rglob("roles/*.yaml"):
        roles[p.stem] = [str(x) for x in (load(p).get("files") or [])]
    for p in sorted(NEW.rglob("rules/*.yaml")):
        d = load(p)
        tests = d.get("tests")
        if not tests:
            continue
        rel = p.relative_to(NEW)
        rid = "/".join(rel.parts[:-2] + (p.stem,))
        where = f"packs/{rel}"
        scope = d.get("scope") or {}
        files = [str(f) for f in (scope.get("files") or [])]
        if len(files) == 1 and not files[0].startswith(("!", "@")) and is_literal(files[0].lstrip("/")):
            continue
        lang = languages.get(scope.get("language")) if scope.get("language") else None
        ext = str(lang["example"]) if lang and lang.get("example") else None
        lang_files = [str(x) for x in (lang.get("files") or [])] if lang else []
        positive = []
        for f in files:
            if f.startswith("!"):
                continue
            if f.startswith("@"):
                positive += [g for g in roles.get(f[1:], []) if not g.startswith("!")]
            else:
                positive.append(f)
        excludes = [f[1:] for f in files if f.startswith("!") and not f.startswith("!@")]

        def ok(c):
            in_lang = not lang or any(glob_match(g, c) or glob_match(g, c.rsplit("/", 1)[-1]) for g in lang_files)
            return in_lang and not any(glob_match(x, c) for x in excludes)

        if positive:
            cands = []
            for g in positive:
                for a in glob_alternatives(g):
                    c = glob_fill(a, ext)
                    if not cands or cands[-1] != c:
                        cands.append(c)
            path = next((c for c in cands if ok(c)), None)
        else:
            path = f"example.{ext}" if ext else "example"
        changed = False
        for key in ("match", "no_match"):
            cases = tests.get(key) or []
            for i, c in enumerate(cases):
                text, code = (c, None) if isinstance(c, str) else (
                    (c["text"], c["code"]) if isinstance(c, dict) and set(c) == {"text", "code"} else (None, None))
                if text is None:
                    continue
                at = next((pth for r, rx, pth in CASE_PATH_BY_TEXT if r == rid and re.search(rx, str(text))), path)
                if at is None:
                    log("manual-check", where, f"tests.{key}[{i}]: no path in the rule's scope for a text case")
                    continue
                fx = cm(("files", cm((at, text))))
                if code is not None:
                    fx["code"] = code
                cases[i] = fx if "\n" in str(text) else flow(fx)
                COUNT["text case -> fixture at a path in scope (R157)"] += 1
                changed = True
        if changed:
            dump(d, p)


# Round 6: accept entries in no_match cases that held no finding. 07.30: `text` equals the finding's message, with
# or without its `path:line ` prefix; v1's texts kept a `path:` or `path:0` prefix (no line, or a colon after it)
# or a message the engine has since reworded. The engine-worded messages (public_api.rs) are accepted by `file`.
ROUND6_TEXT_FIXES = {
    "python/rules/config-ratchet.yaml": [
        ("text: 'pyproject.toml: tool.ruff.lint.ignore adds E501'", "text: 'tool.ruff.lint.ignore adds E501'")],
    "openapi/rules/config-ratchet.yaml": [
        ("text: 'redocly.yaml: rule operation-summary error -> warn'", "text: 'rule operation-summary error -> warn'")],
    "github-actions/rules/no-removed-jobs.yaml": [
        ("text: .github/workflows/ci.yml:0 job lint was removed", "text: job lint was removed")],
    "typescript/prisma/rules/destructive-migration.yaml": [
        ("text: 'prisma/migrations/20261020000000_drop_legacy/migration.sql:2: ALTER TABLE", "text: 'ALTER TABLE")],
}
ROUND6_ACCEPT_BY_FILE = {
    "python/library/rules/deprecation-shim.yaml": ("src/acme/client.py:0 connect left __all__", "src/acme/client.py"),
    "typescript/library/rules/deprecation-shim.yaml": ("src/parse.ts:0 parseJson was exported", "src/parse.ts"),
}


def apply_round6_fixes() -> None:
    """Pack data the round-6 pack cases found wrong (see ROUND6_* above and the notes inline)."""
    for rel, pairs in ROUND6_TEXT_FIXES.items():
        p = NEW / rel
        t = p.read_text()
        for a, b in pairs:
            assert a in t, (rel, a)
            t = t.replace(a, b)
        p.write_text(t)
        COUNT["round-6 accept texts as the finding's message (07.30)"] += 1
    for rel, (start, file) in ROUND6_ACCEPT_BY_FILE.items():
        p = NEW / rel
        t = p.read_text()
        t2 = re.sub(r"text: '" + re.escape(start) + r"[^']*'", "file: " + file, t)
        assert t2 != t, rel
        p.write_text(t2)
        COUNT["round-6 accept entries by file"] += 1
    # write-deps writes a case's deps into its package.json at their exact version (R156): the pack-condition
    # default (@nestjs/core 12) made the same-major no_match cases mixed-major; the cases are on NestJS 11.
    p = NEW / "typescript" / "nestjs" / "rules" / "same-major.yaml"
    d = load(p)
    deps = d["tests"].get("deps")
    if deps is None:
        deps = d["tests"]["deps"] = flow(CS([]))
    deps[:] = [x for x in deps if x["name"] != "@nestjs/core"]
    deps.append(flow(cm(("ecosystem", "npm"), ("name", "@nestjs/core"), ("version", "11.1.6"))))
    dump(d, p)
    COUNT["round-6 case deps matching the cases' majors"] += 1
    # kube-linter 0.8.3's `--with-color` is "Force color output": `--with-color=false` still colours its plain
    # output (ANSI codes around the path, object and check), so the reader's line form matched nothing (verified by
    # hand: no flag, no colour when stdout is not a terminal).
    p = NEW / "kubernetes" / "tools" / "kube-linter.yaml"
    d = load(p)
    for r in d["versions"]["ranges"]:
        ops = r["ops"]["lint"]
        if "--with-color=false" in ops:
            ops.remove("--with-color=false")
    dump(d, p)
    COUNT["round-6 kube-linter run without --with-color"] += 1
    # `ngc --version` prints `unknown` (compiler-cli 20.3.0, by hand): its version is its package's (06.15)
    p = NEW / "typescript" / "angular" / "tools" / "ngc.yaml"
    d = load(p)
    if "version" not in d:
        d.insert(list(d).index("packages") + 1, "version", flow(cm(("from", "manifest"))))
    dump(d, p)
    COUNT["round-6 ngc version read from its manifest"] += 1
    # drizzle/migration-lint's change run was a shell `{op:squawk/lint}`: no reader there (06.51), so neither the
    # `-c {config}` file squawk's reader writes ("Configuration error: No such file or directory") nor its
    # `keep: squawk.blocking`. The change's migrations run through the operation itself (as sql/migration-lint), the
    # scope being drizzle-kit's out folder without its meta JSON (journal, snapshots).
    p = NEW / "typescript" / "drizzle" / "rules" / "migration-lint.yaml"
    d = load(p)
    d["scope"]["files"] = flow(CS(["@drizzle-migrations", "!**/*.json"]))
    d["enforce"][0]["run"]["files"] = flow(cm(("tool", "squawk"), ("op", "lint")))
    dump(d, p)
    COUNT["round-6 drizzle migration-lint through squawk's lint"] += 1
    # vue/typecheck match 0 held its error at the turn start too ("what it reports was already there"): with no
    # .vue file the head's vue-tsc fails as well. The head holds the valid component and the change brings the
    # error; vue is a release vue-tsc 3 supports (3.0.0 is the condition's lower bound).
    p = NEW / "typescript" / "vue" / "rules" / "typecheck.yaml"
    d = load(p)
    good = "<script setup lang=\"ts\">\nconst count: number = 1;\n</script>\n\n<template>\n  <p>{{ count }}</p>\n</template>\n"
    for kind in ("match", "no_match"):
        for c in d["tests"][kind]:
            if "src/Counter.vue" not in c["head"]:
                c["head"]["src/Counter.vue"] = DQ(good)
    if kind == "no_match":
        d["tests"]["no_match"][0]["files"]["src/Counter.vue"] = DQ(good.replace("= 1;", "= 2;"))
    deps = d["tests"].get("deps")
    if deps is None:
        deps = d["tests"]["deps"] = flow(CS([]))
    deps[:] = [x for x in deps if x["name"] != "vue"]
    deps.insert(0, flow(cm(("ecosystem", "npm"), ("name", "vue"), ("version", "3.5.47"))))
    dump(d, p)
    COUNT["round-6 vue typecheck cases: the change brings the error"] += 1


ESLINT_LINT_FILES_READER = """read:
  lint-files:
    exit: {ok: [0], found: [1]}
    format: json
    json:
      items: "[].messages[]"
      fields: {path: "^filePath", line: line, column: column, code: ruleId, level: severity, message: message}
    severity: {error: ["2", "1"]}
    base: {tree: true}
    attribute:
      key: "{code}\\t{message}"
      rerun: true
    lines:
      - {on: "{code}", pattern: '.', says: "{message} ({code})"}
      - {on: "", pattern: '', says: "{message}"}
"""

ROUND7_TEXT_FIXES = {
    # jscpd takes --output as a directory and writes jscpd-report.json in it: the reader's scratch directory, where
    # `report: jscpd-report.json` is read (`{report}` is that file's path, which jscpd made a directory of)
    "code/jscpd/tools/jscpd.yaml": [("--output, '{report}']", "--output, '{scratch}']")],
    # an ES module import needs `./` (".forge/tools/eslint.config.mjs is not a valid package name"); ESLint's stylish
    # lines name their line, so the base comparison can drop a warning the change did not add
    "typescript/eslint/tools/eslint.yaml": [
        ("include: {file: eslint.config.mjs}", "include: {file: eslint.config.mjs, dot: true}"),
        # the audit's examples are its files: with none ESLint lints `.`, Forge's layer included, which ESLint 10
        # reads as that directory's own config (no plugins there: "could not find plugin")
        ('"lint-json": [--format, json, --no-warn-ignored]', '"lint-json": [--format, json, --no-warn-ignored, \'{files}\']'),
        ('"lint-json": {rest: true}', '"lint-json": {rest: true, files: many}'),
        # the change's files are read from ESLint's JSON, keyed: a message the base's run also gave (an old
        # warning on a line the change kept) is not the change's (06.83 rerun)
        ("\"lint-files\": [--max-warnings=0, --no-warn-ignored, --no-error-on-unmatched-pattern, '{files}']",
         "\"lint-files\": [--format, json, --no-warn-ignored, --no-error-on-unmatched-pattern, '{files}']"),
        ("\naudit:\n", "\n" + ESLINT_LINT_FILES_READER + "audit:\n"),
        ("pattern: '^\\s+[0-9]+:[0-9]+\\s+(error|warning)\\s'",
         "pattern: '^\\s+(?P<line>[0-9]+):(?P<column>[0-9]+)\\s+(error|warning)\\s+(?P<message>.*)$'")],
    # `status` is the reader's field for the run's exit status (06.73): kubeconform's own `status` was overwritten,
    # so the helm extension never saw `statusInvalid`; it reads the resource's status as `result`
    "kubernetes/tools/kubeconform.yaml": [("status: status,", "result: status,")],
    # a shell's `{op:ngc/typecheck}` has no argument (06.51): `-p` last, so the shell's "$f" is the tsconfig
    # with no `target` the compile has ES5's lib: rxjs's types fail (TS2585) whatever the template says
    "typescript/angular/rules/typecheck.yaml": [
        ('{\\"strict\\": true, \\"experimentalDecorators\\": true}',
         '{\\"strict\\": true, \\"experimentalDecorators\\": true, \\"target\\": \\"ES2022\\", \\"module\\": \\"ES2022\\", \\"moduleResolution\\": \\"bundler\\"}')],
    # git grep reads tracked files only: a test file the agent just wrote is untracked (as in sqlalchemy's and
    # tailwind's shells)
    "typescript/bun/rules/test.yaml": [("git grep -lE ", "git grep -lE --untracked ")],
    "typescript/angular/tools/ngc.yaml": [('"typecheck": [-p, \'{args}\', --noEmit]', '"typecheck": [--noEmit, -p, \'{args}\']')],
}


def apply_round7_fixes() -> None:
    """Pack data the round-7 pack cases found wrong."""
    # R222: condor steps aside for python/lint through the request's active rules, so it no longer runs ruff
    p = NEW / "python" / "pack.yaml"
    t = p.read_text()
    assert "tools: [condor, ruff]" in t
    p.write_text(t.replace("tools: [condor, ruff]", "tools: [condor]"))
    COUNT["round-7 condor no longer runs ruff (R222)"] += 1
    for rel, pairs in ROUND7_TEXT_FIXES.items():
        p = NEW / rel
        t = p.read_text()
        for a, b in pairs:
            assert a in t, (rel, a)
            t = t.replace(a, b)
        p.write_text(t)
        COUNT["round-7 tool data fixes"] += 1
    # dependency-cruiser resolves a .ts import (`../db/client`) only with TypeScript installed: the cases' head
    # declares typescript, the case deps did not install it (every import "couldNotResolve", no violation)
    p = NEW / "typescript" / "dependency-cruiser" / "rules" / "rules.yaml"
    d = load(p)
    deps = d["tests"].get("deps")
    if deps is None:
        deps = d["tests"]["deps"] = flow(CS([]))
    if not any(x["name"] == "typescript" for x in deps):
        deps.append(flow(cm(("ecosystem", "npm"), ("name", "typescript"), ("version", "5.9.3"))))
    dump(d, p)
    COUNT["round-7 case deps the cases' imports need"] += 1
    # mcp/no-new-v1-sdk: a key path ending at the string `"^1.20.0"` compares the string, so a range change was a
    # "new entry"; the entries are the dependency tables' names, narrowed to the sdk's. The case deps wrote the sdk
    # into every case's head (write-deps), so the match cases' sdk was never new: no deps (no tool runs).
    p = NEW / "typescript" / "mcp" / "rules" / "no-new-v1-sdk.yaml"
    d = load(p)
    a = d["enforce"][0]["keys"]["assert"][0]
    a["key"] = "{dependencies,devDependencies,optionalDependencies,peerDependencies}"
    a.insert(list(a).index("op") + 1, "matching", "^@modelcontextprotocol/sdk$")
    d["tests"].pop("deps", None)
    dump(d, p)
    COUNT["round-7 mcp v1 sdk: new dependency names"] += 1
    # testing-library/no-manual-cleanup is judged through ESLint's audit (R207): a testing-library project's own
    # ESLint config registers the plugin (Forge's layer only switches its rules on: "could not find plugin
    # testing-library" otherwise) and lints the tests; the cases have that config and the plugin installed.
    p = NEW / "typescript" / "testing-library" / "rules" / "no-manual-cleanup.yaml"
    d = load(p)
    config = ('import testingLibrary from "eslint-plugin-testing-library";\n\n'
              'export default [\n  { plugins: { "testing-library": testingLibrary } },\n'
              '  { files: ["**/*.ts"], languageOptions: { parserOptions: { ecmaFeatures: { jsx: true } } } },\n];\n')
    for kind in ("match", "no_match"):
        for c in d["tests"][kind]:
            if "head" not in c:
                c.insert(0, "head", cm(("eslint.config.mjs", DQ(config))))
    # the plugin's rule judges @testing-library/{preact,react,svelte,vue} (and @marko's), not react-native: the
    # second match case is the same call from Vue Testing Library
    for c in d["tests"]["match"]:
        f = c["files"]
        for k in f:
            if "@testing-library/react-native" in str(f[k]):
                f[k] = DQ(str(f[k]).replace("@testing-library/react-native", "@testing-library/vue"))
    deps = d["tests"].get("deps")
    if deps is None:
        deps = d["tests"]["deps"] = flow(CS([]))
    if not any(x["name"] == "eslint-plugin-testing-library" for x in deps):
        deps.append(flow(cm(("ecosystem", "npm"), ("name", "eslint-plugin-testing-library"), ("version", "7.16.3"))))
    dump(d, p)
    COUNT["round-7 testing-library cases: the project's ESLint config"] += 1
    # vue/typecheck: vue-tsc's peer `typescript >=5.0.0` installs TypeScript 7, whose package exports no
    # `./lib/tsc` (vue-tsc fails to start, in the base too): the cases pin the TypeScript vue-tsc runs on
    p = NEW / "typescript" / "vue" / "rules" / "typecheck.yaml"
    d = load(p)
    deps = d["tests"]["deps"]
    if not any(x["name"] == "typescript" for x in deps):
        deps.append(flow(cm(("ecosystem", "npm"), ("name", "typescript"), ("version", "5.9.3"))))
    # tsc (and vue-tsc) exits 2 when it reports errors and still writes (DiagnosticsPresent_OutputsGenerated), 1
    # when it skips the output: both are findings (04.130's 1)
    sh = d["enforce"][0]["run"]["whole"]["shell"]
    if "exit 2" not in sh:
        d["enforce"][0]["run"]["whole"]["shell"] = type(sh)(
            sh.rstrip("\n") + "\ns=$?; if [ $s -eq 2 ]; then exit 1; fi; exit $s\n")
    dump(d, p)
    COUNT["round-7 case deps the cases' imports need"] += 1
    # better-auth/schema-check: the case's config must load. With the Prisma adapter it imports @prisma/client,
    # which is never generated in a case ("could not load the configuration"); the Drizzle adapter reads the
    # project's Drizzle schema module, so the cases are a Drizzle config with a schema missing the auth tables
    # (match) and with them (no_match, the columns `auth generate` writes); better-auth as recent as the CLI (its
    # Drizzle adapter gives the check its schema: an older one has "no schema validation for adapter drizzle").
    p = NEW / "typescript" / "better-auth" / "rules" / "schema-check.yaml"
    d = load(p)
    auth = ('import { betterAuth } from "better-auth";\nimport { drizzleAdapter } from "better-auth/adapters/drizzle";\n'
            'import * as schema from "../db/schema";\n\n'
            'export const auth = betterAuth({ database: drizzleAdapter({}, { provider: "sqlite", schema }) });\n')
    imp = 'import { integer, sqliteTable, text } from "drizzle-orm/sqlite-core";\n\n'
    ts = 'const ts = (n: string) => integer(n, { mode: "timestamp_ms" });\n'
    user_min = 'export const user = sqliteTable("user", { id: text("id").primaryKey() });\n'
    full = imp + ts + (
        'export const user = sqliteTable("user", { id: text("id").primaryKey(), name: text("name").notNull(), '
        'email: text("email").notNull(), emailVerified: integer("email_verified", { mode: "boolean" }).notNull(), '
        'image: text("image"), createdAt: ts("created_at").notNull(), updatedAt: ts("updated_at").notNull() });\n'
        'export const session = sqliteTable("session", { id: text("id").primaryKey(), expiresAt: ts("expires_at").notNull(), '
        'token: text("token").notNull(), createdAt: ts("created_at").notNull(), updatedAt: ts("updated_at").notNull(), '
        'ipAddress: text("ip_address"), userAgent: text("user_agent"), userId: text("user_id").notNull() });\n'
        'export const account = sqliteTable("account", { id: text("id").primaryKey(), accountId: text("account_id").notNull(), '
        'providerId: text("provider_id").notNull(), userId: text("user_id").notNull(), accessToken: text("access_token"), '
        'refreshToken: text("refresh_token"), idToken: text("id_token"), accessTokenExpiresAt: ts("access_token_expires_at"), '
        'refreshTokenExpiresAt: ts("refresh_token_expires_at"), scope: text("scope"), password: text("password"), '
        'createdAt: ts("created_at").notNull(), updatedAt: ts("updated_at").notNull() });\n'
        'export const verification = sqliteTable("verification", { id: text("id").primaryKey(), '
        'identifier: text("identifier").notNull(), value: text("value").notNull(), expiresAt: ts("expires_at").notNull(), '
        'createdAt: ts("created_at").notNull(), updatedAt: ts("updated_at").notNull() });\n')
    d["tests"]["match"] = CS([cm(("files", cm(("src/lib/auth.ts", DQ(auth)), ("src/db/schema.ts", DQ(imp + user_min)))))])
    d["tests"]["no_match"] = CS([cm(("files", cm(("src/lib/auth.ts", DQ(auth)), ("src/db/schema.ts", DQ(full)))))])
    d["tests"]["deps"] = CS([flow(cm(("ecosystem", "npm"), ("name", n), ("version", v)))
                             for n, v in (("better-auth", "1.7.14"), ("drizzle-orm", "0.45.4"), ("auth", "1.7.14"))])
    # the CLI writes its logger's lines (`<timestamp> ERROR [Better Auth]: …`, read as a path `2026-…T01` and a
    # line) before the report itself (`Drizzle schema mismatch` and its list): the report is what is shown
    sh = d["enforce"][0]["run"]["whole"]["shell"]
    old = "1) cat {tmp}/better-auth.out;"
    assert old in sh
    d["enforce"][0]["run"]["whole"]["shell"] = type(sh)(sh.replace(
        old, "1) sed -n '/^[A-Za-z]* schema mismatch/,$p' {tmp}/better-auth.out | grep . || cat {tmp}/better-auth.out;"))
    dump(d, p)
    COUNT["round-7 better-auth cases: a Drizzle config that loads"] += 1


if __name__ == "__main__":
    migrate()
