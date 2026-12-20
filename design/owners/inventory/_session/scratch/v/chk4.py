import json,re,os,glob
REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
os.chdir(REPO)
RS=glob.glob('crates/**/*.rs',recursive=True)
PROD=[p for p in RS if not (p.startswith('crates/forge-tests/') or '/tests/' in p)]
TESTS=[p for p in RS if p not in PROD]
PACKS=glob.glob('packs/**/*.yaml',recursive=True)+glob.glob('packs/**/*.yml',recursive=True)+glob.glob('packs/**/*.json',recursive=True)
DOCS=glob.glob('spec/**/*.md',recursive=True)+[p for p in glob.glob('docs/**/*.*',recursive=True) if p.endswith(('.md','.mdx','.astro','.ts','.mjs')) and '/node_modules/' not in p]+glob.glob('*.md')
OTHER=[p for p in glob.glob('tests/**/*',recursive=True) if os.path.isfile(p)]+glob.glob('scripts/**/*.py',recursive=True)+glob.glob('.github/**/*.yml',recursive=True)+['install.sh']+glob.glob('npm/**/*.js',recursive=True)
CARGO=glob.glob('crates/*/Cargo.toml')+['Cargo.toml']
EXPR={'rust_files()':PROD,'[p for p in rust_files(True) if p.startswith("crates/forge-tests/") or "/tests/" in p]':TESTS,
 'pack_item_lines()':PACKS,'glob.glob("crates/*/Cargo.toml")':CARGO}
C={}
def lines(p):
    if p not in C:
        try: C[p]=open(p,encoding='utf-8',errors='replace').read().splitlines()
        except Exception: C[p]=[]
    return C[p]
L={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); L[r['concept']]=r
crit=re.compile(r'count_lines\(r"((?:[^"\\]|\\.)*)", (.*?), \(((?:"[^"]*",? ?)*)\)\), target \d+ \(today (\d+)')
out=[]
for i,l in enumerate(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/f4-enforce.jsonl'),1):
    o=json.loads(l); e=o['fields']['enforce']; r=L.get(o['concept'])
    cs=crit.findall(e)
    hitsall=set()
    info=[]
    for rx,sc,al,today in cs:
        sc=sc.split('  #')[0].strip()
        files=[]
        for part in sc.split(' + '):
            part=part.strip()
            if part in EXPR: files+=EXPR[part]
            elif part.startswith('glob.glob("spec'): files+=DOCS; docsdone=True
            elif part.startswith('glob.glob("docs') or part=='glob.glob("*.md")': pass
            elif part=='["install.sh"]': files+=OTHER
            elif part.startswith('glob.glob("tests/') or part.startswith('glob.glob("scripts/') or part.startswith('glob.glob(".github'): pass
            elif part.startswith('['): files+=re.findall(r'"([^"]+)"',part)
            else:
                info.append('UNK scope '+part[:60])
        allowed=re.findall(r'"([^"]*)"',al)
        try: c=re.compile(rx)
        except Exception as ex: info.append('BADRX '+rx); continue
        hits=[]
        for p in files:
            if any(p.startswith(a) for a in allowed): continue
            for n,t in enumerate(lines(p),1):
                if p.startswith('packs/') and re.match(r'^tests:',t): break
                if c.search(t): hits.append((p,n))
        hitsall|=set(hits)
        info.append(f'rx={rx[:70]} allowed={allowed} hits={len(hits)} claimed={today}')
    copies=[x['at'] for x in (r['implementations'] if r else []) if x['kind'] in ('copy',)]
    def covered(at):
        m=re.match(r'^([^:]+)(?::(\d+))?',at); p=m.group(1); n=int(m.group(2) or 0)
        return any(hp==p and (n==0 or abs(hn-n)<=15) for hp,hn in hitsall)
    cov=[a for a in copies if covered(a)]
    mech=sorted(set(re.findall(r'\(([a-e])\)',e)))
    impls=[x['at'] for x in (r['implementations'] if r else [])]
    def near(h):
        for a in impls:
            m=re.match(r'^([^:]+)(?::(\d+))?',a); p=m.group(1); n=int(m.group(2) or 0)
            if h[0]==p and (n==0 or abs(h[1]-n)<=25): return True
        return False
    extra=[f'{p}:{n}' for p,n in hitsall if not near((p,n))]
    out.append({'extra':sorted(extra),'nhits':len(hitsall),'line':i,'concept':o['concept'],'mech':mech,'ncrit':len(cs),'copies':copies,'covered':cov,'info':info,'status':r['status'] if r else None})
json.dump(out,open('/private/tmp/claude-503/-Users-maximedepachtere-project-claude-forge/dfa494d4-3804-4235-87bc-076a6556cae9/scratchpad/v/chk4.json','w'),indent=0)
import collections
print(collections.Counter(tuple(x['mech']) for x in out))
print('unk/bad', sum(1 for x in out for s in x['info'] if s.startswith(('UNK','BADRX'))))
mism=[x for x in out for s in x['info'] if 'hits=' in s and s.split('hits=')[1].split()[0]!=s.split('claimed=')[1]]
print('claimed mismatch',len(mism))
for x in mism[:10]: print(x['line'],x['concept'],x['info'])
nocov=[x for x in out if x['copies'] and not x['covered'] and x['ncrit']>0]
print('crit but no copy covered',len(nocov))
