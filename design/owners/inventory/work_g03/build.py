import json,sys,collections,re
sys.path.insert(0,'work_g03')
from multi import all_multi
F={'units-placement','project-facts','conditions-plan'}
rows=json.load(open('work_g03/all_rows.json'))
fnd=json.load(open('work_g03/all_fnd.json'))
M=all_multi()

def norm(r):
    at=r.get('at') or f"{r.get('file')}:{r.get('line')}"
    oth=r.get('others') or r.get('same_as') or []
    if isinstance(oth,str): oth=[oth]
    return dict(code=r.get('code'),at=at,others=oth,what=r.get('what') or r.get('summary'),
                evidence=r.get('evidence',''),severity=r.get('severity'),input=r.get('input') or '',
                concept=r.get('concept'),family=r.get('family'))

sel=[norm(r) for r in fnd if r.get('family') in F]
extra_keys={
 ('DUP','crates/forge-check/src/run/steps.rs:227'),('DUP','crates/forge-check/src/run/added.rs:42'),
 ('INV2','crates/forge-app/src/report/sources/rules.rs:259'),('DUP','crates/forge-cli/src/tour.rs:121'),
 ('INV2','crates/forge-app/src/project.rs:242'),('DR2','crates/forge-apply/src/desired/meta.rs:21'),
 ('DR2','crates/forge-apply/src/desired/formatters.rs:43'),('DUP','crates/forge-apply/src/desired/tools.rs:50'),
 ('DUP','crates/forge-app/src/pipeline.rs:299'),('DUP','crates/forge-app/src/pipeline.rs:313'),
 ('DUP','crates/forge-model/src/plan.rs:244'),('DUP','crates/forge-app/src/hook/runtime/types.rs:166'),
 ('DUP','crates/forge-app/src/pack/project.rs:130'),('DUP','crates/forge-sdk/src/version.rs:12'),
 ('DUP','crates/forge-packs/src/load/support/versions.rs:15'),('DUP','crates/forge-check/src/exec/keys/ops/versions.rs:16'),
 ('DUP','crates/forge-packs/src/load/cond.rs:322'),('DUP','crates/forge-packs/src/load/eco.rs:59'),
 ('DUP','crates/forge-model/src/plan.rs:933'),('DUP','crates/forge-model/src/eval/atoms.rs:28'),
 ('DEAD','crates/forge-model/src/decisions.rs:155'),('NAME','crates/forge-model/src/memory.rs:62'),
 ('PACKDRIFT','packs/python/ecosystem.yaml:100'),('DEAD','crates/forge-packs/src/model/items.rs:519'),
 ('DUP','crates/forge-app/src/project.rs:108'),('DUP','crates/forge-app/src/hook/runtime/planning.rs:108'),
 ('DUP','crates/forge-app/src/hook/runtime/planning.rs:252'),
}
spec_like=lambda r: r.get('family')=='spec' and re.match(r'spec/0[2347]',r.get('at') or '') and any(k in (r.get('concept') or '') for k in ['rules atom','condition sites','units an item applies','rule when','unmet','unformatted'])
for r in fnd:
    n=norm(r)
    if r.get('family') in F: continue
    if (n['code'],n['at']) in extra_keys or spec_like(r):
        sel.append(n)
# new findings from verification
sel.append(dict(code='DUP',at='crates/forge-apply/src/desired/tools.rs:50',others=['crates/forge-model/src/plan.rs:206','crates/forge-model/src/plan.rs:745'],
  what="layer_entry's NotConfigured arm writes every declared code of a tool enforcement: Placer::effect returns NotConfigured before computing the codes an active pack's tool_off switches off, so codes_on has no answer there and layer_entry re-decides it without tool_off.",
  evidence="Effect::NotInEffect(NotInEffect::NotConfigured(_)) if counts() => t.codes.iter().map(String::as_str).collect(),",
  severity='defect',input="ruff configured nowhere in a unit (counts() true), rule tool enforcement codes [E501, F401], an active pack has tool_off {tool: ruff, code: E501}: Forge's ruff layer selects E501",concept='codes of a tool enforcement switched on in a unit',family='conditions-plan'))
sel.append(dict(code='DUP',at='crates/forge-model/src/plan.rs:914',others=['crates/forge-app/src/wiring.rs:263'],
  what="tool_dep (span decisions, 06.158/06.52) looks for a tool's package only in the unit; wiring::declared (06.20) counts a member's project root's declarations as the member's. The same 'unit's dependency on a tool' gets two answers.",
  evidence="tool.packages.iter().find_map(|(eco, name)| dep_of(facts, unit, eco, name))  vs  let units = [unit, facts.units().get(unit).project_root()];",
  severity='defect',input="uv workspace: root pyproject declares ruff==0.1.0 (outside ruff's span), member pkg/a declares nothing: ruff is 'declared' in pkg/a for resolution, but outside_span finds no dependency there, so ruff rules are not set aside in pkg/a",concept='whether a unit depends on a package',family='project-facts'))
sel.append(dict(code='LIT',at='crates/forge-check/src/exec/keys/ops/versions.rs:17',others=['crates/forge-core/src/version.rs:117'],
  what="'0.0.0' text compare stands for 'the range names no lower bound'.",evidence='.filter(|v| v.to_string() != "0.0.0")',severity='smell',input='',concept='lowest version of a range',family='project-facts'))
# dedupe
out={}
for f in sel:
    k=(f['code'],f['at'])
    if k in out:
        o=out[k]
        o['others']=sorted(set(o['others'])|set(f['others']))
        if f['input'] and not o['input']: o['input']=f['input']
        if f['what'] not in o['what'] and len(f['what'])>len(o['what']): o['what']=f['what']
        rank={'defect':0,'drift':1,'smell':2}
        if rank.get(f['severity'],3)<rank.get(o['severity'],3): o['severity']=f['severity']
    else:
        out[k]=dict(f)
# manual severity corrections after reading code
fix={('DUP','crates/forge-packs/src/load/eco.rs:59'):('drift',"Downgraded from defect: the stated input (environment atom in a signal's when) is refused at load by Site::allows (AtomKind::Environment not allowed at Site::Signal), so the two deciders agree today; nothing keeps them so."),
     ('DUP','crates/forge-model/src/activation.rs:156'):('drift',"Unknown cannot reach a pack's plan-time when today (machine atoms are refused at pack sites), so holding vs not_false differ only in shape.")}
for k,(sev,note) in fix.items():
    if k in out:
        out[k]['severity']=sev; out[k]['what']=out[k]['what']+' ['+note+']'
        if k[1].endswith('eco.rs:59'): out[k]['input']=''
        if k[1].endswith('activation.rs:156'): out[k]['input']=''
findings=sorted(out.values(),key=lambda f:(f['code'],f['at']))
# concepts list
sel_rows=[r for r in rows if (r.get('family') in F or r.get('topic') in F)]
canon={}
for mm in M:
    for imp in mm['implementations']:
        loc=imp.split(' ')[0]
        canon[loc]=mm['concept']
concepts=collections.OrderedDict()
for r in sel_rows:
    if 'topic' in r:
        name=r['concept']; loc='spec '+r['item']
    else:
        loc=f"{r['file']}:{r.get('line')}"
        name=canon.get(loc,r['concept'])
    c=concepts.setdefault(name,{'concept':name,'rows':[]})
    c['rows'].append({'at':loc,'kind':r.get('kind') or 'spec','label':r.get('label') or r.get('item') or '','note':r.get('note') or ''})
for mm in M:
    c=concepts.setdefault(mm['concept'],{'concept':mm['concept'],'rows':[]})
    c['multi']=True
res=dict(group='g03-model',families=sorted(F),rows_read=len(sel_rows),concepts_total=len(concepts),
  concepts=list(concepts.values()),multi=[{k:v for k,v in mm.items() if k!='aliases'} for mm in M],findings=findings)
json.dump(res,open('fam/g03-model.json','w'),indent=1)
print(len(sel_rows),len(concepts),len(M),len(findings))
print(collections.Counter(f['code'] for f in findings))
print(collections.Counter(f['severity'] for f in findings))
