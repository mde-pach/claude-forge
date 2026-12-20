import json,sys
L=[json.loads(l) for l in open('final/ledger-g04-tools.jsonl')]
sm=json.load(open('final/g04w/specmap.json'))
o=open('final/g04w/compact.txt','w')
for r in L:
    if r['concept'] in sm: continue
    o.write(f"\n## {r['concept']} [{r['status']}] own={r['owner_now']}\n")
    o.write("   I "+'; '.join(f"{i['at']} {i['kind']}" for i in r['implementations'])+"\n")
    for x in r.get('cross_refs',[]): o.write(f"   X {x}\n")
    for x in r['differences']: o.write(f"   D {x['input'][:110]} => {' | '.join(x['answers'])[:200]}\n")
    for f in r['findings']:
        o.write(f"   F {f['code']} {f['severity']} {f['at']} o={len(f['others'])} in={'Y' if f.get('input') else '-'} | {f['what'][:130]}\n")
