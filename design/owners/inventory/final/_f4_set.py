import re,json
from _f4_lib import *
CONC=re.compile(r"clippy|disallowed|scripts/ci|architecture\.py|\bCI\b[^.;]{0,40}(pattern|grep|check|script|diff|lint|row|refus|fail)|pub\(crate\)|\bprivate\b|only (it|the owner|[\w:]+) (can )?(construct|make|build|create)s?|constructor|\bat load\b|load (check|lint|refus)|loader|refused (at|on|by)|\bschema\b|pack test|test that|enumerat|nextest list|#\[non_exhaustive\]|newtype|sealed",re.I)
PLACE=re.compile(r"^\s*(\?|-|none|shared (utils|data)|one rule|harness helper|role|pack-level utils|table enforcement|.{0,25})\s*$",re.I)
target=[r for r in m if not CONC.search(enf(r) or '') or PLACE.match(enf(r) or '')]
crit=[l.split('\t')[0] for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/critic2/_c2_multi_nomech.txt')]
names={r['concept'] for r in target}
extra=[c for c in crit if c not in names]
byname={r['concept']:r for r in m}
target+= [byname[c] for c in extra]
