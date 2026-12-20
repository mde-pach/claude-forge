import json
C=[]
for i,f in enumerate(['../sweep-r0-0.json','../sweep-r0-1.json','../sweep-r0-2.json']):
    d=json.load(open(f))
    for j,x in enumerate(d['findings']):
        x=dict(x); x['cid']=f"s{i}-{j:02d}"; C.append(x)
json.dump(C,open('cands.json','w'),indent=1)
print(len(C))
