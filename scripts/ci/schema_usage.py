"""Which fields of the generated JSON Schemas the bundled packs use: architecture.py's schema-usage criterion.

Paths are relative to the repository root, the working directory architecture.py sets.
"""

import collections
import glob
import json
import os
import re

COMBINATORS = ("oneOf", "anyOf", "allOf")
KINDS = {"rules": "rule", "policies": "policy", "capabilities": "capability", "catalogues": "catalogue",
         "setups": "setup", "tools": "tool",
         "roles": "role", "commands": "command"}


def branches(s):
    """The schemas a value of `s` may be read with instead (`then` and `else`: a value by release or one alone)."""
    return [x for k in COMBINATORS for x in s.get(k, [])] + [s[k] for k in ("then", "else") if k in s]


def first(alternatives, test):
    """The first (schema, owner) alternative whose schema passes `test`, or None."""
    return next(((a, o) for a, o in alternatives if test(a)), None)


class Schema:
    """One generated schema file; a field is named `<definition>.<field>`, the definition being the `$defs` entry
    holding it (or the file's name at its root)."""

    def __init__(self, root):
        self.defs = root.get("$defs", root.get("definitions", {}))

    def resolve(self, s, owner):
        """The schema `s` stands for, and the name of the definition it is (or `owner` when inline)."""
        while isinstance(s, dict) and "$ref" in s:
            owner = s["$ref"].split("/")[-1]
            s = self.defs.get(owner, {})
        return s, owner

    def declared(self, s, owner, seen=()):
        """Every field below schema `s`."""
        if isinstance(s, dict) and "$ref" in s:
            if s["$ref"] in seen:
                return set()
            seen = seen + (s["$ref"],)
        s, owner = self.resolve(s, owner)
        if not isinstance(s, dict):
            return set()
        out = set()
        for k, v in s.get("properties", {}).items():
            out.add(f"{owner}.{k}")
            out |= self.declared(v, f"{owner}.{k}", seen)
        subs = [s[k] for k in ("items", "additionalProperties") if isinstance(s.get(k), dict)]
        subs += branches(s)
        for x in subs:
            out |= self.declared(x, owner, seen)
        return out

    def alternatives(self, s, owner):
        """Every alternative of `s`, through nested oneOf/anyOf/allOf (`Option<OneOrMany<T>>` nests two)."""
        alts, todo = [], [(s, owner)]
        while todo:
            a, o = todo.pop(0)
            if isinstance(a, dict) and len(alts) < 64:
                alts.append((a, o))
                todo += [self.resolve(x, o) for x in branches(a)]
        return alts

    def used(self, v, s, owner):
        """The fields value `v` sets, against schema `s`."""
        s, owner = self.resolve(s, owner)
        if not isinstance(s, dict):
            return set()
        alts = self.alternatives(s, owner)
        if isinstance(v, dict):
            return self.used_by_mapping(v, alts)
        listed = first(alts, lambda a: isinstance(a.get("items"), dict)) if isinstance(v, list) else None
        if not listed:
            return set()
        return set().union(*(self.used(x, listed[0]["items"], listed[1]) for x in v))

    def used_by_mapping(self, v, alts):
        """The fields mapping `v` sets. An untagged enum takes the first alternative whose fields hold every key and
        that has its required ones."""
        fits = first(alts, lambda a: a.get("properties") and set(v) <= set(a["properties"])
                     and set(a.get("required", ())) <= set(v))
        alts = [fits, *alts] if fits else alts
        out = set()
        for k, x in v.items():
            named = first(alts, lambda a, k=k: k in a.get("properties", {}))
            if named:
                out.add(f"{named[1]}.{k}")
                out |= self.used(x, named[0]["properties"][k], f"{named[1]}.{k}")
                continue
            extra = first(alts, lambda a: isinstance(a.get("additionalProperties"), dict))
            if extra:
                out |= self.used(x, extra[0]["additionalProperties"], extra[1])
        return out


def one_name(schemas):
    """The name each documented field goes by: one that several forms take with the same words, as every entry of a rule
    takes the fields of a file set, is one field, of the smallest definition holding it."""
    forms = collections.defaultdict(set)
    for root in schemas.values():
        for owner, form in Schema(root).defs.items():
            for a, o in Schema(root).alternatives(form, owner):
                for k, v in a.get("properties", {}).items():
                    if o == owner and "description" in v:
                        forms[k, json.dumps(v, sort_keys=True)].add((len(a["properties"]), f"{owner}.{k}"))
    return {name: min(same)[1] for same in forms.values() for _, name in same}


def pack_file_kind(path):
    """The schema name of a bundled pack file (a data file's: its own name), or None for extensions and other files."""
    parts = os.path.relpath(path, "packs").split("/")
    if "extensions" in parts[:-1]:
        return None
    if "data" in parts[:-1]:
        return parts[-1][: -len(".yaml")]
    if parts[-1] in ("pack.yaml", "ecosystem.yaml"):
        return parts[-1][: -len(".yaml")]
    return next((KINDS[p] for p in parts[:-1] if p in KINDS), None)


def yaml_loader(yaml):
    """A YAML loader with YAML 1.2 booleans, as the packs' reader: `on`, `yes`, `off` stay strings."""

    class Loader(yaml.SafeLoader):
        pass

    Loader.yaml_implicit_resolvers = {k: [r for r in v if r[0] != "tag:yaml.org,2002:bool"]
                                      for k, v in yaml.SafeLoader.yaml_implicit_resolvers.items()}
    Loader.add_implicit_resolver("tag:yaml.org,2002:bool", re.compile(r"^(?:true|True|TRUE|false|False|FALSE)$"),
                                 list("tTfF"))
    return Loader


def fields_listed(name):
    """The fields a list beside this script gives a reason for: the `<Type.field>` opening each item."""
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), name), encoding="utf-8") as f:
        return {m.group(1) for m in re.finditer(r"^- (\S+\.\S+): \S", f.read(), re.M)}


def read_schemas(schemas_dir):
    """Each generated schema by name (`rule`, `pack`, `hook-managers`, ...)."""
    schemas = {}
    for path in glob.glob(os.path.join(schemas_dir, "**", "*.schema.json"), recursive=True):
        with open(path, encoding="utf-8") as f:
            schemas[os.path.basename(path)[: -len(".schema.json")]] = json.load(f)
    return schemas


def schema_fields(schemas_dir):
    """(declared, used by no bundled pack file and not kept by `schema-kept.md`, used by one, the differences between
    those and `schema-once.md`) over the generated schemas, condition fields counted once; None without PyYAML."""
    try:
        import yaml  # noqa: PLC0415
    except ImportError:
        return None
    loader = yaml_loader(yaml)
    schemas = read_schemas(schemas_dir)
    declared = set()
    for name, root in schemas.items():
        if name not in ("forge", "personal"):
            declared |= Schema(root).declared(root, name)
    named = one_name(schemas)
    declared = {named.get(field, field) for field in declared}
    used = collections.defaultdict(set)
    for path in glob.glob("packs/**/*.yaml", recursive=True):
        kind = pack_file_kind(path)
        if kind not in schemas:
            continue
        try:
            with open(path, encoding="utf-8") as f:
                value = yaml.load(f, Loader=loader)  # noqa: S506
        except yaml.YAMLError:
            continue  # a pack case's deliberately broken file
        for field in Schema(schemas[kind]).used(value, schemas[kind], kind):
            used[named.get(field, field)].add(path)
    kept = fields_listed("schema-kept.md")
    unused = sorted(p for p in declared if not used.get(p) and p not in kept)
    once = sorted(p for p in declared if len(used.get(p, ())) == 1)
    reasons = fields_listed("schema-once.md")
    differences = [f"{p}: used by one file, without a reason" for p in once if p not in reasons]
    differences += [f"{p}: has a reason, but is not used by exactly one file" for p in sorted(reasons - set(once))]
    needless = sorted(p for p in kept if p not in declared or used.get(p))
    differences += [f"{p}: kept by schema-kept.md, but a pack uses it, or it is no field" for p in needless]
    return len(declared), unused, once, differences
