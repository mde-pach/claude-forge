import json,sys,re
i=json.load(open('work_n09/info.json'))
pat=re.compile(sys.argv[1],re.I)
for k in sorted(i,key=str.lower):
  if pat.search(k): print(f"* {k[:90]} | {' ; '.join(i[k]['loc'][:3])[:200]} | {i[k]['note'][:120]}")
