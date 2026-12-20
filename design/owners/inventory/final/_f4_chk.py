import sys; sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/final')
from _f4_dsl import *
dec=parse_dec(D+f'dec{sys.argv[1]}.txt')
for k in sorted(dec):
  r=byc[order[k]]; o,parts,probs,checks,d=expand(r,dec[k])
  if probs: print(k,r['concept'],probs)
  elif '-v' in sys.argv: print(k,[c[2] for c in checks])
