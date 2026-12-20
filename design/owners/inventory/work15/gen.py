import json, csv, importlib.util
def load(name):
    spec = importlib.util.spec_from_file_location(name, name + ".py")
    m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m); return m
F = load("funcs").F
T = load("types").T
rows = list(csv.DictReader(open("../lists/p15.tsv"), delimiter="\t"))
out = open("../p1/p15.jsonl", "w")
missing = []
for r in rows:
    i = int(r["id"])
    if i not in F:
        missing.append(i); continue
    c, fam, kind, same, rules, note = F[i]
    out.write(json.dumps({"id": i, "label": r["label"], "file": r["file"], "line": int(r["line"]), "concept": c,
        "family": fam, "kind": kind, "same_as": same, "rules": rules, "note": note[:200]}) + "\n")
for (t, f, l, c, fam, kind, same, note) in T:
    out.write(json.dumps({"type": t, "file": f, "line": l, "concept": c, "family": fam, "kind": kind, "same_as": same, "note": note[:200]}) + "\n")
out.close()
print("missing", missing, "extra", sorted(set(F) - {int(r['id']) for r in rows}))
