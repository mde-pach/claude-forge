import json,sys
exec(open('clusters.py').read())
raws=[l.rstrip('\n') for l in open('list.txt') if l.strip()]
assign={}
bad=[]
for name,(d,rs) in C.items():
    for r in rs:
        if r.startswith('^'):
            hits=[x for x in raws if x.startswith(r[1:])]
        else:
            hits=[x for x in raws if x.lower()==r.lower()]
        if not hits: bad.append((name,r))
        for h in hits:
            if h in assign and assign[h]!=name: print('DOUBLE',h,'|',assign[h],'|',name)
            assign[h]=name
for b in bad: print('NOMATCH',b)
left=[x for x in raws if x not in assign]
print('assigned',len(assign),'left',len(left),'canon',len(C))
if len(sys.argv)>1:
    for x in left: print(x)
json.dump(assign,open('assign.json','w'))
