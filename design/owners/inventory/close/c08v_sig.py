import json,re,os
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
items=[json.loads(l) for l in open('c08-api.items.jsonl')]
for it in items:
    if it['verdict'] not in('unused','unused-reexport'): continue
    kind=it['item'].split(' (')[1].rstrip(')')
    if kind not in('struct','enum','trait','type','pub use'): continue
    path=it['item'].split(' (')[0]; parts=path.split('::'); crate=parts[0].replace('_','-'); n=parts[-1]
    if not n[0].isupper(): continue
    hits=[]
    for dp,dn,fn in os.walk(root+'crates/'+crate+'/src'):
        for f in fn:
            if not f.endswith('.rs'): continue
            p=os.path.join(dp,f)
            intest=False
            for i,l in enumerate(open(p),1):
                if '#[cfg(test)]' in l: intest=True
                if intest: continue
                if re.search(r'^\s*pub \w+: .*\b'+n+r'\b',l) or re.search(r'^\s*pub fn .*\b'+n+r'\b',l) or re.search(r'^\s{4}[A-Z]\w*\((?:[^)]*\b)?'+n+r'\b',l) or re.search(r'^\s{4}[A-Z]\w* \{.*\b'+n+r'\b',l):
                    hits.append(f"{p[len(root):]}:{i}: {l.strip()[:90]}")
    if hits: print(it['item'],it['verdict'],'|',hits[:3])
