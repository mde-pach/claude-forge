import json,copy
L={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); L[r['concept']]=r
P='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/'
for f in ['f2-split-a','f2-split-b']:
    S=copy.deepcopy(L)
    for i,l in enumerate(open(P+f+'.jsonl'),1):
        o=json.loads(l)
        if o['op']=='merge':
            t=S[o['into']]
            for c in o['from']:
                s=S.pop(c,None)
                if not s: print(f,i,'from missing',c); continue
                t['implementations']+= [x for x in s['implementations'] if x not in t['implementations']]
                t['findings']+=s['findings']; t['differences']+=s['differences']
        elif o['op']=='set':
            if o['concept'] not in S: print(f,i,'set on missing',o['concept']); continue
            S[o['concept']].update(o['fields'])
        elif o['op']=='add_record': S[o['record']['concept']]=o['record']
    # check touched
    touched=set()
    for l in open(P+f+'.jsonl'):
        o=json.loads(l)
        if o['op']=='set': touched.add(o['concept'])
        if o['op']=='merge': touched.add(o['into'])
    for c in sorted(touched):
        r=S.get(c)
        if not r: continue
        kinds=[x['kind'] for x in r['implementations']]
        cp=kinds.count('copy'); ow=kinds.count('owner')
        st=r['status']
        prob=[]
        if st=='single' and (cp>0 or ow>1): prob.append(f'single but owners={ow} copies={cp}')
        if st in('single','multi-same') and r['differences']: prob.append(f'{st} with {len(r["differences"])} differences')
        if st=='multi-differ' and not r['differences']: prob.append('multi-differ w/o differences')
        if st in('multi-same','multi-differ') and cp==0: prob.append(f'{st} but no copy')
        if st=='no-owner' and ow>0: prob.append('no-owner but owner impl')
        if r['owner_now']!='none' and ow==0: prob.append('owner_now set, no owner impl')
        if prob: print(f,'|',c,'|',st,'|',prob)
