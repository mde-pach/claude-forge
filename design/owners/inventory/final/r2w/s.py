import json,sys,re
L=[json.loads(l) for l in open('../ledger.jsonl')]
pats=[re.compile(p,re.I) for p in sys.argv[1:]]
for k,r in enumerate(L):
    blob=json.dumps(r,ensure_ascii=False)
    if all(p.search(blob) for p in pats):
        print(f'#{k} {r["concept"]} ({r["status"]}) impl={[i["at"] for i in r["implementations"]][:6]}')
        for f in r['findings']:
            fb=json.dumps(f,ensure_ascii=False)
            if all(p.search(fb) for p in pats) or len(r['findings'])<=2:
                print('    F',f['code'],f['severity'],f['at'],f.get('others',[])[:4],'|',f['what'][:300])
