import sys; sys.path.insert(0,'.')
from lib import *
recs,orph=load_ledger()
for pat in sys.argv[1:]:
    print('#####',pat)
    for r in recs:
        for x in r['findings']:
            t=x.get('at','')+' '+' '.join(x.get('others',[]) or [])
            if pat in t: print('  [%s] %s %s %s | %s'%(r['concept'][:50],x['code'],x['severity'],x['at'],x['what'][:150]))
        if any(pat in i.get('at','') for i in r['implementations']) and not r['findings']: print('  (impl, no findings) [%s] %s'%(r['concept'],r['status']))
