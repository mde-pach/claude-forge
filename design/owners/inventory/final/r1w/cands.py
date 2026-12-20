import json
C=[]
d=json.load(open('../sweep-r1-0.json'))
for j,x in enumerate(d['findings']): x=dict(x); x['cid']=f"a{j:02d}"; x['src']=f"final/sweep-r1-0:F{j}"; C.append(x)
d=json.load(open('../sweep-r1-1.json'))
for j,x in enumerate(d['candidates']): x=dict(x); x['cid']=f"b{j:02d}"; x['src']=f"final/sweep-r1-1:C{j}"; C.append(x)
d=json.load(open('../sweep-r1-2.json'))
for j,x in enumerate(d['findings']): x=dict(x); x['cid']=f"c{j:02d}"; x['src']=f"final/sweep-r1-2:F{j}"; C.append(x)
json.dump(C,open('cands.json','w'),indent=1)
print(len(C))
