import yaml,glob,json,collections,sys
cnt=collections.defaultdict(set)
def walk(n,path,f):
    if isinstance(n,(dict,list)):
        s=json.dumps(n,sort_keys=True)
        if len(s)>=int(sys.argv[1]): cnt[(path,s)].add(f)
        it = n.items() if isinstance(n,dict) else enumerate(n)
        for k,v in it:
            walk(v, path+'/'+(k if isinstance(k,str) else '#'), f)
for p in glob.glob('packs/**/*.yaml',recursive=True):
    try: d=yaml.load(open(p),Loader=yaml.BaseLoader)
    except Exception as e: print('ERR',p,e); continue
    walk(d,'',p)
rows=sorted(((len(v),k,v) for k,v in cnt.items() if len(v)>=int(sys.argv[2])),reverse=True)
for n,(path,s),v in rows:
    print(n,path,s[:300]); print('   ',sorted(v)[:6])
