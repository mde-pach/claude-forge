import json,sys
f,pat=sys.argv[1],sys.argv[2]
d=json.load(open(f))
def walk(x,path=""):
    if isinstance(x,dict):
        s=json.dumps(x)
        if pat in s and not any(pat in json.dumps(v) for v in x.values() if isinstance(v,(dict,list)) and len(json.dumps(v))<len(s)*0.9 and False):
            pass
        for k,v in x.items(): walk(v,path+"/"+str(k))
    elif isinstance(x,list):
        for i,v in enumerate(x):
            if isinstance(v,dict) and pat in json.dumps(v) and len(json.dumps(v))<6000:
                print(path+f"[{i}]", json.dumps(v,indent=1)[:4000]); print("====")
            else: walk(v,path+f"[{i}]")
walk(d)
