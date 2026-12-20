import json,re,sys,collections
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
idx=json.load(open(B+'work_r1f/idx.json'))
ref=re.compile(r'((?:crates|packs|tests|spec|docs|scripts|design|xtask|\.github)[\w/.\-]*?\.(?:rs|yaml|yml|md|toml|sh|py))(?::(\d+))?')
f=sys.argv[1]; sel=sys.argv[2] if len(sys.argv)>2 else None
cands=json.load(open(B+'conv/'+f))['candidates']
rng=range(len(cands)) if not sel else [int(x) for x in sel.split(',')]
for i in rng:
    c=cands[i]
    t=json.dumps(c)
    crefs=[(m.group(1),int(m.group(2)) if m.group(2) else None) for m in ref.finditer(' '.join(c['implementations'])+' '+c.get('what',''))]
    score=collections.Counter()
    for j,(s,cn,tt,refs) in enumerate(idx):
        if s.endswith(':concept'): continue
        n=0
        for (cf,cl) in set(crefs):
            for (rf,rl) in refs:
                if rf==cf and (cl is None or rl is None or abs(rl-cl)<=6): n+=1;break
        if n: score[j]=n
    print(f'=== [{i}] {c["concept"]} | {c["severity"]} | nrefs={len(set(crefs))}')
    print('   ', c['what'][:400])
    for j,n in score.most_common(6):
        s,cn,tt,refs=idx[j]
        print(f'   -> {n} {s} :: {cn[:90]}')
