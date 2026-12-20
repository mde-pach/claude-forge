import json, os, re
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close'
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
J=json.load(open(B+'/c15/joined.json'))
def src(f,l):
    try: return open(R+f).read().split('\n')[l-1].strip()
    except Exception: return ''
G='G15'
# overrides: (file suffix, line) -> (verdict, why)
OV={
 ('load/mod.rs',345):('agree + finding','find_cycle leaves the stack and state 1 behind on the early cycle return; a later start node gets a bogus cycle (new ERR defect)'),
 ('load/items/setup.rs',None):None,
 ('load/layout.rs',153):('agree + finding','homes keyed by the last pack segment keeps one pack per leaf; a tool in python/mysql is refused for typescript/mysql (new ERR defect)'),
 ('model/tool_audit.rs',201):('agree + finding','Audit.op stays a String never checked against the tool operations at load; forge-app parses it at run time (new DR1 defect)'),
 ('wire/mod.rs',296):('agree + finding','read_raw callers both discard the JSON; it is read plus a clone (new DEAD smell)'),
 ('model/tool_reader.rs',174):('agree + finding','first present of file/text/data wins silently; exactly-one not enforced (new DR5 smell)'),
 ('model/environment.rs',46):('agree + finding','probe kept as raw String beside the resolved Ecosystem.probe CodeRef (new DR1 smell)'),
 ('model/environment.rs',168):('agree + finding','prepare kept as raw String beside the resolved Ecosystem.prepare CodeRef (new DR1 smell)'),
 ('ids.rs',51):('agree + finding','NameError.dotted: bool picks the message (new DR4 smell)'),
 ('load/packs.rs',58):('agree + finding','root-loaded check repeats the parent check: two issues for one missing parent (new DUP smell)'),
 ('source.rs',213):('agree + finding','symlinked directories under .forge/<dir> skipped silently (new ERR smell)'),
 ('model/files.rs',213):('agree + finding','through/until/balance: first given wins silently; balance longer than two chars accepted (joins the exactly-one DR5 smell)'),
}
def owner_line(suf,ln):
    c=[it['line'] for it in J if it['file'].endswith(suf) and it['line']<=ln]
    return max(c) if c else None
def ov(f,l):
    for (s,ln),v in OV.items():
        if v and f.endswith(s) and owner_line(s,ln)==l: return v
    return None
# setup_action lines
setup_lines=[it['line'] for it in J if it['file'].endswith('load/items/setup.rs') and it['label'].endswith('setup_action')]
items=[];rows=[]
NEW={'Item':('item type of the issue list iterator','glue'),'IntoIter':('iterator type of the issue list','glue'),
 'parse_name':('name of an item kind parsed from text (trait declaration)','local'),'is_loaded':('whether a named item is loaded (trait declaration)','local'),
 'replaces':('replaced ids of an item (trait declaration)','local'),
 'code':('code entries an inventory holds (trait declaration)','local'),'builtins':('builtins an inventory holds (trait declaration)','local'),
 'grammars':('ast-grep grammars an inventory knows (trait declaration)','local'),'data_schema':('schema of a data name an inventory knows (trait declaration)','local'),
 'check_ast_grep':('ast-grep rule check an inventory offers (trait declaration)','local'),
 'Error':('error type of a file-form conversion','glue')}
for it in J:
    f,l,lab=it['file'],it['line'],it['label']
    ev=f'{f}:{l} `{src(f,l)[:140]}`'
    rws=it.get('rows') or []
    if not rws:
        short=lab.split('::')[-1]
        c,k=NEW.get(short,('associated item','glue'))
        fam='packs-loading-model'
        rows.append({'id':None,'type':it['k'],'file':f,'line':l,'label':lab,'concept':c,'family':fam,'kind':k,'same_as':[],'note':'G15 second read: associated type or trait method declaration with no row'})
        items.append({'item':f'{f}:{l} {lab}','verdict':'new row','why':f'no p12-p14 row; {c} ({k})','evidence':ev}); continue
    r=rws[0]
    o=ov(f,l)
    if o is None and f.endswith('load/items/setup.rs') and l in setup_lines:
        o=('agree + finding','an action whose after names its own id is accepted (seen.insert before the after check); it never runs (new ERR defect)')
    if o: v,why=o
    else: v,why='agree',f"concept '{r.get('concept')}', kind {r.get('kind')}" + (f", same_as {r.get('same_as')}" if r.get('same_as') else '') + (f", rules {r.get('rules')}" if r.get('rules') else '') + '; confirmed by full read'
    items.append({'item':f'{f}:{l} {lab}','verdict':v,'why':why,'evidence':ev})
P='crates/forge-packs/src/'
F=[
 dict(code='ERR',family='packs-loading-model',concept='cycle detection over item references',at=P+'load/mod.rs:345',others=[P+'load/packs.rs:141',P+'load/eco.rs:164',P+'load/support.rs:57'],
  what='find_cycle returns Some(cycle) without popping the stack or setting the node state to 2; callers keep `state` across start nodes with a fresh stack, so a later start reaching a node left at state 1 reports a bogus cycle (position(..).unwrap_or(0) on a stack that does not hold it)',
  evidence='1 => { let start = stack.iter().position(|x| x == id).unwrap_or(0); ... return Some(cycle); } / if let Some(c) = find_cycle(...) { return Some(c); }',
  severity='defect',input='packs a (when packs: [b]), b (when packs: [a]), c (when packs: [a]): issues on b "cycle: b" and on c "cycle: c → a" though c is in no cycle; same for fact signals (03.31) and role part_of (03.45)'),
 dict(code='ERR',family='packs-loading-model',concept='setup action ordering',at=P+'load/items/setup.rs:85',others=['crates/forge-apply/src/setup/propose.rs:232'],
  what='the action id is inserted into `seen` before its `after` list is checked, so an action whose after names itself passes load; at run time after.all(|a| made.contains(a)) never holds and the action is silently never proposed',
  evidence='if !seen.insert(x.clone()) {..} ... Ok(x) if seen.contains(&x) => after.push(x)  /  action.after.iter().all(|a| made.contains(a))',
  severity='defect',input='setups/x.yaml actions: [{id: a, after: [a], ...}] loads cleanly and action a never runs'),
 dict(code='ERR',family='packs-loading-model',concept='tool file placement in its pack',at=P+'load/layout.rs:153',others=[],
  what='homes maps a pack\'s last segment to one PackId (BTreeMap collect keeps the last); several bundled packs share a leaf (mysql, mongodb, react, mcp, openapi), so a tool named after such a leaf is told it belongs in the other pack',
  evidence='let homes: BTreeMap<String, PackId> = layout.packs.keys().map(|id| (id.last().to_owned(), id.clone())).collect();',
  severity='defect',input='packs/python/mysql/tools/mysql.yaml is refused "the tool mysql belongs in typescript/mysql/tools/ (02.32)" (latent: no current tool is named after a shared leaf)'),
 dict(code='DR1',family='tool-run',concept='tool audit operation',at=P+'model/tool_audit.rs:201',others=['crates/forge-app/src/audit.rs:140'],
  what='Audit.op (and Effective.op) stay String and are never checked at load against the tool\'s operations, unlike readers, served.files and provided; forge-app parses OpName at run time and reports the audit unavailable',
  evidence='pub op: String  /  let Ok(op) = OpName::parse(&audit.op) else { return Err(AuditStatus::Unavailable(..)) }',
  severity='defect',input='a tool file with audit: {op: lnt, ...} loads with no issue and every audit of that tool reports unavailable'),
 dict(code='DEAD',family='packs-loading-model',concept='YAML read with its JSON',at=P+'wire/mod.rs:296',others=[P+'load/support/tool.rs:66',P+'load/support/tool.rs:73',P+'load/support/tool.rs:81'],
  what='read_raw returns the typed value and its JSON, but both callers discard the JSON; project_sections then parses the same YAML a third time',
  evidence='let (wire, _) = ctx.reader.read_raw::<wt::ToolFile>(...)',severity='smell'),
 dict(code='DR5',family='packs-loading-model',concept='exactly-one-of file forms',at=P+'model/tool_reader.rs:174',others=[P+'model/tool_reader.rs:375',P+'model/tool_reader.rs:218',P+'model/files.rs:213'],
  what='Written::from, JsonRead::from, BaseCopy::from and Block::try_from take the first present field and ignore the others with no issue and no schema oneOf; FilesCheck::try_from does refuse two forms, so the policy differs by type',
  evidence='Written: file > text > data first wins; Block: (Some(t), _) => Through(t) ignores until/balance; balance "abc" -> Balance(a, b)',
  severity='smell'),
 dict(code='DR1',family='ecosystems',concept='environment probe and prepare code',at=P+'model/environment.rs:46',others=[P+'model/environment.rs:168',P+'load/eco.rs:310','crates/forge-app/src/environments.rs:349'],
  what='Environment.probe and Base.prepare stay raw Strings in the model beside the resolved Ecosystem.probe/prepare CodeRefs; downstream reads only the CodeRef, so the strings are a second unparsed copy',
  evidence='pub probe: String  /  pub prepare: Option<String>',severity='smell'),
 dict(code='DR4',family='packs-loading-model',concept='id parse error',at=P+'ids.rs:51',others=[],
  what='NameError.dotted: bool chooses the message text instead of an enum of the name shape',evidence='dotted: bool',severity='smell'),
 dict(code='DUP',family='packs-loading-model',concept='child pack lineage check',at=P+'load/packs.rs:58',others=[P+'load/packs.rs:61'],
  what='check_lineage reports the root pack not loaded and the parent not loaded separately; for a two-level pack they are the same pack, giving two issues, one without a spec number',
  evidence='"a child pack\'s root pack is not loaded" / "the parent pack {p} is not loaded (02.35)"',severity='smell'),
 dict(code='ERR',family='paths-files',concept='item file discovery',at=P+'source.rs:213',others=[],
  what='read_dir follows file symlinks but skips symlinked directories silently (is_dir false on the link, no issue)',
  evidence='if kind.is_dir() { read_dir(..) } else if kind.is_file() || kind.is_symlink() && entry.path().is_file() { sink(..) }',severity='smell'),
]
for x in F:
    x.setdefault('input','');x['verdict']='confirmed';x['gap']=G
with open(B+'/c15-packs.items.jsonl','w') as o:
    for i in items: o.write(json.dumps(i,ensure_ascii=False)+'\n')
with open(B+'/c15-packs.rows.jsonl','w') as o:
    for i in rows: o.write(json.dumps(i,ensure_ascii=False)+'\n')
with open(B+'/c15-packs.findings.jsonl','w') as o:
    for i in F: o.write(json.dumps(i,ensure_ascii=False)+'\n')
print(len(items),len(rows),len(F),setup_lines)
