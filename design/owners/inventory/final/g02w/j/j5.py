J['keys finding']=dict(now='crates/forge-check/src/exec/keys.rs:230',should='forge-check::exec::keys',status='single',
 kinds={k:'local' for k in ['crates/forge-check/src/exec/keys/ops.rs:65','crates/forge-check/src/exec/keys/ops.rs:72','crates/forge-check/src/exec/keys/ops.rs:79','crates/forge-check/src/exec/keys/ops.rs:84','crates/forge-check/src/exec/keys/ops/entries.rs:144','crates/forge-check/src/exec/keys/ops.rs:56']},
 enforce='finding built by one fn of exec::keys through the shared Location constructor; first key from Assertion::first_key')
J["keys of a project config that replace Forge's settings"]=dict(now='crates/forge-tools/src/config/mod.rs:560',should='forge-tools::config',status='single',enforce='parse failure returned typed, not an empty list')
J['leaf key paths of a JSON object']=dict(now='crates/forge-packs/src/load/checks.rs:196',should='forge-core::keypath (leaf walk beside the match walk at keypath.rs:171)',status='single',enforce='private helper; reuse forge-core walk')
J['line ranges of a block']=dict(now='crates/forge-packs/src/model/files.rs:236',should='forge-packs::model::files (BlockEnd::opened/closes the only end rules)',status='multi-same',
 kinds={'crates/forge-packs/src/model/files.rs:247':'owner','crates/forge-packs/src/model/files.rs:260':'copy','crates/forge-packs/src/model/files.rs:230':'local','crates/forge-check/src/exec/files/sets.rs:152':'delegate'},
 enforce='Block::ranges calls opened/closes; Block::ranges pub(crate)')
J["lines of a YAML key's block"]=dict(now='none',should='forge-core::yaml (parser-located spans of a key\'s block, like top_list_items, used by every YAML text editor)',status='multi-differ',
 extra=[('crates/forge-app/src/forge_yaml.rs:77','copy'),('crates/forge-core/src/yaml.rs:118','local'),('crates/forge-services/src/mcp/mod.rs:147','copy')],
 kinds={'crates/forge-apply/src/edit/block.rs:75':'copy','crates/forge-apply/src/edit/block.rs:95':'copy','crates/forge-apply/src/edit/block.rs:103':'copy','crates/forge-check/src/exec/action/tool.rs:253':'copy','crates/forge-services/src/mcp/mod.rs:166':'copy'},
 diffs=[('a column-0 comment inside a section (`languages:\\n# note\\n  python: x`)',['crates/forge-services/src/mcp/mod.rs:166: section ends at the comment, `  python: x` left under the previous key and a second `languages:` appended','crates/forge-apply/src/edit/block.rs:75: comment kept inside the block','crates/forge-app/src/forge_yaml.rs:77: kept inside','crates/forge-check/src/exec/action/tool.rs:253: kept inside']),
        ('an unindented list under a top-level key (`include:\\n- a.yml`)',['crates/forge-apply/src/edit/block.rs:75: items included in the block','crates/forge-check/src/exec/action/tool.rs:253: items dropped (`- ` line is top with key "")','crates/forge-services/src/mcp/mod.rs:166: stops before them','crates/forge-app/src/forge_yaml.rs:77: stops before them']),
        ('forge.yaml `decisions :\\n  a: project` (space before the colon)',['crates/forge-app/src/forge_yaml.rs:77: not found, a second `decisions:` key appended (strict YAML refuses it)','crates/forge-apply/src/edit/block.rs:95: key line matched'])],
 enforce='forge-core::yaml exposes key block spans; CI pattern refusing YAML line scanners (`starts_with(\' \')`/indent loops over YAML) outside forge-core::yaml')
J['loaded rule an accept entry names']=dict(now='crates/forge-packs/src/model/project.rs:175',should='forge-packs::model::project',status='single',enforce='resolved at parse; private')
J['logical records of a Dockerfile']=dict(now='crates/forge-check/src/exec/records.rs:17',should='forge-sdk (records of a file under a pack data record syntax, the engine\'s reader exposed to pack code)',status='multi-differ',
 extra=[('crates/forge-check/src/exec/records.rs:17','owner')],
 kinds={'packs/docker/data/dockerfile.yaml':'local','crates/forge-extensions/src/docker/nonroot.rs:78':'copy','crates/forge-extensions/src/docker/nonroot.rs:108':'copy','crates/forge-extensions/src/docker/nonroot.rs:30':'copy'},
 diffs=[('a Dockerfile line `RUN a \\\\<form feed>` (whitespace other than space/tab after the backslash)',['crates/forge-extensions/src/docker/nonroot.rs:108: continues (`\\\\\\s*$`)','crates/forge-check/src/exec/records.rs:17: does not continue (data `\\\\[ \\t]*$`)']),
        ('a blank line inside a continuation',['crates/forge-extensions/src/docker/nonroot.rs:108: dropped','crates/forge-check/src/exec/records.rs:17: joined as empty'])],
 enforce='forge-sdk exposes records(file, RecordSyntax); docker-nonroot reads stages from the data syntax; no Dockerfile regex in forge-extensions')
J['manual edit text of a key']=dict(now='crates/forge-tools/src/config/dialect.rs:140',should='forge-tools::config::dialect',status='single',enforce='private')
J['matches of a key path in a document']=dict(now='crates/forge-core/src/keypath.rs:100',should='forge-core::keypath',status='single',
 kinds={'crates/forge-core/src/keypath.rs:62':'local','crates/forge-check/src/exec/keys/ops.rs:102':'delegate','crates/forge-core/src/keypath.rs:171':'local','crates/forge-core/src/keypath.rs:179':'local'},enforce='KeyPath methods; walk private')
J['matches of both sides paired']=dict(now='crates/forge-check/src/exec/keys/ops.rs:117',should='forge-check::exec::keys::ops',status='single',kinds={'crates/forge-check/src/exec/keys/ops.rs:115':'local'},enforce='private')
J['matches of one key path segment']=dict(now='crates/forge-core/src/keypath.rs:189',should='forge-core::keypath',status='single',kinds={'crates/forge-core/src/keypath.rs:189':'owner','crates/forge-core/src/keypath.rs:218':'local','crates/forge-core/src/keypath.rs:231':'local'},enforce='private; regex runtime error surfaced, not no-match')
J['member of a JSONC object']=dict(now='crates/forge-core/src/jsonc.rs:81',should='forge-core::jsonc',status='single',kinds={'crates/forge-core/src/jsonc.rs:41':'local'},enforce='type only the parser makes')
J['names a file declares']=dict(now='crates/forge-packs/src/model/files.rs:460',should='forge-packs::model::files',status='single',
 kinds={'crates/forge-packs/src/model/files.rs:483':'local','crates/forge-packs/src/model/files.rs:506':'local','crates/forge-packs/src/model/files.rs:516':'local','crates/forge-packs/src/model/files.rs:529':'local'},enforce='NameSource::names pub(crate); captures error typed')
J['names of an in-set set']=dict(now='crates/forge-check/src/exec/keys/ops/requirements.rs:142',should='forge-check::exec::keys::ops::requirements (set keys parsed at load)',status='single',kinds={'crates/forge-packs/src/model/keys.rs:165':'local','crates/forge-packs/src/model/keys.rs:180':'local'},enforce='set keys as parsed KeyPaths from the model')
J['new config document holding only an include']=dict(now='crates/forge-tools/src/config/dialect.rs:123',should='forge-tools::config::dialect',status='multi-differ',
 kinds={'crates/forge-tools/src/config/dialect.rs:459':'copy','crates/forge-tools/src/config/dialect.rs:610':'local'},
 diffs=[('a YAML config location with no including key',['crates/forge-tools/src/config/dialect.rs:459: config file absent -> empty file created (IncludeEdit::Created(""))','crates/forge-tools/src/config/dialect.rs:439: config file present -> Manual("include <path> (the tool file names no including key)")'])],
 enforce='create() returns Manual for no including key, the same as include(); write errors typed (no unwrap_or_default)')
J['new or removed entries comparison']=dict(now='crates/forge-check/src/exec/keys/compare.rs:67',should='forge-check::exec::keys',status='single',kinds={'crates/forge-check/src/exec/keys/ops/entries.rs:153':'local','crates/forge-packs/src/model/keys.rs:247':'local'},enforce='private comparison op')
J['next code offset past whitespace and comments']=dict(now='crates/forge-ecosystems/src/typescript/tsscan/mod.rs:25',should='forge-ecosystems::typescript::tsscan',status='single',enforce='private; different grammar from the JSONC skip (JS/TS vs JSONC), kept apart')
J['no-loosen comparison']=dict(now='crates/forge-check/src/exec/keys/ops/values.rs:98',should='forge-check::exec::keys::ops::values (levels a typed model with an Ignore variant)',status='single',
 kinds={'crates/forge-check/src/exec/keys/ops/values.rs:89':'local','crates/forge-packs/src/model/keys.rs:121':'local','crates/forge-packs/src/model/keys.rs:258':'local'},enforce='levels parsed at load into a typed rank list with Ignore as a variant')
J['note of a config entry naming nothing loaded']=dict(now='crates/forge-app/src/project.rs:186',should='forge-packs::model::project (ConfigNote Display `<file>: <pointer>: <message>`, the note carrying its file)',status='multi-same',
 extra=[('crates/forge-app/src/hook/runtime/planning.rs:201','copy')],
 kinds={'crates/forge-app/src/project.rs:193':'local','crates/forge-packs/src/model/project.rs:115':'owner','crates/forge-packs/src/model/project.rs:55':'local'},
 enforce='ConfigNote implements Display; forge-app has no format! of a note line')
J['number from a value or a text']=dict(now='crates/forge-check/src/exec/keys/doc.rs:29',should='forge-check::exec::keys::doc',status='single',enforce='private')
J['object with fields set over it (shallow merge)']=dict(now='crates/forge-tests/src/lib.rs:65',should='forge-tests (harness helper)',status='single',kinds={'crates/forge-tests/src/lib.rs:65':'test'},enforce='harness-only helper')
J['one ast-grep match']=dict(now='crates/forge-check/src/exec/astgrep.rs:61',should='forge-check::exec::astgrep',status='single',enforce='type renamed apart from the other Hit types (NAME)')
J['optional user YAML configuration file']=dict(now='none',should='forge-core (read_optional_yaml::<T>(path) -> Result<Option<T>, ConfigError>: strict YAML, typed shape, validation at load)',status='multi-differ',
 extra=[('crates/forge-capabilities/src/config.rs:67','copy'),('crates/forge-capabilities/src/triggers.rs:170','copy'),('crates/forge-core/src/world/http.rs:154','copy'),('crates/forge-tests/src/selector.rs:34','test')],
 diffs=[('an endpoint `http://...` (no TLS)',['crates/forge-capabilities/src/config.rs:67: loaded, fails at each call (Unreachable)','crates/forge-core/src/world/http.rs:154: an http mirror refused at load']),
        ('`endpoint: https://x # note`',['crates/forge-capabilities/src/config.rs:67: https://x (strict YAML)','crates/forge-tests/src/selector.rs:34: "https://x # note" (line match)'])],
 enforce='one generic reader in forge-core; validation of the shape at load in each owner')
J['origin of a configuration text']=dict(now='crates/forge-capabilities/src/error.rs:11',should='forge-capabilities::error',status='single',kinds={'crates/forge-capabilities/src/error.rs:19':'local'},enforce='type renamed apart from forge-check outcome::Origin')
J["pack's settings section"]=dict(now='crates/forge-packs/src/model/project.rs:215',should='forge-packs (settings Shape compiled once at load into a validator in the Catalog)',status='multi-same',
 extra=[('crates/forge-extensions/src/docker/compose/services.rs:143','copy')],
 enforce='Catalog holds the compiled validator; extensions read settings through a typed forge-sdk accessor generated from the pack shape')
J["path of Forge's layer of a tool"]=dict(now='crates/forge-tools/src/config/mod.rs:135',should='forge-tools::config (own_layer)',status='multi-differ',
 extra=[('crates/forge-apply/src/desired/tools.rs:157','copy'),('crates/forge-tools/src/config/mod.rs:459','copy')],
 kinds={'crates/forge-tools/src/config/mod.rs:152':'local','crates/forge-tools/src/config/mod.rs:160':'copy'},
 diffs=[('an owned-keys tool (no include layering)',['crates/forge-tools/src/config/mod.rs:135: `.forge/tools/<create or first location>`','crates/forge-tools/src/config/mod.rs:160: None (replaced_keys then warns about nothing)'])],
 enforce='FORGE_LAYERS private; own_layer the only producer of the path; forge_layer removed; forge-apply reads it from ConfigWrite')
J['personal directory and file path']=dict(now='none',should='forge-core (state paths: the personal directory and its file, ARCHITECTURE layer 0)',status='multi-same',
 extra=[('crates/forge-apply/src/desired/tools.rs:347','copy'),('crates/forge-tests/src/project.rs:237','test'),('crates/forge-tools/src/config/mod.rs:21','copy')],kinds={'crates/forge-app/src/project.rs:24':'copy'},
 enforce='one const PERSONAL_DIR in forge-core; the other spellings derive from it; CI pattern refusing ".forge/personal" literals elsewhere in product crates')
J['personal layer of a tool']=dict(now='crates/forge-tools/src/config/mod.rs:169',should='forge-tools::config',status='single',kinds={'crates/forge-apply/src/desired/tools.rs:210':'delegate','crates/forge-tools/src/config/mod.rs:177':'delegate'},enforce='personal_layer pub(crate)')
J['personal layer reach']=dict(now='crates/forge-packs/src/model/tool_config.rs:165',should='forge-packs::model::tool_config',status='single',enforce='model enum')
J['pieces of a template']=dict(now='crates/forge-core/src/template.rs:16',should='forge-core::template',status='single',kinds={'crates/forge-core/src/template.rs:8':'local'},enforce='Part made only by template::parts')
J['placeholders of a template']=dict(now='crates/forge-core/src/template.rs:45',should='forge-core::template',status='multi-differ',
 extra=[('crates/forge-packs/src/load/checks.rs:173','delegate'),('crates/forge-packs/src/load/items/enforce.rs:92','delegate'),('crates/forge-packs/src/load/items/policy.rs:134','delegate'),('crates/forge-tools/src/served.rs:250','copy')],
 kinds={'crates/forge-check/src/run/unit_data.rs:130':'copy','crates/forge-model/src/roles/parts.rs:127':'delegate','crates/forge-packs/src/load/checks.rs:108':'local','crates/forge-packs/src/model/values.rs:240':'copy','crates/forge-services/src/types/config.rs:230':'copy','crates/forge-core/tests/core.rs:30':'test'},
 diffs=[('template "{{name}}"',['crates/forge-core/src/template.rs:45: [] (literal Go action)','crates/forge-packs/src/model/values.rs:240: ["name"], the loader validates a placeholder the runtime never fills']),
        ('shell "echo \'{{role:docs}}\'"',['crates/forge-core/src/template.rs:45: []','crates/forge-check/src/run/unit_data.rs:130: ["docs"], the docs role\'s files are handed to a script that never names them']),
        ('"{role: x}" (space in the name)',['crates/forge-core/src/template.rs:45: not a placeholder','crates/forge-check/src/run/unit_data.rs:130: [" x"]']),
        ('"{a b}"',['crates/forge-core/src/template.rs:45: not a placeholder (whitespace)','crates/forge-services/src/types/config.rs:230: lone_placeholder Some("a b")'])],
 enforce='values::placeholders, shell_roles and lone_placeholder removed; template::parts the only scanner; CI pattern refusing split("{") / find(\'{\') template scans outside forge-core::template')
