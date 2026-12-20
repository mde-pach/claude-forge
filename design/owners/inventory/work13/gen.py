import json, re, sys, os
sys.path.insert(0, os.path.dirname(__file__))
from funcs import F
from types_ import T
from findings import FINDINGS
R = "/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/"
INV = "/private/tmp/claude-503/s/086674814698/scratchpad/inv/"
rows = [l.rstrip("\n").split("\t") for l in open(INV+"lists/p13.tsv")][1:]
out = []
for r in rows:
    i = int(r[0]); c = F[i]
    out.append(dict(id=i, label=r[4], file=r[1], line=int(r[2]), concept=c[0], family=c[1], kind=c[2], same_as=c[3], rules=c[4], note=c[5][:200]))
src = {}
def lines(f):
    if f not in src: src[f] = open(R+"crates/forge-packs/src/model/"+f).read().split("\n")
    return src[f]
warn = []
for f, ln, name, concept, fam, kind, same, note in T:
    base = name.split(" ")[0]
    if base == "Step::ORDER":
        pat = re.compile(r"^\s*(pub(\([a-z]+\))?\s+)?const ORDER\b")
    elif base == "Sealed":
        pat = re.compile(r"^\s*(pub(\([a-z]+\))?\s+)?trait Sealed\b")
    else:
        pat = re.compile(r"^\s*(pub(\([a-z]+\))?\s+)?(struct|enum|trait|type)\s+" + re.escape(base) + r"\b")
    L = lines(f)
    cands = [k+1 for k, t in enumerate(L) if pat.search(t)]
    if base == "CodeKind": cands = [k+1 for k, t in enumerate(L) if "CodeKind" in t and ("enum" in t or "macro" in t or "kinds!" in t)] or cands
    if not cands:
        warn.append(f"no def {f} {name}"); real = ln
    else:
        real = min(cands, key=lambda x: abs(x-ln))
        if len(cands) > 1: warn.append(f"multi {f} {name} {cands} -> {real}")
    out.append(dict(type=name, file="crates/forge-packs/src/model/"+f, line=real, concept=concept, family=fam, kind=kind, same_as=same, note=note[:200]))
with open(INV+"p1/p13.jsonl", "w") as o:
    for x in out: o.write(json.dumps(x)+"\n")
with open(INV+"p1/p13.findings.jsonl", "w") as o:
    for x in FINDINGS: o.write(json.dumps(x)+"\n")
print("\n".join(warn))
# check finding anchors
for x in FINDINGS:
    for a in [x["at"]] + x["others"]:
        m = re.match(r"(.+\.(rs|md|yaml)):(\d+)$", a)
        if not m: continue
        p, n = m.group(1), int(m.group(3))
        try: t = open(R+p).read().split("\n")[n-1]
        except Exception as e: t = f"ERR {e}"
        print(f"{x['code']:5} {a} | {t.strip()[:110]}")
