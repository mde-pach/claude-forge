import json,copy,os,sys
W=os.path.dirname(__file__)
L={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); L[r['concept']]=r
OUT=os.path.join(W,'ops_'+os.path.basename(sys.argv[0]).replace('.py','')+'.jsonl')
_f=open(OUT,'w')
def emit(op,items):
    op=dict(op); op['items']=items
    _f.write(json.dumps(op,ensure_ascii=False)+'\n')
def find(concept,code,at):
    r=L[concept]; hits=[f for f in r['findings'] if f['code']==code and f['at']==at]
    assert len(hits)==1,(concept,code,at,len(hits)); return hits[0]
def drop_f(concept,code,at,why,items):
    find(concept,code,at); emit({"op":"drop_finding","concept":concept,"match":{"code":code,"at":at},"why":why},items)
def fix_f(concept,code,at,changes,why,items):
    f=copy.deepcopy(find(concept,code,at)); f.update(changes)
    f.setdefault('corrections',[]); f['corrections']=list(f['corrections'])+['f1-refuted: '+why[:300]]
    old=find(concept,code,at); m={"code":code,"at":at}
    for k in changes:
        if k in old and old[k]!=changes[k]: m[k]=old[k]
    emit({"op":"drop_finding","concept":concept,"match":m,"why":"replaced by the corrected finding below (match carries the old values of the changed fields): "+why},items)
    emit({"op":"add_finding","concept":concept,"finding":f,"why":why},items)
def diff_idx(concept,inp):
    r=L[concept]; hits=[d for d in r['differences'] if d['input']==inp]; assert len(hits)==1,(concept,inp,len(hits)); return hits[0]
def drop_d(concept,inp,why,items):
    diff_idx(concept,inp); emit({"op":"drop_difference","concept":concept,"input":inp,"why":why},items)
def set_(concept,fields,why,items):
    assert concept in L,concept; emit({"op":"set","concept":concept,"fields":fields,"why":why},items)
def none(item,why): _f.write(json.dumps({"op":"none","item":item,"why":why},ensure_ascii=False)+'\n')
def add_f(concept,finding,why,items):
    assert concept in L,concept; emit({"op":"add_finding","concept":concept,"finding":finding,"why":why},items)
def impl_set(concept,mod,why,items):
    r=L[concept]; imps=copy.deepcopy(r['implementations']); imps=mod(imps); emit({"op":"set","concept":concept,"fields":{"implementations":imps},"why":why},items)
