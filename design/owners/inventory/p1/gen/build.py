import json, csv, sys
sys.path.insert(0, '.')
from funcs import F
from types_ import T
F[244] = ("session run (after-edit, turn-end)", "tool-run", "owner", [], [], "net policy chosen by asked kind inline; composes forge-check ready()")
rows = list(csv.DictReader(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/lists/p01.tsv'), delimiter='\t'))
out = []
for r in rows:
    i = int(r['id'])
    c, fam, kind, same, rules, note = F[i]
    out.append({"id": i, "label": r['label'], "file": r['file'], "line": int(r['line']), "concept": c, "family": fam, "kind": kind, "same_as": same, "rules": rules, "note": note[:200]})
fix = {"crates/forge-check/src/lib.rs": None}
for (name, f, line, c, fam, kind, same, note) in T:
    same = [s for s in same]
    if name == "OutsideArea": same = ["crates/forge-sdk/src/action.rs:58"]
    if name == "TurnBase": same = ["crates/forge-check/src/change.rs:27"]
    if name == "RunVerdict": same = ["crates/forge-check/src/policy.rs:162"]
    if name == "Planning": same = ["crates/forge-app/src/project.rs:81"]
    if name == "ToolsConfigured": same = ["crates/forge-app/src/wiring.rs:364"]
    if name == "POST_TOOL_TIMEOUT": same = ["crates/forge-app/src/host/hooks.rs:62"]
    out.append({"type": name, "file": "crates/forge-app/src/hook/" + f, "line": line, "concept": c, "family": fam, "kind": kind, "same_as": same, "note": note[:200]})
with open('../p01.jsonl', 'w') as fh:
    for o in out:
        fh.write(json.dumps(o, ensure_ascii=False) + "\n")
ids = [o['id'] for o in out if 'id' in o]
tsv = [int(r['id']) for r in rows]
print(len(ids), len(set(ids)), len(tsv), set(tsv) - set(ids), [i for i in ids if ids.count(i) > 1][:5], len(out) - len(ids))
