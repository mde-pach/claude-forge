import json, sys
sys.path.insert(0, '.')
from t21_fns import F, TYPES
base = '/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
rows = [l.rstrip('\n').split('\t') for l in open(base + 'lists/t21.tsv')][1:]
out = []
for r in rows:
    i = int(r[0]); file, line, label = r[1], int(r[2]), r[4]
    concept, kind, same, rules, note = F[i]
    fam = 'tests' if label.startswith('s09_') or label.startswith('s10_') or label.startswith('s12_') else 'test-harness'
    out.append({"id": i, "label": label, "file": file, "line": line, "concept": concept, "family": fam,
                "kind": kind, "same_as": same, "rules": rules, "note": note[:200]})
for name, file, line, concept, kind, same, note in TYPES:
    out.append({"type": name, "file": file, "line": line, "concept": concept,
                "family": "test-harness",
                "kind": kind, "same_as": same, "note": note[:200]})
missing = [int(r[0]) for r in rows if int(r[0]) not in F]
extra = [k for k in F if k not in {int(r[0]) for r in rows}]
with open(base + 'p1/t21.jsonl', 'w') as f:
    for o in out:
        f.write(json.dumps(o, ensure_ascii=False) + '\n')
print(len(rows), len(out), 'missing', missing, 'extra', extra)
long = [o.get('id', o.get('type')) for o in out if len(o['note']) >= 200]
print('truncated notes', long)
