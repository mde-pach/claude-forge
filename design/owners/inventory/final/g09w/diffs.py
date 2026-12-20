import re
SAME=re.compile(r"^\s*(identical|bytes agree today|agree today|same fields|same text|byte-for-byte identical|legitimately different steps|opening identical|identical rule|identical map|identical request|identical bodies|identical min|same meaning|clamping .* agrees|ServerName has no lsp variant|'\{project\}' spelled|type_tools dedup)",re.I)
OVR={}
try:
    exec(open('ovr.py').read())
except FileNotFoundError: pass
def split_colon(s):
    q=None
    for i,ch in enumerate(s):
        if ch in "'\"`" :
            q=None if q==ch else (ch if q is None else q)
        elif ch==':' and q is None and i+1<len(s) and s[i+1]==' ': return s[:i],s[i+2:]
    return None
def conv(d):
    d=str(d).strip()
    for k,v in OVR.items():
        if d.startswith(k): return v
    if SAME.match(d): return None
    sp=split_colon(d)
    if not sp: return {'input':d,'answers':[]}
    i,a=sp
    return {'input':i.strip(),'answers':[x.strip() for x in re.split(r';\s+',a) if x.strip()]}
