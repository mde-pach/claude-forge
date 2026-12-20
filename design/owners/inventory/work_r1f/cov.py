import json,re,sys,collections
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
idx=json.load(open(B+'work_r1f/idx.json'))
ref=re.compile(r'((?:crates|packs|tests|spec|docs|scripts|design|xtask|\.github)[\w/.\-]*?\.(?:rs|yaml|yml|md|toml|sh|py))(?::(\d+))?')
f=sys.argv[1]; sel=sys.argv[2] if len(sys.argv)>2 else None
cands=json.load(open(B+'conv/'+f))['candidates']
rng=range(len(cands)) if not sel else [int(x) for x in sel.split(',')]
for i in rng:
    c=cands[i]
    print(f'=== [{i}] {c["concept"]} | {c["severity"]}')
    for imp in c['implementations']:
        rs=[(m.group(1),int(m.group(2)) if m.group(2) else None) for m in ref.finditer(imp)]
        hits=[]
        for (cf,cl) in rs:
            for j,(s,cn,tt,refs) in enumerate(idx):
                if s.endswith(':concept'): continue
                if any(rf==cf and (cl is None or rl is None or abs(rl-cl)<=6) for rf,rl in refs):
                    hits.append(f'{s}:{cn[:50]}')
        print('  ',imp[:110],'\n      ->',len(hits),'; '.join(hits[:4]))
