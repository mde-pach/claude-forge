import json,sys
it=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/sw21/items.json'))
idx={(o['file'],o['line']):o for o in it if o['kind']=='fn'}
for a in sys.argv[1:]:
    f,l=a.rsplit(':',1); f='crates/'+f if not f.startswith('crates/') else f
    o=idx.get((f,int(l)))
    if not o:
        # nearest
        c=[o for (ff,ll),o in idx.items() if ff==f and abs(ll-int(l))<=3]
        o=c[0] if c else None
    if not o: print('##',a,'NOT FOUND'); continue
    b=o['body'].split('\n')
    print(f"## {f}:{o['line']} ({o['impl']})"); print('\n'.join(b[:60]))
