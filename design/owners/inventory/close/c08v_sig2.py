import json,re,os,collections
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
items=[json.loads(l) for l in open('c08-api.items.jsonl')]
ver=collections.defaultdict(set)
for it in items:
    p=it['item'].split(' (')[0]; ver[(p.split('::')[0],p.split('::')[-1])].add(it['verdict'])
for it in items:
    if it['verdict']!='unused': continue
    kind=it['item'].split(' (')[1].rstrip(')')
    if kind not in('struct','enum','trait','type'): continue
    path=it['item'].split(' (')[0]; parts=path.split('::'); cr=parts[0]; crate=cr.replace('_','-'); n=parts[-1]
    out=[]
    for dp,dn,fn in os.walk(root+'crates/'+crate+'/src'):
        for f in fn:
            if not f.endswith('.rs'): continue
            p=os.path.join(dp,f); L=open(p).read().split('\n')
            stop=next((i for i,l in enumerate(L) if l.startswith('#[cfg(test)]')),len(L))
            for i in range(stop):
                l=L[i]
                if not re.search(r'\b'+n+r'\b',l): continue
                if not (re.search(r'^\s+pub \w+: ',l) or re.search(r'^\s*pub (const )?fn ',l) or re.search(r'^\s{4}[A-Z]\w*[({]',l) or re.search(r'^\s+\$\(.*pub \$field',l)): continue
                if re.search(r'^pub (const )?fn ',l):
                    m=re.search(r'pub (?:const )?fn (\w+)',l); cont=m.group(1)
                else:
                    cont=None
                    for j in range(i-1,-1,-1):
                        m=re.match(r'^(?:pub(?:\([a-z]+\))? )?(?:struct|enum) (\w+)|^impl(?:<[^>]*>)?\s+(?:[\w:<>\', ]+ for )?(\w+)',L[j])
                        if m: cont=m.group(1) or m.group(2); 
                        if m: break
                if cont and cont!=n and (ver.get((cr,cont),set()) & {'used','signature-only'}):
                    out.append(f"{p[len(root):]}:{i+1} [{cont}] {l.strip()[:80]}")
    if out: print(path,'|',out[:3])
