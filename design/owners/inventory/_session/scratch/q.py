import json,sys,re
L=[json.loads(l) for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl')]
mode=sys.argv[1]; pats=[re.compile(p,re.I) for p in sys.argv[2:]]
def m(s): return all(p.search(s) for p in pats)
for r in L:
    if mode in('f','a'):
        for i,f in enumerate(r.get('findings',[])):
            s=json.dumps(f,ensure_ascii=False)
            if m(s): print('F|',r['concept'],'|',f['code'],f['severity'],f['at'],'|',f['what'][:250],'| src',f.get('src') or f.get('sources'),'| input',f['input'][:150])
    if mode in('d','a'):
        for d in r.get('differences',[]):
            s=json.dumps(d,ensure_ascii=False)
            if m(s): print('D|',r['concept'],'|',r['status'],'|',s[:500])
    if mode in('i','a'):
        for d in r.get('implementations',[]):
            s=json.dumps(d,ensure_ascii=False)
            if m(s): print('I|',r['concept'],'|',r['status'],'|',s[:300])
    if mode=='c' and m(r['concept']): print('C|',r['concept'],'|',r['status'],r['owner_now'],'|',len(r['findings']),'f',len(r['differences']),'d')
