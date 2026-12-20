import json, re, collections
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/g08/multi.py').read())
D = '/private/tmp/claude-503/s/086674814698/scratchpad/inv/g08/'
sel = json.load(open(D + 'sel.json'))
fs = json.load(open(D + 'fs.json')) + json.load(open(D + 'xfinds.json'))
rows_all = json.load(open(D + 'allrows.json'))
fams = {'packs-loading-model', 'apply-writing'}

def loc(s):
    m_ = re.match(r'([^:\s]+)(?::(\d+))?', s or '')
    return (m_.group(1), int(m_.group(2)) if m_.group(2) else None) if m_ else (s, None)

F = []
def add(code, at, others, what, evidence, severity, input_):
    F.append(dict(code=code, at=at, others=list(others or []), what=what, evidence=evidence or '',
                  severity=severity or 'smell', input=input_ or ''))

for f in fs:
    at = f.get('at') or f"{f.get('file')}:{f.get('line')}"
    add(f['code'], at, f.get('others') or f.get('same_as'), f.get('what') or f.get('summary'),
        f.get('evidence'), f.get('severity'), f.get('input'))

NEW = [
 ("DUP", "crates/forge-packs/src/load/items/enforce.rs:91", ["crates/forge-packs/src/load/checks.rs:173", "crates/forge-packs/src/model/values.rs:240"],
  "A table grep pattern skips its load-time compile when placeholders() finds any {..}, but a regex quantifier {6} counts as a placeholder there while checks.rs fields_named excludes it: a broken regex holding a quantifier is never compiled at load.",
  "if table.is_some() && !placeholders(text).is_empty() { continue; }  vs  fields_named filters digits/commas", "defect",
  "grep with table: t and pattern '^\\d{6}(' : load passes, the run fails to compile the pattern"),
 ("DEAD", "crates/forge-packs/src/load/layout.rs:219", ["crates/forge-packs/src/source.rs:21"],
  "layer_item's ItemKind::Tool branch ('a tool is defined in a project pack's tools/') is unreachable: PROJECT_DIRS has no 'tools', so FileTree::project never reads .forge/tools/ and no tool file reaches read_layer.",
  "PROJECT_DIRS = [packs, rules, policies, capabilities, catalogues, setups, roles, commands, data]", "smell",
  ".forge/tools/x.yaml: silently ignored, the documented refusal never shows"),
 ("DUP", "crates/forge-packs/src/model/guard.rs:49", ["crates/forge-packs/src/model/values.rs:22", "crates/forge-packs/src/model/command.rs:46"],
  "Three regex compilers for pack fields: Pattern (fancy_regex, lookaround, backtrack limit), command models (regex crate) and guards (regex crate with (?s)).",
  "fancy_regex::Regex::new / Regex::new(&s) / Regex::new(&format!(\"(?s){pattern}\"))", "drift",
  "'(?=x)y' accepted in a rule grep, refused in a command model's spec and a guard pattern"),
 ("DUP", "crates/forge-packs/src/model/files.rs:98", ["crates/forge-packs/src/model/data.rs:53", "crates/forge-core/src/glob.rs:199", "crates/forge-packs/src/load/globs.rs:17"],
  "Matching and data globs compile Vec<Glob> without '!' exclusion while Globs::new and load::globs split polarity; load::globs::globs_in is itself a copy of Globs::new.",
  "Vec::<String>::deserialize(d)?.iter().map(|g| Glob::new(g, Dialect::FILES))", "drift",
  "matching: ['!*.lock'] compiles a literal glob '!*.lock'"),
 ("DUP", "crates/forge-packs/src/model/guard.rs:227", ["crates/forge-packs/src/load/globs.rs:48"],
  "Guard call matcher files split @role themselves and never check the role is loaded; load::globs::patterns refuses an unknown role.",
  "Some(r) => roles.push(RoleName::parse(r)...)", "drift", "files: ['@nosuchrole'] in a guard loads and never matches"),
 ("DUP", "crates/forge-packs/src/load/layout.rs:187", ["crates/forge-packs/src/source.rs:203", "crates/forge-packs/build.rs:71"],
  "The bundled build walker (build.rs walk) skips symlinked files (is_file only) while source.rs read_dir reads them: one pack tree loads differently bundled and as a project pack.",
  "kind.is_file()  vs  kind.is_file() || kind.is_symlink() && entry.path().is_file()", "drift",
  "packs/x/rules/r.yaml as a symlink: absent from the binary, read from .forge/packs"),
 ("DUP", "crates/forge-app/src/pack/project.rs:75", ["crates/forge-packs/src/model/items.rs:499"],
  "pack test's tools_run adds code-entry tools and tools parsed from `{op:tool/op}` shell text; Enforcement::tools (used by the plan and runs) does not: a case provisions tools the run itself does not declare.",
  "script.split(\"{op:\").skip(1)...", "drift", "shell run '{op:ruff/lint}' without tools: [ruff]"),
 ("DUP", "crates/forge-packs/src/load/items.rs:205", ["crates/forge-packs/src/load/mod.rs:131"],
  "Composition decided twice with different exemptions: code_ref lets a project pack use any pack's code, check_replaces refuses a project pack replacing an item of a pack it does not compose.",
  "let free = self.project_packs.contains(p);", "drift", "project pack replacing a bundled rule of an uncomposed pack: refused; naming its code entry: accepted"),
 ("DUP", "crates/forge-apply/src/diff/blocks.rs:10", ["crates/forge-core/src/lib.rs:41"],
  "CHECK_COMMAND tests a manager file for the substring 'claude-forge check'; is_forge says 'forge' is also Forge's name: a file already running `forge check --changed` gets a second block proposed, and any mention of 'claude-forge check' suppresses it.",
  "text.contains(CHECK_COMMAND)", "defect", ".pre-commit-config.yaml with entry: forge check --changed -> apply proposes the block"),
 ("DUP", "crates/forge-apply/src/desired/norms.rs:21", ["crates/forge-apply/src/desired/norms.rs:46"],
  "Norms file stem replaces '/' by '-': root pack 'a-b' and child pack 'a/b' share forge-a-b.md (one overwrites the other) and texts_of('a-b') reads the other pack's file.",
  "format!(\"forge-{}\", pack.replace('/', \"-\"))", "defect", "packs a-b and a/b both active with norms"),
 ("DUP", "crates/forge-extensions/src/python/pytest_settings/file.rs:240", ["crates/forge-apply/src/setup/edit.rs:97", "crates/forge-core/src/ini.rs:51"],
  "Two INI editors: ini_add looks keys up through forge_core::ini (lowercased) and appends at the section end; ini_with looks them up with its own case-sensitive regex and inserts after the header.",
  "ini.get(section, &k.to_lowercase())  vs  regex ^([A-Za-z0-9_.-]+)\\s*[=:]", "drift",
  "[pytest] Timeout = 5, adding timeout: the extension adds a second key"),
 ("DUP", "crates/forge-extensions/src/python/pytest_settings/file.rs:268", ["crates/forge-apply/src/setup/edit.rs:12"],
  "toml_with inserts (overwrites) keys; forge-apply toml_add adds only absent keys: the same 'settings added to a TOML table' question answered with two policies.",
  "t.insert(k, item)  vs  (Some(_), _) => {}", "drift", "existing timeout = 5, setting 10: extension writes 10, setup keeps 5"),
 ("DUP", "crates/forge-packs/src/model/setup.rs:43", ["crates/forge-apply/src/setup/edit.rs:37"],
  "JsonEdit::key turns a pointer into a dotted key without unescaping ~1/~0, while the edit (pointer_path) unescapes: the advice and forge-check's asserted key differ from the key written.",
  "self.pointer.trim_start_matches('/').replace('/', \".\")", "defect", "pointer /paths/@app~1* writes key '@app/*', advice says paths.@app~1*"),
 ("DUP", "crates/forge-apply/src/record.rs:289", ["crates/forge-apply/src/desired/mod.rs:336"],
  "The record reader re-derives where owned files may be (dot dir, pre-commit, Claude dir) instead of checking a recorded origin; a server facet file at the base outside a dot directory is written then refused on the next read.",
  "in_dot_dir = rel.starts_with('.') && rel.contains('/')", "drift", "serve facet file 'pyrightconfig.json'"),
 ("DUP", "crates/forge-app/src/hook/runtime/planning.rs:96", ["crates/forge-app/src/project.rs:154"],
  "Planning re-implements Loaded::project's forge.yaml/personal file loading; config errors render as HookError::Config(issues.to_string()) here and as one line per issue in the CLI.",
  "ProjectConfig::parse(...).map_err(|i| HookError::Config(i.to_string()))", "drift", "forge.yaml with two invalid ids"),
 ("DR5", "crates/forge-app/src/pack/mod.rs:34", ["crates/forge-app/src/capability.rs:31", "crates/forge-cli/src/internal.rs:47"],
  "Three different answers to 'which repository errors mean outside a repository': pack commands NotInRepository|NoGit, use only NotInRepository, forge-cli internal call every error.",
  "Err(AppError::NotInRepository | AppError::NoGit) / Err(AppError::NotInRepository) / Err(_)", "drift", "git missing: pack validate works, forge use fails"),
]
for n in NEW:
    add(*n)

# reader rule tags on rows not covered by a finding at the same place
def covered(code, file, line):
    for f in F:
        p, l = loc(f['at'])
        if f['code'] == code and p == file and (l is None or line is None or abs(l - line) <= 12):
            return True
        for o in f['others']:
            q, k = loc(o)
            if f['code'] == code and q == file and (k is None or line is None or abs(k - line) <= 3):
                return True
    return False
for r in sel:
    for c in (r.get('rules') or []):
        if c == 'DUP' and r.get('kind') != 'copy':
            continue
        if not r.get('file'):
            continue
        if not covered(c, r['file'], r.get('line')):
            add(c, f"{r['file']}:{r.get('line')}", r.get('same_as'), f"{r['concept']}: {r.get('note','')}".strip(': '),
                f"(reader tag on {r.get('label') or 'row'})", 'smell', '')

# dedupe: same code + same file + line within 3
rank = {'defect': 0, 'drift': 1, 'smell': 2}
out = []
for f in F:
    p, l = loc(f['at'])
    dup = None
    for g in out:
        q, k = loc(g['at'])
        if g['code'] == f['code'] and p == q and ((l is None and k is None) or (l is not None and k is not None and abs(l - k) <= 3)):
            dup = g; break
    if dup:
        dup['others'] = sorted((set(dup['others']) | set(f['others'])) - {dup['at']})
        if f['what'] and f['what'] not in dup['what'] and len(dup['what']) < 1500:
            dup['what'] += ' | ' + f['what']
        if not dup['input'] and f['input']:
            dup['input'] = f['input']
        if rank.get(f['severity'], 3) < rank.get(dup['severity'], 3):
            dup['severity'] = f['severity']
    else:
        out.append(dict(f))
out.sort(key=lambda f: (f['code'], rank.get(f['severity'], 3), f['at']))

# concepts: multi + singletons by concept name
inmulti = set()
for c in M:
    for i in c['implementations']:
        for mm in re.finditer(r'(crates/[^\s:,]+):(\d+)', i):
            inmulti.add((mm.group(1), int(mm.group(2))))
def in_multi(r):
    return any(f == r.get('file') and abs(l - (r.get('line') or -99)) <= 2 for f, l in inmulti)
singles = collections.OrderedDict()
for r in sorted(sel, key=lambda r: (r['concept'].lower(), r.get('file') or '', r.get('line') or 0)):
    if in_multi(r):
        continue
    singles.setdefault(r['concept'].lower(), []).append(f"{r.get('file')}:{r.get('line')} {r.get('label') or ''} ({r.get('kind')})".replace('  ', ' '))
concepts = [{"concept": c['concept'], "implementations": c['implementations'], "multi": True} for c in M]
concepts += [{"concept": k, "implementations": v, "multi": False} for k, v in singles.items() if k != "pack-declared name of one kind"]

res = dict(group='g08-packs-apply', families=sorted(fams), rows_read=len(sel), extra_rows_read=147,
           concepts_total=len(concepts), concepts=concepts, multi=M, findings=out)
json.dump(res, open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g08-packs-apply.json', 'w'), indent=1, ensure_ascii=False)
print(len(F), len(out), len(M), len(concepts), collections.Counter(f['code'] for f in out), collections.Counter(f['severity'] for f in out))

# markdown
def esc(s): return str(s).replace('|', '\\|').replace('\n', ' ')
md = ["# g08 packs-apply: packs-loading-model, apply-writing", "",
      f"Rows read: {len(sel)} (+147 rows of other families pointing here). Concepts: {len(concepts)}, of which {len(M)} have more than one implementation or no owner. Findings: {len(out)}.", "",
      "## Concepts with more than one implementation", "",
      "| Concept | Owner now | Owner should | Implementations | Differences (input → answers) | How to make the owner the only door |", "|---|---|---|---|---|---|"]
for c in M:
    md.append("| " + " | ".join([esc(c['concept']), esc(c['owner_now']), esc(c['owner_should']),
              "<br>".join(esc(i) for i in c['implementations']), "<br>".join(esc(d) for d in c['differences']), esc(c['enforce'])]) + " |")
md += ["", "## Findings by code", "", "| Code | Severity | At | Others | What | Input |", "|---|---|---|---|---|---|"]
for f in out:
    md.append("| " + " | ".join([f['code'], f['severity'], esc(f['at']), "<br>".join(esc(o) for o in f['others'][:6]), esc(f['what'][:600]), esc(f['input'][:200])]) + " |")
open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g08-packs-apply.md', 'w').write("\n".join(md) + "\n")
