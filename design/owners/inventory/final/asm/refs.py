from lib import *
def parse(s):
    s=str(s).strip()
    s=re.sub(r'\s*\(.*\)$','',s)
    out=[]
    for part in s.split(';'):
        part=part.strip()
        m=re.match(r'^(fam/g\d+):F(\d+)$',part)
        if m: out.append(('id','%s:F%s'%m.groups())); continue
        m=re.match(r'^(ver/g\d+):missed(\d+)$',part)
        if m: out.append(('id','%s:missed%s'%m.groups())); continue
        m=re.match(r'^(close/[\w-]+?)(?:\.ver(?:\.json)?)?:missed(\d+)$',part)
        if m: out.append(('id','%s:missed%s'%m.groups())); continue
        m=re.match(r'^(conv/fresh-r\d):(\d+)$',part)
        if m: out.append(('id','%s:%s'%m.groups())); continue
        m=re.match(r'^((?:p1|close)/[\w-]+?)(?:(\.f|\.findings|\.findings\.jsonl):|(-f))(\d+)$',part)
        if m:
            tag,sty,sty2,n=m.groups(); sty=sty or sty2
            out.append(('line',tag,int(n),sty)); continue
        m=re.match(r'^([\w-]+)\.findings\.jsonl:(\d+)$',part)
        if m: out.append(('line','p1/'+m.group(1),int(m.group(2)),'famsrc')); continue
        out.append(('unk',part))
    return out
def fpath(at): return re.sub(r':\d+.*$','',str(at or '')).replace('./','')
