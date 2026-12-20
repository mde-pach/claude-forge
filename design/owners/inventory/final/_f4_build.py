import sys,json,re,os,collections
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/final')
from _f4_gen import *
from _f4_set import target,CONC,PLACE
CLIPPY=[(r'\bfs::read_to_string\b','std::fs::read_to_string','methods'),(r'\bfs::write\s*\(','std::fs::write','methods'),
 (r'\bfs::create_dir_all\b','std::fs::create_dir_all','methods'),(r'\bfs::rename\b','std::fs::rename','methods'),
 (r'\bfs::remove_file\b','std::fs::remove_file','methods'),(r'\bfs::remove_dir_all\b','std::fs::remove_dir_all','methods'),
 (r'\bfs::read_dir\b','std::fs::read_dir','methods'),(r'\bfs::read\s*\(','std::fs::read','methods'),(r'\bcanonicalize\s*\(','std::fs::canonicalize','methods'),
 (r'\bserde_json::from_str\b','serde_json::from_str','methods'),(r'\bserde_json::from_slice\b','serde_json::from_slice','methods'),
 (r'\bto_string_pretty\b','serde_json::to_string_pretty','methods'),(r'\bInstant::now\b','std::time::Instant::now','methods'),
 (r'\bthread::sleep\b','std::thread::sleep','methods'),(r'\bUnixStream::connect\b','std::os::unix::net::UnixStream::connect','methods'),
 (r'\bUnixListener::bind\b','std::os::unix::net::UnixListener::bind','methods'),(r'\bSha256\b','sha2::Sha256','types'),
 (r'\bDocumentMut\b','toml_edit::DocumentMut','types'),(r'\bprocess::exit\b','std::process::exit','methods'),
 (r'\bOpenOptions\b','std::fs::OpenOptions','types'),(r'\bfs::metadata\b','std::fs::metadata','methods'),(r'\bfs::copy\b','std::fs::copy','methods'),
 (r'\bTcpListener::bind\b','std::net::TcpListener::bind','methods'),(r'\btempfile::tempdir\b','tempfile::tempdir','methods'),
 (r'\bserde_yaml::from_str\b','serde_yaml::from_str','methods'),(r'\bsymlink\s*\(','std::os::unix::fs::symlink','methods'),
 (r'\bSystemTime::UNIX_EPOCH|UNIX_EPOCH\b','std::time::SystemTime::duration_since','methods'),(r'\bChild::wait_with_output|\.wait_with_output\(','std::process::Child::wait_with_output','methods'),
 (r'\.kill\(\)','std::process::Child::kill','methods'),(r'\bfs::File::create|File::create\b','std::fs::File::create','methods'),(r'\bFile::open\b','std::fs::File::open','methods')]
def snippet(p,n):
    t=site(f'{p}:{n}')[2] or ''
    return t.strip()[:140]
def decls(sites):
    names=[]
    for p,n in sites:
        if not p.endswith('.rs'): continue
        for t in window(p,n,1):
            mm=re.search(r'\b(fn|struct|enum|const|static|type|trait|macro_rules!)\s+(\w+)',t)
            if mm and mm.group(2) not in STOP and len(mm.group(2))>=3: names.append((mm.group(1),mm.group(2)))
    return list(dict.fromkeys(names))
TYPE_DEF={}
for p in PROD+TESTS:
    for i,l in enumerate(lines(p) or [],1):
        mm=re.match(r'\s*pub(?:\([^)]*\))?\s+(struct|enum)\s+([A-Z]\w+)',l)
        if mm: TYPE_DEF.setdefault(mm.group(2),[]).append(f'{p}:{i}')
def types_named(r,owner):
    txt=(r.get('owner_should') or '')+' '+(enf(r) if not PLACE.match(enf(r) or '') else '')
    out=[]
    for t in re.findall(r'\b([A-Z][a-z]+(?:[A-Z][a-z0-9]*)+|[A-Z][a-z]{3,})\b',txt):
        if t in ('Forge','Claude','Code','Python','Rust','Docker','None','CI','Some','Option','Result','String','Vec','Path','PathBuf','One','Keep','Delete','Move','Use','Role','Data','Pack','Table','Shared','Name','Rules','Conditions','Replace','Language','Load','Note','Each','The','Only','Rename','See','Harness','Engine','Value','Error','Severity') and t not in TYPE_DEF: continue
        if t in TYPE_DEF: out.append((t,TYPE_DEF[t]))
        elif re.search(r'[a-z][A-Z]',t): out.append((t,None))
    seen=set(); res=[]
    for t,d in out:
        if t in seen: continue
        seen.add(t); res.append((t,d))
    return res[:2]
def crate_of(path):
    mm=re.match(r'crates/(forge-[\w-]+)',path or ''); return mm.group(1) if mm else None
def build(r):
    owner,osrc=owner_prefix(r)
    d=derive(r,owner) or {'sites':[], 'scopes':[]}
    sites=d['sites']; scopes=d['scopes'] or ([scope_of(owner)] if owner else [])
    parts=[]; ev=[]; tag=[]
    # evidence: owner line + up to 3 sites
    for i in r['implementations']:
        if owner and i['at'].startswith(owner):
            p,n,t=site(i['at'])
            if t: ev.append(f'{p}:{n} "{t.strip()[:120]}" (owner side)'); break
    for p,n in sites[:3]: ev.append(f'{p}:{n} "{snippet(p,n)}"')
    allowed=owner or '<owner named by owner_should>'
    rust=any(p.endswith('.rs') for p,n in sites) or (owner or '').startswith('crates/')
    # (a)
    if rust:
        for t,dfn in types_named(r,owner):
            cr=crate_of(owner) or crate_of(dfn[0] if dfn else '')
            where=f' (today {dfn[0]})' if dfn else ' (new type)'
            parts.append(f'(a) visibility: `{t}`{where} has private fields and only {cr or "the owner crate"} constructs it (pub(crate) constructor / From impl in {allowed}); callers take or receive a `{t}`, so a second implementation has nothing to build it from')
            tag.append('a'); break
    # (b)
    if rust and sites:
        found=[]
        for rx,path,kind in CLIPPY:
            if any(re.search(rx,'\n'.join(window(p,n,8))) for p,n in sites if p.endswith('.rs')):
                hits=count(rx,['product'],allowed if owner else None)
                if 0<len(hits)<=3*len(sites)+6: found.append((path,kind,len(hits)))
        if found:
            path,kind,nh=found[0]
            parts.append(f'(b) clippy.toml disallowed-{kind} += {{ path = "{path}", reason = "{r["concept"]}: only {allowed}" }}, with #[expect(clippy::disallowed_{kind})] only in {allowed} (today {nh} product use(s) outside it)')
            tag.append('b')
    # (c)
    rx=d.get('rx'); hits=d.get('hits') or []
    good=False
    if rx:
        files={h.rsplit(':',1)[0] for h in hits}; sf={p for p,n in sites}
        prec=len(files&sf)/max(1,len(files))
        good = prec>=0.6 and d['cov']>=max(1,(len(sites)+1)//2)
    if not good:
        dl=decls(sites)
        if dl:
            names='|'.join(re.escape(n) for k,n in dl[:8])
            rx=r'\b(fn|struct|enum|const|static|type|trait)\s+('+names+r')\b'
            try: hits=count(rx,scopes,owner)
            except Exception: hits=[]
            good=bool(hits)
    if good:
        sc=' + '.join(SCOPE_EXPR[s] for s in scopes)
        parts.append(f'(c) scripts/ci/architecture.py criterion "{r["concept"]}: one owner" = count_lines(r"{rx}", {sc}, ("{allowed}",)), target 0 (today {len(hits)} line(s) outside it: {", ".join(hits[:4])}{" ..." if len(hits)>4 else ""})')
        tag.append('c')
    return owner,osrc,parts,ev,tag,d
if __name__=='__main__':
    import random; random.seed(int(sys.argv[1]) if len(sys.argv)>1 else 0)
    c=collections.Counter()
    for r in target:
        o,s,parts,ev,tag,d=build(r); c[''.join(tag) or 'NONE']+=1
    print(c)
def quality(r):
    o,s,parts,ev,tag,d=build(r)
    rx=d.get('rx'); hits=d.get('hits') or []; sites=d['sites']
    strong=False
    if rx and any(p.startswith('(c)') and d['rx'] in p for p in parts):
        files={h.rsplit(':',1)[0] for h in hits}; sf={p for p,n in sites}
        prec=len(files&sf)/max(1,len(files)); cov=d['cov']/max(1,len(sites))
        strong = prec>=0.75 and cov>=0.6 and (d['tok'][0] in('lit','chain','call','meth','const'))
    return strong,o,s,parts,ev,tag,d
