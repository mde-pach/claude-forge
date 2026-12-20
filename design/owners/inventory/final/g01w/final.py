import json, re, os, collections, sys
BASE = '/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
os.chdir(BASE)
REPO = '/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
exec(open('final/g01w/ov.py').read())
R = json.load(open('final/g01w/recs.json'))
G = json.load(open('final/g01w/gathered.json'))
SL = json.load(open('final/g01w/specline.json'))['SPECLINE']
CM = json.load(open('close/codes-map.json'))
VOC = set('DUP DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split()) | {'INV%d' % i for i in range(1, 9)} | {'DR%d' % i for i in range(1, 17)}
LAYER = {'forge-core': 0, 'forge-packs': 1, 'forge-model': 2, 'forge-guard': 2, 'forge-sdk': 3, 'forge-ecosystems': 3, 'forge-extensions': 3,
         'forge-tools': 4, 'forge-services': 4, 'forge-check': 4, 'forge-capabilities': 4, 'forge-apply': 4, 'forge-app': 5, 'forge-launcher': 5, 'forge-cli': 6, 'forge-tests': 9}
KINDS = ['owner', 'copy', 'local', 'delegate', 'glue', 'dead', 'test']

def norm(a):
    a = a.strip().strip('`')
    m = re.match(r'^(.*?)(:(\d+))?$', a)
    p, l = m.group(1), m.group(3)
    p = os.path.normpath(p) if p else p
    return p + (':' + l if l else '')

def crate(p):
    m = re.match(r'crates/([\w-]+)/', p or '')
    return m.group(1) if m else None

def module_of(p):
    c = crate(p)
    if not c: return None
    rest = re.sub(r'^crates/[\w-]+/', '', p.split(':')[0])
    if rest.startswith('tests/') or rest == 'build.rs':
        return c.replace('-', '_') + '::' + rest.replace('/', '::').replace('.rs', '')
    rest = re.sub(r'^src/', '', rest); rest = re.sub(r'\.rs$', '', rest)
    parts = [x for x in rest.split('/') if x not in ('mod', 'lib', 'main')]
    return c.replace('-', '_') + ('::' + '::'.join(parts) if parts else '')

MODFILES = {}
for root, ds, fs in os.walk(REPO + '/crates'):
    for f in fs:
        if f.endswith('.rs') and '/src' in root:
            rel = os.path.relpath(os.path.join(root, f), REPO)
            MODFILES.setdefault((crate(rel), f[:-3]), rel)
            if f == 'mod.rs': MODFILES.setdefault((crate(rel), os.path.basename(root)), rel)

def should_from_text(t, fallback):
    if not t: return fallback
    m = re.search(r'(forge-[a-z]+)', t)
    if not m:
        return fallback
    c = m.group(1)
    if 'Home' in t[:60] and c == 'forge-core': return 'forge_core::world::home'
    if 'harness' in t and c == 'forge-tests':
        m2 = re.search(r'(files|state|paths|project|record|session|fixtures)::', t)
        return 'forge_tests::' + (m2.group(1) if m2 else 'files')
    after = t[m.end():m.end() + 80]
    for w in re.findall(r'[a-z_]+', after):
        if (c, w) in MODFILES:
            return module_of(MODFILES[(c, w)])
    if fallback and fallback.startswith(c.replace('-', '_')): return fallback
    return c.replace('-', '_')

def parse_at(t):
    if not t: return None
    m = re.search(r'((?:crates|packs)/[\w./@+-]+):(\d+)', t)
    return norm('%s:%s' % (m.group(1), m.group(2))) if m else None

def diff_split(d):
    d = str(d).strip()
    low = d.lower()
    if re.match(r'^(agree|none|same (algorithm|flags|kind|literal|bytes|answers|output|git output|3-blocks|two variants|behaviour)|identical|all agree|re-pin)', low) or 'drift' == low[-5:] and ('agree' in low or 'today' in low) and ';' not in low[:40] and '->' not in low:
        return None
    if ':' in d:
        i, a = d.split(':', 1)
        parts = [x.strip() for x in re.split(r';\s+', a) if x.strip()]
        return {'input': i.strip(), 'answers': parts}
    return {'input': d, 'answers': []}

FRESH_CODE = {'conv/fresh-r2:16': 'DUP', 'conv/fresh-r0:18': 'DUP', 'conv/fresh-r1:25': 'DOC', 'conv/fresh-r1:21': 'DUP', 'conv/fresh-r2:20': 'DUP',
              'conv/fresh-r0:22': 'ERR', 'conv/fresh-r0:12': 'DUP', 'conv/fresh-r0:10': 'DUP', 'conv/fresh-r1:26': 'INV7', 'conv/fresh-r0:28': 'ERR',
              'conv/fresh-r2:18': 'DUP', 'conv/fresh-r1:19': 'RACE', 'conv/fresh-r0:9': 'DUP', 'conv/fresh-r0:21': 'INV5', 'conv/fresh-r0:20': 'DUP',
              'conv/fresh-r2:12': 'ERR', 'conv/fresh-r2:13': 'DUP', 'conv/fresh-r1:18': 'DUP', 'conv/fresh-r1:17': 'DUP', 'conv/fresh-r1:27': 'DR9',
              'conv/fresh-r0:5': 'DUP', 'conv/fresh-r1:23': 'DR10', 'conv/fresh-r2:19': 'DUP', 'conv/fresh-r0:26': 'DUP', 'conv/fresh-r2:22': 'DUP'}
FRESH_INPUT = {
    'conv/fresh-r1:21': 'two hooks (two sessions, or a main agent and a subagent) record a note in the same level at once: both read hooks.json, each writes its own list, one note is lost',
    'conv/fresh-r0:22': "the state root cannot be listed: forge remove does not see other repositories' machine records and deletes the machine-wide reviewer they still use",
    'conv/fresh-r1:19': 'two concurrent forge pack test processes needing the same manifests: both see no marker; one runs remove_dir_all(project) while the other installs into it',
    'conv/fresh-r0:9': "HOME unset, FORGE_HOME=/abs, CLAUDE_CONFIG_DIR unset, then claude-forge apply --user: told to set HOME or FORGE_HOME though FORGE_HOME is set",
    'conv/fresh-r0:20': "environment input '~' (bare): machine_path keeps the literal '~'; relpath::resolve gives the home directory. HOME=relative/dir: docker/socket.rs reads relative/dir/.docker",
    'conv/fresh-r1:17': 'hooks outside a project record a note in <state>/user/notes/hooks.json; forge status --user reads <state>/<sha256(~/.claude)>/notes/hooks.json: the note is never shown or cleared',
    'conv/fresh-r0:5': 'a file uncommitted at the turn start and too large to copy: TurnStart drops it and reads HEAD as its base, so lines changed before the turn are attributed to the agent',
}
SEVR = {'defect': 0, 'drift': 1, 'smell': 2}

def fresh_finding(f, c, fam):
    impls = [parse_at(s) for s in f.get('implementations', [])]
    impls = [x for x in impls if x]
    code = FRESH_CODE.get(f['_src'], 'DUP')
    inp = FRESH_INPUT.get(f['_src'], '')
    if not inp:
        m = re.search(r'Input: (.*?)(\.(\s|$)|$)', f['what'])
        if m: inp = m.group(1)
    sev = f.get('severity', 'smell')
    return {'code': code, 'family': fam, 'concept': c, 'at': impls[0] if impls else '', 'others': impls[1:], 'what': f['what'],
            'evidence': f.get('evidence', ''), 'severity': sev, 'input': inp if sev == 'defect' or inp else '', 'verdict': 'confirmed', '_src': f['_src']}

def fix_at(a):
    m = re.match(r'^(spec/[\w.-]+):SPEC(\d\d\.\d+)$', a)
    if m: return SL.get(m.group(2), a)
    m = re.match(r'^((?:spec/)?[\w.-]+\.md)\s*\(?(.*?)\)?$', a or '')
    if m and m.group(2):
        it = re.search(r'(\d\d\.\d+)', m.group(2))
        if it and it.group(1) in SL: return SL[it.group(1)]
        word = re.findall(r"[A-Z][a-z]+ root|'([^']+)'|Formats|Definitions", m.group(2))
        key = 'State root' if 'State root' in m.group(2) else ('Cache root' if 'Cache root' in m.group(2) else None)
        q = re.search(r"'([^']+)'", m.group(2))
        needle = key or (q.group(1) if q else None) or ('Formats' if 'Formats' in m.group(2) else 'Definitions' if 'Definitions' in m.group(2) else None)
        if needle:
            for i, line in enumerate(open(os.path.join(REPO, m.group(1)), errors='replace'), 1):
                if needle in line: return '%s:%d' % (m.group(1), i)
        return m.group(1)
    if a == 'crates/forge-core/src/lines.rs:hunks': return 'crates/forge-core/src/lines.rs:10'
    return norm(a) if a else a

def family_of(r, c):
    ov = OV.get(c, {})
    if ov.get('family'): return ov['family']
    ff = collections.Counter(r['fam_family'] if r else {})
    for k in ('spec', 'test', 'tests'): pass
    ff.pop('spec', None)
    if ff: return ff.most_common(1)[0][0]
    return 'paths-files'

out = []; orphans = []
concepts = sorted(set(R) | {k for k in OV if k not in R})
for c in concepts:
    r = R.get(c)
    ov = OV.get(c, {})
    fam = family_of(r, c)
    impl = {}
    if r:
        for a, k in r['impl'].items():
            impl[norm(a)] = k
    for p in ov.get('impl_drop', []):
        for a in list(impl):
            if a == p or a.startswith(p + ':') or (not ':' in p and a.split(':')[0] == p):
                del impl[a]
    for a, k in ov.get('impl_add', []):
        impl[norm(a)] = k
    # sources
    src = list(r['src']) if r else []
    src += ov.get('src_add', [])
    if r:
        for x in G['data'].get(c, {}).get('rows', []):
            if x.get('item') and x['item'] in SL: src.append('%s (%s)' % (SL[x['item']], x['item']))
    # findings
    fl = []
    if r:
        for f in r['findings']:
            f = dict(f); f['family'] = f.get('family') or fam; fl.append(f)
        for f in G['data'].get(c, {}).get('fresh', []):
            fl.append(fresh_finding(f, c, fam))
    for f in ov.get('findings_add', []):
        g = dict(f); g['family'] = fam; g['concept'] = c; g['verdict'] = 'confirmed'
        if not g.get('gap'): g.pop('gap', None)
        fl.append(g)
    # refuted-claim scrub
    for f in fl:
        if c == 'name glob list' and f['code'] == 'DUP' and 'excludes nothing' in (f.get('input') or '') + f['what']:
            f['severity'] = 'drift'; f['input'] = ''
            f['what'] = f['what'].split(' | ')[0] + ' (the "!x excludes nothing" defect is refuted: matching is specified without "!"; see the GAP)'
    dedup = {}
    for f in fl:
        f['code'] = CM.get(f['code'], f['code'])
        f['at'] = fix_at(f.get('at') or '')
        f['others'] = sorted({fix_at(o) for o in f.get('others') or [] if o and fix_at(o) != f['at']})
        key = (f['code'], f['at'])
        if key in dedup:
            d = dedup[key]
            d['others'] = sorted(set(d['others']) | set(f['others']))
            d['_srcs'].append(f.get('_src'))
            if SEVR.get(f['severity'], 2) < SEVR.get(d['severity'], 2) and (f['severity'] != 'defect' or f.get('input')):
                d['severity'] = f['severity']; d['input'] = f.get('input', ''); d['what'] = f['what']; d['evidence'] = f.get('evidence', '')
        else:
            f['_srcs'] = [f.get('_src')]
            dedup[key] = f
    findings = []
    for f in dedup.values():
        if f['code'] not in VOC:
            orphans.append(dict(f, reason='code not in vocabulary')); continue
        if f['code'] == 'DUP' and not f['others']:
            f['others'] = [a for a in sorted(impl) if a != f['at'] and impl[a] in ('owner', 'copy', 'local')][:10]
        if f['severity'] == 'defect' and not (f.get('input') or '').strip():
            f['severity'] = 'drift'
        rec = {k: f.get(k, '') for k in ('code', 'family', 'concept', 'at', 'others', 'what', 'evidence', 'severity', 'input', 'verdict')}
        rec['concept'] = c; rec['verdict'] = 'confirmed'
        if f.get('gap'): rec['gap'] = f['gap']
        if rec['severity'] != 'defect': rec.pop('input', None) if not rec.get('input') else None
        findings.append(rec)
        src += [s for s in f['_srcs'] if s]
    findings.sort(key=lambda f: (SEVR.get(f['severity'], 3), f['code'], f['at']))
    # differences
    diffs = []
    if r and not ov.get('diffs_drop_all'):
        for s, d in r['diffs']:
            x = diff_split(d)
            if x: diffs.append(x)
    for i, ans in ov.get('diffs', []):
        diffs.append({'input': i, 'answers': ans})
    # status
    answering = sorted({a.split(':')[0] for a, k in impl.items() if k in ('owner', 'copy', 'local')})
    if 'status' in ov:
        status = ov['status']
    elif not answering:
        status = 'no-owner'
    elif len(answering) == 1:
        status = 'single'
    else:
        status = 'multi-differ' if diffs else 'multi-same'
    if status == 'multi-differ' and not diffs:
        status = 'multi-same'
    if status in ('single', 'multi-same', 'no-owner') and diffs and status != 'multi-differ':
        if status == 'multi-same': status = 'multi-differ'
    # owner now
    on = ov.get('owner_now')
    if on is None:
        on = parse_at(r['owner_now']) if r and r.get('owner_now') else None
        if on is None:
            owners = sorted([a for a, k in impl.items() if k == 'owner'], key=lambda a: (LAYER.get(crate(a), 8), a))
            on = owners[0] if owners else 'none'
    if on == 'none' and status == 'single':
        loc = sorted([a for a, k in impl.items() if k in ('owner', 'copy', 'local')])
        if loc: on = loc[0]
    owner_now = on
    # owner should
    osd = ov.get('owner_should')
    if osd is None:
        fb = module_of(owner_now) if owner_now != 'none' else None
        osd = should_from_text(r.get('owner_should') if r else None, fb) or fb
        if not osd:
            cands = sorted([a for a, k in impl.items() if k in ('owner', 'copy', 'local')], key=lambda a: (LAYER.get(crate(a), 8), a))
            osd = module_of(cands[0]) if cands else 'none'
    # enforce
    enf = ov.get('enforce') or (r.get('enforce') if r else None)
    if not enf:
        if status == 'single':
            enf = 'Already one implementation (%s); keep it and its helpers pub(crate) so no other crate re-derives it.' % owner_now
        elif status == 'no-owner':
            enf = 'Give it one owner in %s.' % osd
        else:
            enf = 'Make %s the only pub door; delete the copies listed; CI pattern in scripts/ci/architecture.py for the copied idiom.' % osd
    definition = ov.get('definition') or G['defs'].get(c) or c
    impls = [{'at': a, 'kind': impl[a]} for a in sorted(impl, key=lambda a: (KINDS.index(impl[a]), a))]
    out.append({'concept': c, 'definition': definition, 'family': fam, 'implementations': impls, 'owner_now': owner_now,
                'owner_should': osd, 'status': status, 'differences': diffs, 'findings': findings, 'enforce': enf,
                'sources': sorted(set(s for s in src if s))})
with open('final/ledger-g01-paths-state.jsonl', 'w') as fh:
    for o_ in out:
        fh.write(json.dumps(o_, ensure_ascii=False) + '\n')
with open('final/ledger-g01-paths-state.findings-orphans.jsonl', 'w') as fh:
    for o_ in orphans:
        fh.write(json.dumps(o_, ensure_ascii=False) + '\n')
st = collections.Counter(o_['status'] for o_ in out)
print(len(out), st, 'findings', sum(len(o_['findings']) for o_ in out), 'orphans', len(orphans))
