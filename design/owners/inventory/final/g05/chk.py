exec(open('gather.py').read().split("# p1 findings")[0])
d=json.load(open('fam/g05-servers.json'))
for i,x in enumerate(d['findings']):

    p=place(x.get('at',''))
    if not p: print('UNPLACED F%d'%i,x['code'],x['at'],x['what'][:120])
    elif not cn(p[1]): print('OTHER F%d'%i,x['code'],x['at'],'->',p[1][:60],canon.get(p[1],('?','?'))[1] if p[1] else '')
