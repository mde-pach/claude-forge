import sys; sys.path.insert(0,'.')
import lib
from lib import *
final=[json.loads(l) for l in open(B+'final/ledger.jsonl')]
lib.load_ledger=lambda: (final,[])
import importlib, account
importlib.reload(account)
from account import *
disp=json.load(open('disp.json'))
byc={r['concept']:r for r in recs}
def files_of(o):
    if not isinstance(o,dict): return set(os.path.normpath(m) for m in re.findall(r'((?:crates|packs|spec|docs|scripts|design)/[\w/.-]+\.\w+)',o))
    fs={norm_at(o.get('at'))[0]}|{norm_at(x)[0] for x in o.get('others',[]) or []}
    for im in o.get('implementations',[]) or []: fs.add(os.path.normpath(re.split(r'[: ]',str(im))[0]))
    return fs
final_status={}
for k,o in SRC.items():
    st=status[k]
    if isinstance(o["obj"],dict) and o["obj"].get("verdict")=="refuted": final_status[k]=("refuted","-","-","own verdict refuted"); continue
    if st[0]=='ref':
        direct=[e for e in ref[k] if not isinstance(e,tuple)]
        if direct: final_status[k]=('in record (src ref)',); continue
        rs=[byc[e[1]] for e in ref[k]]
        F=files_of(o['obj'])
        if any(norm_at(x.get('at'))[0] in F or any(norm_at(y)[0] in F for y in x.get('others',[]) or []) for r in rs for x in r['findings']):
            final_status[k]=('in record (record sources + same file)',); continue
        c=content(o['obj'])
        if c: final_status[k]=('in record (content)',); continue
    elif st[0]=='content': final_status[k]=('in record (content)',); continue
    if k in disp: final_status[k]=(disp[k][0],)+tuple(disp[k][1:]); continue
    final_status[k]=('UNACCOUNTED',)
print(collections.Counter(v[0] for v in final_status.values()))
for k,v in final_status.items():
    if v[0]=='UNACCOUNTED': print(k,str(SRC[k]['obj'])[:200])
json.dump(final_status,open('final_status.json','w'),indent=0)
