import glob,collections,re
STOP=set('a an the of to by for in on its it is as at and or with from that which what whether this one each be are'.split())
def stem(w):
  w=w.lower()
  for suf in ('ings','ing','ies','es','s','ed'):
    if len(w)>4 and w.endswith(suf): return w[:-len(suf)]
  return w
def toks(s):
  s=re.sub(r'^(spec:\s*|\d+\.\d+[a-z]?:\s*)','',s,flags=re.I)
  return frozenset(stem(w) for w in re.findall(r"[a-zA-Z0-9_]+",s) if w.lower() not in STOP)
def norm(s): return ' '.join(sorted(toks(s)))
rows=[]
for f in sorted(glob.glob('../names-g*.tsv')):
  g=f.split('names-')[1][:3]
  for l in open(f):
    p=l.rstrip('\n').split('\t'); rows.append((g,p[0],p[1],p[2]))
cg=collections.defaultdict(collections.Counter); cdef={}
for g,r,c,d in rows: cg[c][g]+=1; cdef.setdefault(c,d)
