import json,sys,re,linecache
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
b=json.load(open('bundles.json')); x=json.load(open('specidx.json'))
def encl(at):
    f,l=at.rsplit(':',1); l=int(l)
    for i in range(l,max(0,l-200),-1):
        s=linecache.getline(R+f,i)
        m=re.match(r'\s*(pub(\([^)]*\))?\s+)?(async\s+)?(fn|struct|enum|const|static|impl|trait|mod|type)\s+([A-Za-z_0-9<>&\' ]+)',s)
        if m and i<=l: return '%s %s@%d'%(m.group(4),m.group(5).split('<')[0].strip()[:40],i)
    return '?'
keys=sorted(b)
lo,hi=int(sys.argv[1]),int(sys.argv[2])
for k in keys[lo:hi]:
    v=b[k]
    print('##',k,'| rows',len(v['rows']),'multi',len(v['multi']),'F',len(v['findings']),'spec',v['spec'])
    print('  def:',v['def'][:220])
    for it in v['spec']:
        for a in x['src'].get(it,[])[:8]:
            print('   S',it,a.replace('crates/',''),encl(a),'|',linecache.getline(R+a.rsplit(':',1)[0],int(a.rsplit(':',1)[1])).strip()[:110])
        t=x['tests'].get(it,[])
        if t: print('   T',it,len(t),t[0].replace('crates/forge-tests/tests/',''))
    for r in v['rows']: print('   R',r['at'],r['kind'],r['label'])
    for s,_ in v['impl']: print('   I',s)
    for m,s in v['multi']: print('   M',s,'ref' if m.get('_ref') else '',m.get('implementations'),'| on',m.get('owner_now','')[:100])
    for f in v['findings']: print('   F',f.get('code'),f.get('severity'),f.get('at'),'|',(f.get('what') or '')[:120])
