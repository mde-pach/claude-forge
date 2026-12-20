import json,re,subprocess,sys
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
T=json.load(open('types.json'))
items=[]
for o in T:
    lines=open(R+'/'+o['file']).read().split('\n')
    if o['kind']=='struct':
        msg=' '.join(a.strip() for a in o['attrs'] if '#[error' in a)
        items.append(dict(type=o['name'],variant=None,file=o['file'],line=o['line'],msg=msg))
        continue
    # parse enum body from file directly with brace depth ignoring strings
    start=o['line']-1
    depth=0;i=start;pending=[]
    txt=[]
    while True:
        s=lines[i]
        s2=re.sub(r'"(\\.|[^"\\])*"','""',s)
        if depth==1:
            t=s.strip()
            if t.startswith('#[error'):
                # may span lines
                k=i;m=t
                while m.count('(')>m.count(')'): k+=1; m+=' '+lines[k].strip()
                pending=[m]
            mm=re.match(r'\s*(\w+)\s*(\(|\{|,|$)',s2)
            if mm and not t.startswith('#') and not t.startswith('//') and mm.group(1) not in ('pub',):
                items.append(dict(type=o['name'],variant=mm.group(1),file=o['file'],line=i+1,msg=pending[0] if pending else ''))
                pending=[]
        depth+=s2.count('{')-s2.count('}')
        if i>start and depth<=0: break
        i+=1
json.dump(items,open('items_raw.json','w'),indent=0)
for it in items:
    if it['variant']:
        pat=r'(%s|Self)::%s\b'%(it['type'],it['variant'])
        r=subprocess.run(['grep','-rEn',pat,R+'/crates'],capture_output=True,text=True).stdout.strip().split('\n')
        r=[x for x in r if x]
        it['uses']=len(r)
    print(it['type'],it['variant'],it['file'],it['line'],it.get('uses'),'|',it['msg'][:90])
print(len(items))
