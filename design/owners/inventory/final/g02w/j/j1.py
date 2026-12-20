J={}
J['0-based line of a byte offset']=dict(now='none',should='forge-core::text (a `line_of(text, offset)` beside lines.rs)',status='multi-same',
 extra=[('crates/forge-extensions/src/python/alembic/fk_index.rs:37','copy'),('crates/forge-check/src/exec/keys/doc.rs:69','copy'),('crates/forge-ecosystems/src/lsp.rs:206','copy')],
 kinds={'crates/forge-extensions/src/typescript/public_api.rs:292':'copy'},
 enforce='one pub fn in forge-core; CI pattern refusing `[..x].matches(\'\\n\').count()` and `filter(|&b| b == b\'\\n\').count()` outside it',
 newf=[dict(code='DUP',severity='drift',at='crates/forge-extensions/src/typescript/public_api.rs:292',others=['crates/forge-extensions/src/python/alembic/fk_index.rs:37','crates/forge-check/src/exec/keys/doc.rs:69','crates/forge-ecosystems/src/lsp.rs:206'],what='The line of a byte offset is counted inline four times (line_at, fk_index line_of closure, keys::doc offset line +1, lsp position); no forge-core owner.',evidence='text[..index].matches(\'\\n\').count() / s[..p].matches(\'\\n\').count() / text[..at].matches(\'\\n\').count() + 1 / before.bytes().filter(|&b| b == b\'\\n\').count()')])
J['Forge version a repository pins']=dict(now='crates/forge-launcher/src/pin.rs:64',should='forge-apply::record (the record wire reads the `forge` key; the launcher calls it, or forge-core gains the one forge.lock pin reader both use)',status='multi-differ',
 kinds={'crates/forge-launcher/src/pin.rs:89':'copy','crates/forge-tests/src/record.rs:54':'copy','crates/forge-apply/src/record.rs:406':'copy'},
 diffs=[('forge.lock whose first line is `"forge" = "1.2.3"` (quoted TOML key)',['crates/forge-apply/src/record.rs:406: forge 1.2.3','crates/forge-launcher/src/pin.rs:89: NoPin']),
        ('forge.lock with `claude_code_min = "2.1.295"` before `forge = "1.0.0"`',['crates/forge-apply/src/record.rs:406: forge 1.0.0','crates/forge-launcher/src/pin.rs:89: NoPin (apply --upgrade check at apply/ask.rs:66 sees Unreadable and skips the refusal)']),
        ('forge.lock first line `forge="1.2.3"` (no spaces)',['crates/forge-launcher/src/pin.rs:107: 1.2.3','crates/forge-tests/src/record.rs:54: no `forge = ` line found, a second forge key is inserted at the top (invalid TOML)'])],
 enforce='Record wire private to forge-apply::record with one pub fn pinned_version(path); launcher and harness call it; CI pattern refusing "forge = " string matching outside it')
J["Forge's layer of a tool"]=dict(now='crates/forge-tools/src/config/mod.rs:135',should='forge-tools::config (own_layer: one fn giving the layer path and its include value)',status='multi-same',
 extra=[('crates/forge-tools/src/config/mod.rs:135','owner'),('crates/forge-tools/src/config/mod.rs:160','copy')],
 kinds={'crates/forge-apply/src/desired/tools.rs:149':'copy','crates/forge-apply/src/desired/tools.rs:194':'delegate','crates/forge-tools/src/config/mod.rs:422':'local','crates/forge-tools/src/config/mod.rs:473':'local','crates/forge-tools/src/config/mod.rs:216':'local'},
 enforce='FORGE_LAYERS private to forge-tools::config; forge-apply asks config::own_layer for the path and include value instead of format!')
J["Forge's layers directory"]=dict(now='crates/forge-tools/src/config/mod.rs:19',should='forge-tools::config (FORGE_LAYERS, private)',status='single',
 enforce='make FORGE_LAYERS private to forge-tools::config; the other `.forge/...` constants named in same_as are different directories (state, personal) owned by forge-core paths')
J['INI default section name']=dict(now='crates/forge-core/src/ini.rs:48',should='forge-core::ini',status='single',enforce='private const of forge-core::ini')
J['INI sections and keys of a text']=dict(now='crates/forge-core/src/ini.rs:51',should='forge-core::ini (Ini::parse, extended with section and key line spans so editors locate through it)',status='multi-differ',
 extra=[('crates/forge-apply/src/setup/edit.rs:117','copy')],
 diffs=[('setup.cfg header with a trailing comment `[tool:pytest]  # pytest`',['crates/forge-core/src/ini.rs:51: section tool:pytest','crates/forge-extensions/src/python/pytest_settings/file.rs:203: no section (settings search gives up)','crates/forge-apply/src/setup/edit.rs:117: no section, appends a second [tool:pytest] header (DuplicateSection on the next Ini::parse)']),
        ('setup.cfg `[tool:pytest]\\nAddopts = -ra`',['crates/forge-core/src/ini.rs:51: key addopts (lowercased)','crates/forge-extensions/src/python/pytest_settings/file.rs:213: no addopts key (case-sensitive), a second addopts line is inserted'])],
 enforce='Ini exposes line spans; editors (forge-apply ini_add, pytest_settings) locate through it; CI pattern refusing `trim() == "[` outside forge-core::ini')
J['INI text invalid']=dict(now='crates/forge-core/src/ini.rs:8',should='forge-core::ini (IniError)',status='single',enforce='thiserror enum owned by forge-core::ini; only Ini::parse constructs it')
J['JSON number of a whole float']=dict(now='none',should='forge-core (one private number_of(f64) -> Value shared by yaml, toml_doc and jsonc; keypath::text formats numbers through it)',status='multi-differ',
 extra=[('crates/forge-core/src/toml_doc.rs:50','copy'),('crates/forge-core/src/jsonc.rs:254','copy'),('crates/forge-core/src/keypath.rs:16','copy')],
 diffs=[('a document with x = 1.0 read through each format',['crates/forge-core/src/yaml.rs:360: YAML `x: 1.0` -> integer 1','crates/forge-core/src/toml_doc.rs:50: TOML `x = 1.0` -> float 1.0','crates/forge-core/src/jsonc.rs:254: JSONC {"x": 1.0} -> float 1.0 (a key atom `equals: 1` holds only on the YAML file)']),
        ('the float 1e15',['crates/forge-core/src/yaml.rs:361: within 2^53, becomes integer 1000000000000000','crates/forge-core/src/keypath.rs:16: not below 1e15, printed "1000000000000000.0"'])],
 enforce='one private fn in forge-core called by the three readers; keypath::text formats through it')
J['JSON of key=value lines']=dict(now='crates/forge-packs/src/model/values.rs:343',should='forge-core (a key=value lines reader beside ini, since it is a data format the loader and readers both read)',status='single',enforce='private helper; DataFormat::KvLines reads only through it')
J['JSON pointer of key segments']=dict(now='crates/forge-packs/src/issues.rs:172',should='forge-core::json_edit (one JSON pointer escape and unescape)',status='multi-same',
 extra=[('crates/forge-tools/src/config/mod.rs:352','copy'),('crates/forge-tools/src/config/mod.rs:306','copy'),('crates/forge-apply/src/setup/edit.rs:38','copy'),('crates/forge-packs/src/model/support.rs:544','copy')],
 enforce='forge-core pointer type with escape/unescape; CI pattern refusing `replace(\'~\', "~0")` and `replace("~1"` outside it')
J['JSON value of a JSONC text']=dict(now='crates/forge-core/src/jsonc.rs:66',should='forge-core::jsonc',status='single',enforce='jsonc::parse is the only JSONC reader; serde_json::from_str on a JSONC path refused by CI pattern')
J['JSON value of a TOML text']=dict(now='crates/forge-core/src/toml_doc.rs:39',should='forge-core::toml_doc',status='multi-differ',
 extra=[('crates/forge-app/src/self_update.rs:30','copy')],
 diffs=[('an install marker install.toml that does not parse',['crates/forge-core/src/toml_doc.rs:39: TomlError','crates/forge-app/src/self_update.rs:30: None (no install method, error dropped)'])],
 enforce='clippy disallowed-methods on toml::from_str / str::parse::<toml::Value> outside forge-core::toml_doc')
J['JSON value of a TOML value']=dict(now='crates/forge-core/src/toml_doc.rs:46',should='forge-core::toml_doc',status='single',enforce='private to toml_doc; whole-float rule shared with yaml via number_of (see JSON number of a whole float)')
J['JSON value of a YAML text']=dict(now='crates/forge-core/src/yaml.rs:94',should='forge-core::yaml',status='single',
 kinds={'crates/forge-apply/src/setup/edit.rs:64':'delegate'},
 enforce='clippy disallowed-methods on serde_yaml/yaml-rust entry points outside forge-core::yaml')
J['JSON value of a plain YAML scalar']=dict(now='crates/forge-core/src/yaml.rs:295',should='forge-core::yaml (private)',status='multi-differ',
 extra=[('scripts/ci/schema_usage.py:123','copy')],
 diffs=[('a pack YAML value `~`, `null` or `0o17`',['crates/forge-core/src/yaml.rs:295: YAML 1.2 core schema (null, 15)','scripts/ci/schema_usage.py:123: PyYAML 1.1 rules (only booleans aligned)'])],
 enforce='resolve_plain private (pub(crate)); CI reads pack YAML through a schema or catalog dump of the binary instead of PyYAML')
J['JSON value of a text in a data format']=dict(now='crates/forge-packs/src/model/values.rs:301',should='forge-core (a DataFormat reader dispatch beside the format readers)',status='single',enforce='DataFormat::read is the only dispatch from format to reader')
J['JSON value of an ESLint flat config']=dict(now='crates/forge-tools/src/config/dialect.rs:550',should='pack data or pack code (typescript extension), not an engine crate (INV4)',status='single',enforce='move to the typescript pack code behind forge-sdk; architecture.py literal check')
J['JSON value of an INI text']=dict(now='crates/forge-core/src/ini.rs:96',should='forge-core::ini',status='single',enforce='private to forge-core::ini')
J['JSONC nesting limit']=dict(now='crates/forge-core/src/jsonc.rs:142',should='forge-core::jsonc',status='single',enforce='private const')
J['JSONC node with its span']=dict(now='crates/forge-core/src/jsonc.rs:9',should='forge-core::jsonc',status='single',enforce='type only the parser makes (private fields)')
J['JSONC text invalid']=dict(now='crates/forge-core/src/jsonc.rs:92',should='forge-core::jsonc (JsoncError)',status='single',enforce='thiserror enum; consumers keep it typed (no to_string at the boundary)')
J['JSONC tree of a text']=dict(now='crates/forge-core/src/jsonc.rs:126',should='forge-core::jsonc',status='single',enforce='the one JSONC parser; private Parser')
J['MCP server settings file']=dict(now='crates/forge-services/src/mcp/mod.rs:180',should='forge-services::mcp',status='single',enforce='settings_text pub(crate); read through forge-core fs with NotFound only as empty; write under a lock of the server home')
J['TOML table at a dotted path']=dict(now='crates/forge-core/src/toml_doc.rs:8',should='forge-core::toml_doc (table_mut and a read-only table walk, both accepting inline tables)',status='multi-differ',
 extra=[('crates/forge-ecosystems/src/python/mod.rs:209','copy'),('crates/forge-tools/src/config/dialect.rs:671','copy'),('crates/forge-apply/src/setup/edit.rs:148','copy')],
 kinds={'crates/forge-tools/src/config/dialect.rs:224':'delegate'},
 diffs=[('pyproject with an inline table `project = { name = "x" }`',['crates/forge-core/src/toml_doc.rs:8: None (as_table_mut)','crates/forge-ecosystems/src/python/mod.rs:209: edits it (as_table_like_mut)','crates/forge-tools/src/config/dialect.rs:671: walks it','crates/forge-apply/src/setup/edit.rs:148: no table, every key reported lacking']),
        ('a missing [project] table',['crates/forge-core/src/toml_doc.rs:8: creates it implicit','crates/forge-ecosystems/src/python/mod.rs:209: creates a non-implicit [project] header'])],
 enforce='CI pattern refusing toml_edit `entry(`/`as_table_mut` walks outside forge-core::toml_doc; toml_edit a dependency of forge-core only')
J['TOML text invalid']=dict(now='crates/forge-core/src/toml_doc.rs:31',should='forge-core::toml_doc (TomlError)',status='single',enforce='thiserror type of forge-core::toml_doc')
J['TOML value of a JSON value']=dict(now='crates/forge-core/src/toml_doc.rs:24',should='forge-core::toml_doc (returning a typed error, not None)',status='single',
 kinds={'crates/forge-tools/src/config/dialect.rs:204':'delegate'},
 enforce='value_of returns Result<_, NoTomlForm>; callers must handle the error (no silent skip)')
J['YAML merge keys applied']=dict(now='crates/forge-extensions/src/docker/compose/services.rs:218',should='forge-core::yaml (lenient reader applies `<<` merges)',status='single',enforce='merge semantics in the one YAML reader; pack code reads compose through it')
J['YAML text invalid']=dict(now='crates/forge-core/src/yaml.rs:14',should='forge-core::yaml (YamlError)',status='single',enforce='thiserror enum of forge-core::yaml')
