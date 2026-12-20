import json,sys
sys.path.insert(0,'.')
from ov_spec import SPEC
from ov_code import OV
out={}
for c,(own,dels) in SPEC.items():
    d={'impl_set':{},'sources':['spec citations: code citing the item number, read (g04 final)']}
    if own: d['impl_set'][own]='owner'; d['owner_now']=own
    else: d['keep_no_owner']=True
    for x in dels: d['impl_set'][x]='delegate'
    out[c]=d
for c,v in OV.items():
    if c in out:
        for k,val in v.items():
            if isinstance(val,dict) and isinstance(out[c].get(k),dict): out[c][k].update(val)
            elif isinstance(val,list) and isinstance(out[c].get(k),list): out[c][k]+=val
            else: out[c][k]=val
    else: out[c]=v
json.dump(out,open('overrides.json','w'),indent=1)
print(len(out))
