import json,re,os,glob,collections
REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
G=json.load(open('final/g01w/gathered.json'))
CM=json.load(open('close/codes-map.json'))
VOC=set('DUP DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())|{'INV%d'%i for i in range(1,9)}|{'DR%d'%i for i in range(1,17)}
KINDS={'owner','delegate','copy','local','glue','dead','test'}
LAYER={'forge-core':0,'forge-packs':1,'forge-model':2,'forge-guard':2,'forge-sdk':3,'forge-ecosystems':3,'forge-extensions':3,'forge-tools':4,'forge-services':4,'forge-check':4,'forge-capabilities':4,'forge-apply':4,'forge-app':5,'forge-launcher':5,'forge-cli':6,'forge-tests':9}
_filecache={}
def lines(p):
    if p not in _filecache:
        try: _filecache[p]=open(os.path.join(REPO,p),errors='replace').read().split('\n')
        except Exception: _filecache[p]=None
    return _filecache[p]
def normpath(p):
    p=p.strip().strip('`').lstrip('./')
    p=os.path.normpath(p) if p else p
    return p
ITEM=re.compile(r'^\s*(pub(\([^)]*\))?\s+)?(async\s+|const\s+|unsafe\s+)*(fn|struct|enum|trait|type|const|static|impl|mod)\b')
def resolve(p,l):
    """resolve path:line to the line of the enclosing item"""
    L=lines(p)
    if L is None or l is None or not p.endswith('.rs'): return l
    l=int(l)
    if l<1 or l>len(L): return l
    for i in range(l-1,-1,-1):
        if ITEM.match(L[i]) and not L[i].lstrip().startswith('//'):
            return i+1
    return l
PATH=re.compile(r'((?:crates|packs|spec|docs|scripts|design|python|npm|schemas|install|xtask|ARCHITECTURE|clippy|Cargo)[\w./@+-]*)(?::(\d+))?')
def parse_impl(s):
    m=PATH.search(s)
    if not m: return None
    p=normpath(m.group(1)); l=m.group(2)
    k='copy'
    km=re.search(r'\((owner|delegate|copy|local|glue|dead|test|consumer|caller|user)\b',s)
    if km: k=km.group(1)
    if k in('consumer','caller','user'): k='delegate'
    return p,(int(l) if l else None),k
def at(p,l): return '%s:%d'%(p,l) if l else p
SPECLINE={}
for f in glob.glob(REPO+'/spec/*.md'):
    for i,t in enumerate(open(f),1):
        for m in re.finditer(r'\*\*(\d\d\.\d+)\*\*',t):
            SPECLINE.setdefault(m.group(1),'spec/%s:%d'%(os.path.basename(f),i))
def norm_finding(f,concept,family):
    code=f.get('code','')
    code=CM.get(code,code)
    a=f.get('at') or (('%s:%s'%(f['file'],f['line'])) if f.get('file') and f.get('line') else f.get('file',''))
    a=a.strip()
    m=re.match(r'^(.*?):(\d+)',a)
    a=('%s:%s'%(normpath(m.group(1)),m.group(2))) if m else normpath(a)
    others=[]
    for o in f.get('others') or []:
        mm=re.match(r'^(.*?):(\d+)',o.strip())
        others.append(('%s:%s'%(normpath(mm.group(1)),mm.group(2))) if mm else normpath(o))
    out={'code':code,'family':f.get('family') or family,'concept':concept,'at':a,'others':others,
         'what':f.get('what') or f.get('summary',''),'evidence':f.get('evidence',''),'severity':f.get('severity','smell'),
         'input':f.get('input',''),'verdict':'confirmed'}
    if f.get('gap'): out['gap']=f['gap']
    return out
json.dump({'SPECLINE':SPECLINE},open('final/g01w/specline.json','w'))
