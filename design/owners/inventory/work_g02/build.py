import json, re, collections
exec(open('multi.py').read())
mine = json.load(open('mine.json')); extra = json.load(open('extra.json'))
fmine = json.load(open('fmine.json')); fextra = json.load(open('fextra.json'))
SEL = [4,5,19,25,26,27,30,31,32,33,41,43,47,48,49,51,54,71,72,73,74,75,78,85,86,87,88,89,90,91,92,93,94,95,96]
def norm(f):
    at = f.get('at') or (f"{f.get('file')}:{f.get('line')}" if f.get('file') else '')
    code = f.get('code')
    if code == 'DR16': code = 'VIS'
    return dict(code=code, at=at, others=[o if o.startswith(('crates/','packs/','scripts/')) else 'crates/'+o for o in (f.get('others') or ([f['same_as']] if isinstance(f.get('same_as'),str) else []))],
                what=f.get('what') or f.get('summary') or '', evidence=f.get('evidence') or '', severity=f.get('severity') or 'smell',
                input=f.get('input') if f.get('input') not in (None,'None','n/a') else '', concept=f.get('concept',''))
F = [norm(f) for f in fmine] + [norm(fextra[i]) for i in SEL]
def N(code, at, others, what, severity, input='', evidence='', concept=''):
    F.append(dict(code=code, at='crates/'+at if not at.startswith(('crates/','scripts/','packs/')) else at,
                  others=['crates/'+o for o in others], what=what, evidence=evidence, severity=severity, input=input, concept=concept))
N('ERR','forge-check/src/exec/action/tool.rs:236',['forge-check/src/exec/action.rs:204','forge-tools/src/sdk.rs:184'],
  "A reader's `writes: {from: data: <data>.<key>}` whose data or key is missing gets the text \"null\" written into the file the tool reads (Value::Null.to_string()); forge-check's data_entry turns a missing data into Null silently.",'defect',
  "reader writes {file: cfg.json, from: {data: tools.missing}}: the tool is run with a cfg.json holding `null`",concept='data entry <data>.<key>')
N('DUP','forge-check/src/exec/action.rs:204',['forge-tools/src/sdk.rs:199','forge-check/src/exec/action.rs:210','forge-tools/src/sdk.rs:206'],
  "`<data>.<key>` is split and resolved in forge-check and again in forge-tools' SDK port, with different answers for an undeclared data.",'drift',
  "data name not declared: forge-check -> Null (file gets \"null\", keep keeps nothing); SDK port -> SdkError",concept='data entry <data>.<key>')
N('DUP','forge-apply/src/setup/edit.rs:117',['forge-core/src/ini.rs:51','forge-extensions/src/python/pytest_settings/file.rs:203'],
  "ini_add locates the section header by `l.trim() == \"[section]\"` while forge-core's Ini accepts a header followed by a comment; the edit then appends a duplicate header.",'defect',
  "setup.cfg `[flake8]  # lint\\nmax-line-length = 100`, ini step section flake8 keys {select: E}: Ini sees [flake8] without `select`, ini_add finds no header line and appends `[flake8]\\nselect = E`; the next read refuses DuplicateSection",concept='INI sections and keys of a text')
N('DUP','forge-services/src/mcp/mod.rs:166',['forge-apply/src/edit/block.rs:75','forge-app/src/forge_yaml.rs:77','forge-check/src/exec/action/tool.rs:253','forge-core/src/yaml.rs:118'],
  "without_section ends the owned section at the first column-0 line, a comment included, so the section's later lines stay in the file after the new section is appended.",'defect',
  "settings file `languages:\\n# keep\\n  python: {x: 1}\\n`: settings_text keeps `# keep\\n  python: {x: 1}` under the previous key and appends a second `languages:` (duplicate key)",concept='lines of a YAML key\'s block')
N('DUP','forge-tests/src/record.rs:54',['forge-launcher/src/pin.rs:107','forge-apply/src/record.rs:406'],
  "The harness rewrites forge.lock's pin with its own line match (`starts_with(\"forge = \")`), a third reader of the key.",'drift',
  "lock first line `forge=\"1.2.3\"`: launcher reads it; pin_version_at inserts a second `forge = ` line at the top (invalid TOML)",concept='Forge version a repository pins')
N('DUP','forge-apply/src/edit/block.rs:69',['forge-app/src/forge_yaml.rs:85','forge-extensions/src/python/condor.rs:310','forge-core/src/ini.rs:122'],
  "Indentation width of a line computed inline four times.",'smell',concept='indentation width of a line')
N('DUP','forge-extensions/src/typescript/test_runners/edit.rs:140',['forge-core/src/json_edit.rs:188','forge-tools/src/config/dialect.rs:380'],
  "json_runner reads the runner config with strict serde_json and inserts keys by its own text editor (json_insert), beside forge-core's JSONC editor JsonDoc.",'drift',
  "a runner config JSON holding a // comment: json_runner gives no edit; JsonDoc would edit it",concept='JSON config with keys set')
N('DUP','forge-apply/src/desired/tools.rs:347',['forge-tools/src/config/mod.rs:21','forge-app/src/project.rs:24','forge-tests/src/project.rs:237'],
  "The personal directory `.forge/personal` is spelled in three product constants and the harness.",'drift',concept='personal directory')
N('DUP','forge-tools/src/config/dialect.rs:333',['forge-tools/src/config/dialect.rs:342','forge-tools/src/config/dialect.rs:554','forge-core/src/json_edit.rs:52'],
  "JSON text of a value written four ways with three error fallbacks (\"\", compact text, Unwritable).",'smell',concept='JSON text of a value')
N('ERR','forge-tools/src/config/dialect.rs:333',[],"json_text turns a serialisation error into an empty string written as an include value.",'smell',concept='JSON text of a value')
N('DUP','forge-tools/src/config/dialect.rs:741',['forge-tools/src/config/dialect.rs:578','forge-tools/src/config/dialect.rs:637'],
  "The `...forge,` spread line is a const in module_candidates and a literal in include and remove_include.",'smell',concept='spread line the ESLint dialect adds')
N('DUP','forge-check/src/exec/keys/ops/versions.rs:65',['forge-core/src/version.rs:33','forge-sdk/src/version.rs:22','forge-packs/src/load/support/versions.rs:15'],
  "A partial version is read by a fourth reader (full_version) beside Version::coerce, DepVersion::coerce and the loader's version.",'drift',
  "\"22\": full_version 22.9999.9999, Version::coerce 22.0.0; \"ruff 0.4\": coerce 0.4.0, full_version None",concept='version a partial text names')
N('DUP','forge-check/src/exec/keys/ops/versions.rs:104',['forge-check/src/exec/keys/ops/versions.rs:152'],
  "same_major and among build the same six-variable Hit.",'smell',concept='hit of a same-major mismatch')
N('DUP','forge-extensions/src/supply_chain/new_deps/mod.rs:176',['forge-check/src/exec/keys/doc.rs:47','forge-extensions/src/supply_chain/new_deps/npm.rs:144'],
  "new-deps locates a package's line by the first line containing `\"name\"`, a second key locator beside keys::doc::locate.",'drift',
  "package.json with `\"bundleDependencies\": [\"lodash\"]` before `\"dependencies\": {\"lodash\": ...}`: the finding points at the bundle line",concept='line of a key in a config text')
N('NAME','forge-apply/src/place.rs:112',['forge-core/src/keypath.rs:56','forge-packs/src/model/values.rs:259'],
  "Three types named KeyPath: forge-core's parsed query, forge-packs' unparsed text, forge-apply's literal segments.",'smell',concept='key path')
N('NAME','forge-check/src/exec/keys/ops.rs:56',['forge-check/src/exec/astgrep.rs:61','forge-check/src/functions/tests.rs:100'],"Hit names unrelated types in sibling modules.",'smell')
N('NAME','forge-check/src/exec/keys/tree.rs:60',['forge-check/src/exec/files.rs:25'],"Two Tree types in sibling modules (keys files vs a files job's change).",'smell')
N('NAME','forge-check/src/exec/keys/ops/entries.rs:15',['forge-check/src/exec/files/sets.rs:23'],"Entry names two different types in sibling modules.",'smell')
N('NAME','forge-packs/src/model/project.rs:22',['forge-packs/src/model/items.rs:688'],"Decision is both a forge.yaml binding word and a policy decision in the same crate.",'smell')
N('NAME','forge-packs/src/model/files.rs:447',['forge-packs/src/model/tool_serve.rs:59'],"Names is both how a file's names are read and platform release names.",'smell')
N('NAME','forge-capabilities/src/error.rs:11',['forge-check/src/outcome.rs'],"Origin (configuration text origin) collides with forge-check's outcome::Origin.",'smell')
N('ERR','forge-services/src/mcp/mod.rs:182',['forge-core/src/fs.rs:34'],
  "write_settings reads an unreadable settings file as empty, then rewrites it with only Forge's section.",'defect',
  "an MCP server settings file that exists but cannot be read (permissions, invalid UTF-8): its content is replaced by Forge's section alone")
N('ERR','forge-packs/src/model/files.rs:147',[],"Content::test turns a regex runtime error (backtrack limit) into a failed test silently (`.ok()??`).",'smell')
N('ERR','forge-check/src/exec/keys/tree.rs:35',[],"Place::matches compiles its glob per call and reads a glob error as no match.",'smell')
N('ERR','forge-core/src/keypath.rs:189',[],"A regex segment error (backtrack limit) counts as no match.",'smell')
N('ERR','forge-tools/src/config/mod.rs:54',[],"holds_part reads a config that does not parse as not holding the location: the location is skipped silently.",'smell')
N('ERR','forge-check/src/exec/keys/doc.rs:47',[],"locate turns a regex build failure into no line.",'smell')
N('ERR','forge-tools/src/config/dialect.rs:106',[],"Dialect::get reads a parse error as an absent key.",'smell')
N('ERR','forge-extensions/src/python/pytest_settings/file.rs:111',[],"A TOML config place that does not parse ends the settings search with nothing, silently.",'smell')
N('ERR','forge-check/src/exec/keys/tree.rs:126',[],"document_at reads a parse error as no document (in-set sources).",'smell')
N('ERR','forge-check/src/exec/keys/ops.rs:132',['forge-check/src/exec/keys/ops/requirements.rs:142'],"has_any and set_names read a key path that does not parse as false / no names.",'smell')
N('VIS','forge-services/src/mcp/mod.rs:142',[],"settings_text is pub but used only inside forge-services.",'smell')
N('VIS','forge-capabilities/src/triggers.rs:42',[],"DotPath is pub with no use outside forge-capabilities.",'smell')
N('DEAD','forge-capabilities/src/config.rs:41',[],"SelectorConfig derives Serialize; nothing serialises it.",'smell')
N('LIT','forge-check/src/exec/keys/ops/values.rs:98',[],"no-loosen compares the word \"ignore\" as a string literal.",'smell')
N('DR3','forge-check/src/exec/keys/ops/values.rs:98',[],"A loosen level `ignore` is an inline string test instead of a variant of the levels.",'smell')
N('LIT','forge-check/src/exec/keys/ops/entries.rs:144',[],"\"unset\" text literal for a removed match (also keys::doc::show).",'smell')
N('LIT','forge-check/src/exec/keys/ops/requirements.rs:69',[],"at_least matches the word \"cooldown\" as a literal; the cooldown value comes from an engine constant while new-deps has it in pack data.",'drift')
N('LIT','forge-tools/src/config/dialect.rs:718',[],"module_candidates holds a whitespace-candidates table inline.",'smell')
N('SIZE','forge-tools/src/config/dialect.rs:242',[],"TomlDialect::include is 56 lines with four levels of match nesting.",'smell')
N('DR4','forge-packs/src/model/keys.rs:68',[],"How a missing file is read is an enum of one variant held as Option<Absent> (meaning in the Option).",'smell')
N('DR4','forge-check/src/exec/keys/ops.rs:42',[],"Loaded encodes its states (read, parsed, broken, absent) as three Options (doc, error, text).",'smell')
N('DR1','forge-packs/src/model/keys.rs:271',['forge-packs/src/model/keys.rs:282','forge-check/src/exec/keys/ops/requirements.rs:29'],
  "at_least and version-at-least parameters are validated at load then kept as text and parsed again at every run.",'smell')
N('DR1','forge-model/src/decisions.rs:94',['forge-packs/src/model/project.rs:249'],"A setup decided `personal` in forge.yaml is refused when Decisions are built, not when forge.yaml is parsed.",'smell')
N('DR5','forge-cli/src/tour.rs:230',[],"confirm() ends in a catch-all `_ => Step::Stay` over rows.",'smell')
N('DUP','scripts/ci/schema_usage.py:123',['crates/forge-core/src/yaml.rs:295'],"","drift")  # placeholder replaced below
F.pop()
# DUP concept map for merging
CMAP = {
 'text of a JSON value':['crates/forge-core/src/keypath.rs:11','crates/forge-tools/src/read/json.rs:26','crates/forge-apply/src/setup/edit.rs:135','crates/forge-check/src/exec/keys.rs:166','crates/forge-check/src/exec/pattern.rs:24'],
 'placeholder names of a template':['crates/forge-core/src/template.rs:45','crates/forge-packs/src/model/values.rs:240','crates/forge-check/src/run/unit_data.rs:130'],
 'template filled by pairs':['crates/forge-core/src/template.rs:83','crates/forge-app/src/audit.rs:299','crates/forge-app/src/pack/project.rs:57','crates/forge-services/src/launch.rs:102'],
 'segments of a JSON pointer':['crates/forge-apply/src/setup/edit.rs:38','crates/forge-packs/src/model/support.rs:544','crates/forge-tools/src/config/mod.rs:306','crates/forge-packs/src/issues.rs:172'],
 'format of a file by its name':['crates/forge-check/src/exec/files/sets.rs:254','crates/forge-packs/src/load/cond.rs:322','crates/forge-packs/src/model/values.rs:315'],
 'whether a value reads as on':['crates/forge-check/src/exec/keys/doc.rs:38','crates/forge-extensions/src/python/pytest_settings/file.rs:74'],
 'lines of a YAML key\'s block':['crates/forge-apply/src/edit/block.rs:75'],
 'TOML table with keys set':['crates/forge-extensions/src/python/pytest_settings/file.rs:268','crates/forge-apply/Cargo.toml:24'],
 'config place a tool reads and whether a file holds it':['crates/forge-check/src/exec/keys/../keys.rs:130','crates/forge-check/src/exec/keys/tree.rs:158'],
 'seconds of a duration unit':['crates/forge-check/src/exec/keys/ops/requirements.rs:29','crates/forge-packs/src/model/keys.rs:143'],
 'keys and values a file-editing setup step writes':['crates/forge-apply/src/setup/edit.rs:143','crates/forge-apply/src/setup/edit.rs:153'],
}
inv = {a:c for c,ats in CMAP.items() for a in ats}
merged = collections.OrderedDict()
for f in F:
    key = (f['code'], inv.get(f['at'], f['at'])) if f['code']=='DUP' else (f['code'], f['at'])
    if key in merged:
        m = merged[key]
        for o in [f['at']]+f['others']:
            if o != m['at'] and o not in m['others']: m['others'].append(o)
        if f['what'] and f['what'] not in m['what']: m['what'] += ' | ' + f['what']
        if f['input'] and f['input'] not in m['input']: m['input'] = (m['input']+' | ' if m['input'] else '') + f['input']
        if f['evidence'] and f['evidence'] not in m['evidence']: m['evidence'] = (m['evidence']+' | ' if m['evidence'] else '') + f['evidence']
        rank={'defect':0,'drift':1,'smell':2}
        if rank.get(f['severity'],2) < rank.get(m['severity'],2): m['severity']=f['severity']
    else:
        merged[key] = dict(f)
# enrich inputs
def enrich(code, at, inp):
    for (c,a),m in merged.items():
        if c==code and (m['at']==at or at in m['others']):
            m['input'] = (m['input']+' | ' if m['input'] else '') + inp; return
    raise SystemExit('no '+code+at)
enrich('DUP','crates/forge-apply/src/edit/block.rs:75',"forge.yaml `decisions :\\n  a: project` (space before the colon): forge_yaml's starts_with(\"decisions:\") misses it and appends a second `decisions:` key, which strict YAML refuses; block.rs key_line matches it | `include:\\n- a.yml` (unindented list): block_end includes the items, kept_blocks drops them")
enrich('INV2','crates/forge-app/src/project.rs:242',"forge.yaml `decisions: {python: {off: legacy}}`: Decisions::binding of setup python/tools/ruff is Off (by its pack); setup_off is false, so its include is still proposed (pipeline.rs:178) and not listed as declined (report/sources/machine.rs:129)")
enrich('DUP','crates/forge-app/src/forge_yaml.rs:54',"case forge.yaml already holding `decisions: {<rule>: {off: x}}`: case_config keeps off (or_insert), forge_yaml::edit replaces the held entry (10.82)")
enrich('DUP','crates/forge-check/src/exec/keys/ops.rs:137',"value {\"a\":1}: has_any texts [\"a\"], names_of [], {entry.x} fill [\"{\\\"a\\\":1}\"]")
enrich('DUP','crates/forge-check/src/exec/keys/ops/versions.rs:35',"captured \" 1.2 \": keys copies \"1.2\" (trimmed); role_config Step::Capture \" 1.2 \"")
enrich('DUP','crates/forge-check/src/exec/keys/tree.rs:158',"table holding a scalar (`[tool]\\nruff = \"x\"`): holds -> true (non-null); config::holds_part -> false (needs an object)")
enrich('DUP','crates/forge-extensions/src/python/pytest_settings/file.rs:74',"setup.cfg `[tool:pytest]\\nxfail_strict = yes ` read through a value with a trailing space: truthy on, key_true off")
enrich('DUP','crates/forge-tools/src/config/dialect.rs:711',"`import other from \"./.forge/tools/eslint.config.mjs.orig\";`: imports() true (substring) so remove_include drops that line; import_paths + same_path say it is not the include")
enrich('DUP','crates/forge-extensions/src/python/pytest_settings/file.rs:268',"existing key set to another value: toml_add keeps it, TomlDialect::set and toml_with overwrite it, toml_runner skips the whole edit")
enrich('DUP','crates/forge-capabilities/src/config.rs:67',"selector endpoint `http://x`: accepted at load, Unreachable at each call; downloads mirror `http://x`: refused at load | `endpoint: https://x # note`: forge-tests selector::shipped reads \"https://x # note\"")
enrich('DUP','crates/forge-core/src/template.rs:83',"template \"{{check}}\" (Go action): commit.rs replace fills it, template::fill keeps it literal | mcp_entry package \"pkg{version}\" -> \"pkg1.2.3\" (fold re-reads)")
enrich('DUP','crates/forge-core/src/template.rs:45',"lone_placeholder(\"{a b}\") -> Some(\"a b\"); template: not a placeholder")
enrich('DUP','crates/forge-core/src/keypath.rs:11',"shell {setting.timeout} of settings {timeout: 30.0}: \"30.0\"; keypath::text \"30\"")
FIND = list(merged.values())
for f in FIND: f.pop('concept', None)
# schema_usage finding from docs-ci exists as extra idx 4 (at scripts/...:123)
# concepts: all rows -> canonical
locmap = {}
for m in MULTI:
    for imp in m['implementations']:
        loc = imp.split(' ')[0]
        locmap[loc] = m['concept']
allrows = mine + extra
concepts = collections.OrderedDict()
for r in allrows:
    loc = f"{r['file']}:{r['line']}"
    c = locmap.get(loc, r.get('concept'))
    d = concepts.setdefault(c, dict(concept=c, implementations=[], kinds=[]))
    d['implementations'].append(f"{loc} ({r.get('kind')})")
for m in MULTI:
    d = concepts.setdefault(m['concept'], dict(concept=m['concept'], implementations=[], kinds=[]))
    for imp in m['implementations']:
        loc = imp.split(' ')[0]
        if not any(i.startswith(loc+' ') for i in d['implementations']):
            d['implementations'].append(imp)
for d in concepts.values():
    d.pop('kinds')
    d['multi'] = d['concept'] in {m['concept'] for m in MULTI}
out = dict(group='g02-documents', families=['documents-config'], rows_read=len(mine)+len(extra),
           concepts=list(concepts.values()), multi=MULTI, findings=FIND)
json.dump(out, open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g02-documents.json','w'), indent=1)
print(len(mine), len(extra), len(concepts), len(MULTI), len(FIND))
print(collections.Counter(f['code'] for f in FIND))
print(collections.Counter(f['severity'] for f in FIND))
