import json,re,os,glob,collections
from _f4_lib import *
os.chdir(REPO)
# ---------- scopes ----------
def all_rs(): return glob.glob('crates/**/*.rs',recursive=True)
RS=all_rs()
PROD=[p for p in RS if not (p.startswith('crates/forge-tests/') or '/tests/' in p)]
TESTS=[p for p in RS if p not in PROD]
PACKS=glob.glob('packs/**/*.yaml',recursive=True)+glob.glob('packs/**/*.yml',recursive=True)+glob.glob('packs/**/*.json',recursive=True)
DOCS=glob.glob('spec/**/*.md',recursive=True)+[p for p in glob.glob('docs/**/*.*',recursive=True) if p.endswith(('.md','.mdx','.astro','.ts','.mjs')) and '/node_modules/' not in p]+glob.glob('*.md')
OTHER=[p for p in glob.glob('tests/**/*',recursive=True) if os.path.isfile(p)]+glob.glob('scripts/**/*.py',recursive=True)+glob.glob('.github/**/*.yml',recursive=True)+['install.sh']+glob.glob('npm/**/*.js',recursive=True)+glob.glob('python/**/*.py',recursive=True)
CARGO=glob.glob('crates/*/Cargo.toml')+['Cargo.toml']
SCOPES={'cargo':CARGO,'product':PROD,'tests':TESTS,'packs':PACKS,'docs':DOCS,'other':OTHER}
SCOPE_EXPR={'cargo':'glob.glob("crates/*/Cargo.toml")','product':'rust_files()','tests':'[p for p in rust_files(True) if p.startswith("crates/forge-tests/") or "/tests/" in p]',
 'packs':'pack_item_lines()  # packs/**/*.y*ml, each file read up to its top-level `tests:` key','docs':'glob.glob("spec/**/*.md", recursive=True) + glob.glob("docs/**/*.md*", recursive=True) + glob.glob("docs/**/*.astro", recursive=True) + glob.glob("*.md")',
 'other':'["install.sh"] + glob.glob("tests/**/*", recursive=True) + glob.glob("scripts/**/*.py", recursive=True) + glob.glob(".github/**/*.yml", recursive=True)'}
def scope_of(p):
    if p.startswith('crates/'): return 'tests' if p in TESTS or p.startswith('crates/forge-tests/') or '/tests/' in p else 'product'
    if p.startswith('packs/'): return 'packs'
    if p.startswith(('spec','docs')) or p.endswith('.md'): return 'docs'
    return 'other'
# ---------- owner ----------
def find_role(name):
    g=glob.glob(f'packs/**/roles/{name}.yaml',recursive=True); return g[0] if g else None
def owner_prefix(r):
    o=r.get('owner_should') or ''
    m_=re.search(r'((?:crates|packs|spec|docs|scripts|schemas)/[\w./-]+?)(?::\d+)?(?=[\s,;)`\'"]|$)',o)
    if m_: return m_.group(1).rstrip('.'),'owner_should'
    m_=re.search(r'\bforge[-_](\w+)((?:::\w+)*)',o)
    if m_:
        crate='crates/forge-'+m_.group(1).replace('_','-')
        segs=[s for s in m_.group(2).split('::') if s]
        # stop at first CamelCase (type) segment
        mods=[]
        for s in segs:
            if s[0].isupper(): break
            mods.append(s)
        if crate=='crates/forge-tests':
            base=crate+'/src'
        else: base=crate+'/src'
        p=base+('/'+'/'.join(mods) if mods else '')
        # if the module is a file in a dir, keep prefix (matches x.rs and x/)
        if os.path.isdir(crate): return p,'owner_should'
    m_=re.search(r'\brole[s]? `?@?([\w-]+)',o)
    if m_:
        f=find_role(m_.group(1))
        if f: return f,'owner_should'
        return f'packs/<pack>/roles/{m_.group(1)}.yaml','owner_should(new role)'
    on=r.get('owner_now') or ''
    m_=re.match(r'^((?:crates|packs|spec|docs|scripts)/[^:\s]+)',on)
    if m_: return m_.group(1),'owner_now'
    for i in r['implementations']:
        if i['kind']=='owner':
            return re.match(r'^([^:]+)',i['at']).group(1),'impl owner'
    return None,None
# ---------- tokens ----------
STOP=set('''to_string unwrap clone iter map collect into push format Some None Ok Err Self String Vec Option Result len is_empty as_str join
Path PathBuf contains starts_with ends_with get insert from new default with as_ref and_then unwrap_or filter any all find next trim
split lines description severity scope files when enforce rule pattern kind any-of all-of not inside has regex message fix hint
true false pub fn let mut use crate super impl struct enum match return self for while loop else const static mod type where
expect write writeln println eprintln vec Box Arc display to_owned borrow display json value Value text name path dir file
tests test assert assert_eq assert_ne description: severity: error warning info review tools language'''.split())
def window(p,n,size):
    L=lines(p) or []
    if n<=1:
        out=[]
        for l in L:
            if re.match(r'^tests:',l): break
            if re.match(r'\s*(-\s*)?(description|hint|message|note|why|reason|title|summary)\s*:',l) or l.strip().startswith('#'): continue
            out.append(l)
        return out
    return L[n-1:n-1+size]
def tokens(text_lines, yaml):
    out=set()
    for t in text_lines:
        for s in re.findall(r'"((?:[^"\\]|\\.){4,80})"',t): out.add(('lit',s))
        for s in re.findall(r"'((?:[^'\\]|\\.){4,80})'",t): out.add(('lit',s))
        if yaml:
            for s in re.findall(r'(?:^|[\s\[,{:])((?:\*\*/|\./|!)?[\w.*/@-]*[./*@][\w.*/@-]+)',t):
                if len(s)>=5: out.add(('lit',s))
            mm=re.match(r'\s*-\s+([\w.@/-]{4,})\s*$',t)
            if mm: out.add(('lit',mm.group(1)))
        else:
            for s in re.findall(r'\.(\w{4,})\(',t): out.add(('meth',s))
            for s in re.findall(r'\b((?:\w+::)*\w{4,})\s*\(',t):
                if not s.startswith(('fn ','if','while')): out.add(('call',s.split('::')[-1] if s.count('::')<1 else '::'.join(s.split('::')[-2:])))
            for s in re.findall(r'\b([A-Z][A-Z0-9_]{3,})\b',t): out.add(('const',s))
            for s in re.findall(r'\b([A-Z][a-z]\w{3,})\b',t): out.add(('type',s))
            for s in re.findall(r'\.(\w+\(\)\.\w+)\(',t): out.add(('chain',s))
    return {t for t in out if t[1] not in STOP and t[1].strip(' .*/!@-') and not re.fullmatch(r'[\d.\s]+',t[1])}
def tok_regex(t):
    k,s=t
    if k=='lit': return re.escape(s.replace('\\"','"'))
    if k in('meth',): return r'\.'+s+r'\('
    if k=='chain': return r'\.'+re.escape(s)+r'\('
    if k=='call': return r'\b'+re.escape(s)+r'\s*\('
    return r'\b'+s+r'\b'
def count(rx,scopes,allowed):
    c=re.compile(rx); hits=[]
    for sc in scopes:
        for p in SCOPES[sc]:
            if allowed and p.startswith(allowed): continue
            L=lines(p) or []
            for i,l in enumerate(L,1):
                if c.search(l): hits.append(f'{p}:{i}')
    return hits
def derive(r,owner):
    sites=[]
    for i in r['implementations']:
        if i['kind'] in('delegate',): continue
        p,n,t=site(i['at'])
        if t is None: continue
        if owner and p.startswith(owner): continue
        sites.append((p,n))
    sites=list(dict.fromkeys(sites))
    if not sites: return None
    scopes=sorted({scope_of(p) for p,n in sites})
    tsite={}
    for p,n in sites:
        yaml=p.endswith(('.yaml','.yml','.json','.md','.sh','.py'))
        tsite[(p,n)]=tokens(window(p,n,1 if yaml and n>1 else 8),yaml)
    cov=collections.Counter(t for ts in tsite.values() for t in ts)
    cands=sorted(cov.items(),key=lambda kv:(-kv[1],-len(kv[0][1])))[:40]
    best=None
    for t,cv in cands:
        if cv < (2 if len(sites)>=2 else 1): break
        rx=tok_regex(t)
        try: hits=count(rx,scopes,owner)
        except re.error: continue
        if not hits: continue
        lim=3*len(sites)+6
        if len(hits)>lim: continue
        files={h.rsplit(':',1)[0] for h in hits}
        sitefiles={p for p,n in sites}
        prec=len(files&sitefiles)/len(files)
        score=(cv, prec, -len(hits))
        if best is None or score>best[0]: best=(score,t,rx,hits,cv)
    if not best: return {'sites':sites,'scopes':scopes}
    return {'sites':sites,'scopes':scopes,'tok':best[1],'rx':best[2],'hits':best[3],'cov':best[4]}
