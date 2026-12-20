import os,re,json,collections
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'; os.chdir(R)
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08'
items=json.load(open(D+'/items.json')); used=json.load(open(D+'/used.json')); via=json.load(open(D+'/via.json'))
cr=lambda c:c.replace('-','_')
FAM={'forge-app':'hooks-session','forge-apply':'apply-writing','forge-capabilities':'capabilities','forge-check':'tool-run','forge-core':'other','forge-ecosystems':'ecosystems','forge-extensions':'extensions','forge-guard':'guard-commands','forge-launcher':'other','forge-model':'conditions-plan','forge-packs':'packs-loading-model','forge-sdk':'sdk','forge-services':'servers','forge-tests':'test-harness','forge-tools':'tool-run'}
table={}
for it in items: table.setdefault((cr(it['crate']),tuple(it['mod']+[it['name']])),[]).append(it['id'])
def path(it): return cr(it['crate'])+'::'+'::'.join(it['mod']+[it['name']])
def origin(it,depth=0):
    if it['kind']!='use' or depth>6: return (it['crate'],tuple(it['mod']+[it['name']]))
    if it.get('resolves'): return origin(items[it['resolves'][0]],depth+1)
    if it.get('ext'):
        t=it['ext']; ids=table.get((t[0],tuple(t[1:])))
        if ids: return origin(items[ids[0]],depth+1)
        return (t[0].replace('_','-'),tuple(t[1:]))
    return (it['crate'],tuple(it.get('abs',it['target'])))
out=[];vis=collections.defaultdict(list);verd=collections.Counter()
for it in items:
    us=used[str(it['id'])]; c=it['crate']
    ext=[u for u in us if u[0]!=c]
    own=[u for u in us if u[0]==c]
    ev=f"{it['file']}:{it['line']} `{it['text'][:140]}`"
    def summ(L):
        cc=collections.Counter(f"{u[0]}({u[1]})" for u in L)
        files=sorted(set(u[2] for u in L))
        return ', '.join(f'{k}x{v}' for k,v in sorted(cc.items()))+'; e.g. '+', '.join(files[:3])
    viav=[u[3] for u in us if len(u)>3]
    if it['kind']=='use-glob':
        v='glob-reexport'; why=f"pub use glob of {'::'.join(it['target'])}: every pub item there is re-exported; judged per item of the target module"
    elif ext:
        v='used'; why='users in other crates: '+summ(ext)+(f" (some through re-export {sorted(set(viav))[:2]})" if viav else '')
    elif own and c=='forge-tests':
        v='used'; why='users in its own test/bin targets (separate crates of the harness): '+summ(own)
    elif own:
        v='own-tests-only'; why='no other crate names it; only the crate\'s own '+summ(own)+' target uses it: pub only for that test (INV8 tests through the binary)'
        vis[(c,it['file'])].append(it)
    elif it['kind'] in ('struct','enum','trait','type','fn','const','static','use') and f"{c}|{it['name'] if it['kind']!='use' else it['target'][-1]}" in via:
        o,f,l=via[f"{c}|{it['name'] if it['kind']!='use' else it['target'][-1]}"]
        v='signature-only'; why=f"no other crate names it, but it is exposed through the public signature of `{o}` ({f}:{l}), which other crates use: must stay pub"
        if it['kind']=='use':
            # a re-export nobody names: the item stays pub through signature, the re-export path itself is unused
            v='unused-reexport'; why=f"no other crate names this re-export path; the item stays reachable through `{o}` ({f}:{l}), so the re-export adds a path nobody uses"
            vis[(c,it['file'])].append(it)
    else:
        v='unused'; why='no use in any other crate, its tests/ targets or bins (path, use-tree, alias and glob search, incl. glob re-exports via local modules)'
        vis[(c,it['file'])].append(it)
    verd[v]+=1
    out.append(dict(item=path(it)+(' (pub use)' if it['kind']=='use' else f" ({it['kind']})"),verdict=v,why=why,evidence=ev))
# dedupe item keys
cnt=collections.Counter(o['item'] for o in out)
for o,it in zip(out,items):
    if cnt[o['item']]>1: o['item']+=f" @{it['file']}:{it['line']}"
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c08-api.items.jsonl','w') as fh:
    for o in out: fh.write(json.dumps(o)+'\n')
print(verd)
# findings
F=[]
for (c,f),L in sorted(vis.items()):
    L=sorted(L,key=lambda x:x['line'])
    names=', '.join(('::'.join(x['mod']+[x['name']]))+('' if x['kind']!='use' else ' (re-export)') for x in L)
    kinds=collections.Counter(x['kind'] for x in L)
    owntest=[x for x in L if used[str(x['id'])]]
    what=f"{len(L)} pub item(s) of {cr(c)} named by no other crate: {names}."
    if owntest: what+=f" Of these, {', '.join(x['name'] for x in owntest)} are named only by {c}'s own tests/ target."
    what+=" They should be pub(crate) or private (or removed if the crate does not use them either)."
    F.append(dict(code='VIS',family=FAM[c],concept=f"public surface of {c}",at=f"{L[0]['file']}:{L[0]['line']}",others=sorted(set(f"{x['file']}:{x['line']}" for x in L[1:])-{f"{L[0]['file']}:{L[0]['line']}"}),what=what,evidence=L[0]['text'][:200],severity='smell',input='',verdict='confirmed',gap='G8'))
json.dump([ (c,f,len(L)) for (c,f),L in sorted(vis.items())],open(D+'/visgroups.json','w'))
json.dump(F,open(D+'/visF.json','w'))
print(len(F), sum(len(L) for L in vis.values()))
