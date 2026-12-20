import json,re,collections
R=json.load(open('final/g01w/recs.json'))
def files_answering(impl):
    return sorted({a.split(':')[0] for a,k in impl.items() if k in('owner','copy','local')})
def auto_status(r):
    fs=files_answering(r['impl'])
    if not fs: return 'no-owner'
    if len(fs)==1: return 'single'
    return 'multi-differ' if r['diffs'] or any(f['code']=='DUP' and f['severity']=='defect' for f in r['findings']) else 'multi-same'
if __name__=='__main__':
    c=collections.Counter(auto_status(r) for r in R.values()); print(c)
