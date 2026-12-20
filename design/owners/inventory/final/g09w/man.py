# Manual decisions for g09-code-cli. Run: python3 man.py -> manual.json
import json
C = 'crates/'
M = {}
def d(name, **kw):
    M[name] = kw
def D(inp, *ans):
    return {'input': inp, 'answers': list(ans)}

# ---------- spec-only concepts (implementations found by grep) ----------
d('--yes accepts every setup', st='single', on=C+'forge-app/src/apply/mod.rs:35', os='forge_app::apply',
  add={C+'forge-app/src/apply/mod.rs:35': 'owner', C+'forge-app/src/apply/mod.rs:48': 'local', C+'forge-app/src/apply/ask.rs:90': 'local',
       C+'forge-app/src/apply/round.rs:64': 'local', C+'forge-tests/tests/forge/s05_norms_capabilities_setups/setups.rs:207': 'test'},
  enf='ApplyFlags.yes is read only inside forge-app apply (pub(crate)); the asking decision stays in ApplyFlags::asks (mod.rs:48)')
d('accept entries applied by a run', st='single', on=C+'forge-check/src/run/steps.rs:237', os='forge_check::run',
  add={C+'forge-check/src/run/steps.rs:237': 'owner', C+'forge-check/src/exec/action/code.rs:97': 'local', C+'forge-sdk/src/action.rs:288': 'local'},
  enf='Dispositions is the only reader of the accepts; ActionRequest has no accept field (a type pack code cannot receive)')
d('dry run of a setup command', st='single', on=C+'forge-app/src/apply/round.rs:244', os='forge_app (apply round and remove, each its own command)',
  add={C+'forge-app/src/apply/mod.rs:33': 'local', C+'forge-app/src/apply/round.rs:123': 'local', C+'forge-app/src/apply/round.rs:244': 'owner',
       C+'forge-app/src/remove.rs:23': 'local', C+'forge-app/src/remove.rs:96': 'owner',
       C+'forge-tests/tests/forge/s10_apply/record.rs:91': 'test', C+'forge-tests/tests/forge/s10_apply/record.rs:102': 'test'},
  enf='each command keeps its own flag; both print through the change-set renderer (report::diff) so the dry-run text has one owner')
d('pack validate on a directory', st='single', on=C+'forge-app/src/pack/mod.rs:46', os='forge_app::pack',
  add={C+'forge-app/src/pack/mod.rs:46': 'owner', C+'forge-app/src/project.rs:117': 'delegate', C+'forge-packs/src/source.rs:100': 'delegate',
       C+'forge-tests/tests/forge/s02_packs/validation.rs:105': 'test'},
  enf='Source::Directory is built only by forge-app project.rs; validate is its only caller')
d('spec references in pack data comments', st='no-owner', on='none', os='spec (ids NN.NN) - recorded under g11 "stale references in pack comments"',
  definition='spec section references written in pack data comments; the same question as g11\'s "stale references in pack comments" (p1/k25 finding 40), whose ledger carries the implementations and the DOC finding',
  enf='CI pattern: a `§N.N` or spec id in packs/** must name an existing NN.NN item (one script over spec/*.md)')
d('pack settings handed to an extension', st='multi-differ', on='none', os='forge_check::exec::action::code (one UnitRequest builder taking the code entry\'s pack)',
  add={C+'forge-app/src/pipeline.rs:328': 'copy', C+'forge-check/src/run/unit_data.rs:33': 'copy', C+'forge-sdk/src/action.rs:317': 'local'},
  diffs=[D('a project rule in .forge/ (Owner::Project) whose action is python/condor, with python\'s section in forge.yaml settings',
           'crates/forge-check/src/run/unit_data.rs:33: null (pack_of(rule) is None for a project rule)',
           'crates/forge-app/src/pipeline.rs:328: the python section (code.pack())'),
         D('a rule of pack A calling pack B\'s extension', 'unit_data.rs:33: A\'s section', 'pipeline.rs:328 and the UnitRequest doc (action.rs:317): B\'s section')],
  findings=[{'code': 'DUP', 'family': 'sdk', 'at': C+'forge-check/src/run/unit_data.rs:33', 'others': [C+'forge-app/src/pipeline.rs:328', C+'forge-sdk/src/action.rs:317'],
             'what': 'Check extensions get the settings of the rule\'s owner pack; setup extensions (and the UnitRequest doc) get the code entry\'s pack\'s section.',
             'evidence': 'unit_data.rs:33 `pack_of(rule).and_then(|p| self.settings.get(p))`; pipeline.rs:328 `config.settings.get(code.pack())`',
             'severity': 'defect', 'input': 'a project rule in .forge/ whose action is python/condor, with python\'s section in forge.yaml settings: the extension reads null', 'gap': 'G1', 'src': ['conv/fresh-r0:23']}],
  enf='settings taken from the code entry\'s pack inside the one UnitRequest builder; unit_data stops reading settings')

# ---------- A ----------
d('Alembic revision files', st='single', on=C+'forge-extensions/src/python/alembic/mod.rs:33', os='forge_extensions::python::alembic',
  enf='targets()/heads() private to the alembic module; squawk and fk-index call them (prisma-drops reads its own Prisma migrations)')
d('Claude Code minimum version', st='multi-same', on=C+'forge-apply/src/desired/mod.rs:31', os='forge_apply::desired (a Version const parsed once)',
  add={C+'forge-apply/src/desired/mod.rs:31': 'owner', C+'forge-app/src/apply/ask.rs:35': 'delegate', 'tests/e2e-cc/in-container/setup.sh:7': 'copy'},
  diffs=[], enf='CLAUDE_CODE_MIN as a Version const (const fn or LazyLock with expect); the e2e harness reads it from `claude-forge --version`-style output or a generated file instead of a literal')
d("Forge's release repository", st='multi-same', on='none', os='forge_core (one REPOSITORY const; download base, cargo line and install line built from it)',
  kinds={C+'forge-core/src/world/env.rs:15': 'copy', C+'forge-app/src/self_update.rs:14': 'copy', C+'forge-app/src/host/hooks.rs:119': 'copy'},
  drop_impl=['install.sh:43'], add={'install.sh:2': 'copy', 'install.sh:21': 'copy', 'install.sh:35': 'copy'}, diffs=[],
  enf='One const in forge-core; CI pattern check for `github.com/mde-pach/claude-forge` outside it (install.sh checked by a test)')
d('OpenAPI lint candidates on added lines', st='single', on=C+'forge-extensions/src/openapi/specs.rs:75', os='forge_extensions::openapi::specs',
  kinds={C+'forge-extensions/src/typescript/snapshot_stale.rs:108': 'local'},
  enf='private to the openapi module; snapshot-stale\'s added-line test answers its own question (output values on added lines)')

# ---------- P ----------
d('PEP 503 normalised name', st='multi-differ', on=C+'forge-ecosystems/src/python/mod.rs:48', os='forge_ecosystems::python (pep503 names code, reached through the Registry port)',
  kinds={C+'forge-ecosystems/src/python/mod.rs:48': 'owner', C+'forge-ecosystems/src/python/mod.rs:49': 'local', C+'forge-ecosystems/src/python/reach.rs:273': 'copy',
         C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:22': 'copy', C+'forge-check/src/manifest.rs:30': 'delegate', C+'forge-model/src/deps.rs:258': 'delegate',
         C+'forge-model/src/ports.rs:250': 'delegate', C+'forge-sdk/src/ecosystem.rs:78': 'delegate', C+'forge-sdk/src/ecosystem.rs:82': 'delegate', C+'forge-sdk/src/ecosystem.rs:256': 'delegate'},
  diffs=[D("'_foo'", 'crates/forge-ecosystems/src/python/reach.rs:273: foo', 'crates/forge-ecosystems/src/python/mod.rs:48 and new_deps/pypi.rs:22: -foo')],
  enf='pep503 private behind the names code; reach and new-deps call Registry::normalise("pep503", name); clippy disallowed-methods on a local `[-_.]+` regex outside forge-ecosystems python')
d('PEP 508 requirement', st='multi-differ', on=C+'forge-ecosystems/src/python/requirements.rs:82', os='forge_ecosystems::python::requirements',
  kinds={C+'forge-ecosystems/src/python/requirements.rs:91': 'local', C+'forge-ecosystems/src/python/requirements.rs:92': 'local',
         C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:126': 'copy', C+'forge-ecosystems/src/python/mod.rs:53': 'delegate'},
  diffs=[D('`pkg @ https://x/pkg.whl`', 'crates/forge-ecosystems/src/python/requirements.rs:82 Requirement::parse: pkg',
           'crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:126 requirement_name: None (not looked up on PyPI)')],
  enf='Requirement::parse the only PEP 508 reader; new-deps receives names through the request\'s dependencies (pypi form)')
d('Python language dependency', st='single', on=C+'forge-ecosystems/src/python/mod.rs:70', os='forge_ecosystems::python',
  kinds={C+'forge-ecosystems/src/python/mod.rs:102': 'local', C+'forge-ecosystems/src/python/mod.rs:104': 'local'},
  enf='form functions private to forge-ecosystems python, registered by name')
d('Python source structure read by text', st='multi-differ', on=C+'forge-extensions/src/support/pyast.rs:54', os='forge_extensions::support::pyast',
  kinds={C+'forge-extensions/src/support/pyast.rs:54': 'owner', C+'forge-extensions/src/python/alembic/fk_index.rs:124': 'copy', C+'forge-extensions/src/python/alembic/fk_index.rs:165': 'copy',
         C+'forge-extensions/src/python/condor.rs:302': 'copy', C+'forge-extensions/src/python/env_example.rs:27': 'copy', C+'forge-extensions/src/python/env_example.rs:63': 'copy',
         C+'forge-extensions/src/docs/mentions.rs:205': 'copy', C+'forge-ecosystems/src/python/imports.rs:4': 'copy', C+'forge-ecosystems/src/python/imports.rs:15': 'copy'},
  enf='fk_index, condor, env_example and docs-mentions read Python through pyast; forge-ecosystems imports moves onto the same tree reader (or the type server); CI check forbidding `^[^ \\t#]` body regexes in forge-extensions')
d('SDK mirror of core output kinds', st='multi-same', on=C+'forge-core/src/output.rs:17', os='forge_core::output (the SDK re-exports Severity/NoteKind; add Deserialize/JsonSchema)',
  kinds={C+'forge-core/src/output.rs:17': 'owner', C+'forge-core/src/output.rs:191': 'owner', C+'forge-sdk/src/action.rs:27': 'copy', C+'forge-sdk/src/action.rs:35': 'copy',
         C+'forge-sdk/src/action.rs:487': 'glue', C+'forge-sdk/src/action.rs:503': 'glue', C+'forge-tools/src/sdk.rs:156': 'glue', C+'forge-tools/src/sdk.rs:219': 'glue',
         C+'forge-check/src/exec/mod.rs:370': 'glue', C+'forge-check/src/functions/locks.rs:31': 'glue', C+'forge-check/src/exec/action/code.rs:170': 'glue', C+'forge-packs/src/model/items.rs:126': 'copy'},
  diffs=[], enf='Delete forge-sdk Severity/NoteKind and re-export forge-core\'s; one From<packs Severity> in forge-check')
d('TypeScript declarations read as text', st='single', on=C+'forge-ecosystems/src/typescript/tsscan/mod.rs:1', os='forge_ecosystems::typescript::tsscan',
  kinds={C+'forge-ecosystems/src/typescript/tsscan/names.rs:1': 'local', C+'forge-ecosystems/src/typescript/tsscan/names.rs:69': 'local', C+'forge-sdk/src/types.rs:129': 'delegate'},
  findings=[{'code': 'NAME', 'family': 'ecosystems', 'at': C+'forge-ecosystems/src/typescript/tsscan/names.rs:29', 'others': [C+'forge-ecosystems/src/typescript/tsscan/names.rs:82'],
             'what': 'The byte before `type` is tested with is_word(.., false), so in `$type Foo` the `type` is read as a keyword although TypeScript identifiers include `$`.',
             'evidence': 'names.rs:29 and :82 `is_word(.., false)` on the byte before `type`', 'severity': 'smell', 'input': '', 'gap': 'G2', 'src': ['ver/g09:missed4']}],
  enf='tsscan stays pub(crate) in forge-ecosystems; the SDK Decl is only its answer type')
d('a level made ready', st='single', on=C+'forge-app/src/check.rs:188', os='forge_app::check',
  kinds={C+'forge-app/src/analysis.rs:1': 'delegate', C+'forge-app/src/analysis.rs:24': 'delegate', C+'forge-app/src/analysis.rs:64': 'delegate',
         C+'forge-app/src/check.rs:128': 'owner', C+'forge-app/src/check.rs:158': 'owner', C+'forge-app/src/check.rs:188': 'owner',
         C+'forge-app/src/pipeline.rs:1': 'local', C+'forge-app/src/exit.rs:75': 'local'},
  diffs=[], enf='analysis builds its pass from checking() (it already does, ver M54); Checker fields pub(crate) only')
d('action request scratch directory', st='single', on=C+'forge-check/src/exec/action/code.rs:146', os='forge_check::exec::action::code',
  kinds={C+'forge-check/src/exec/action/code.rs:146': 'owner', C+'forge-tools/src/sdk.rs:214': 'local', C+'forge-extensions/src/support/mod.rs:125': 'local'},
  enf='the request builder is the only place making the call\'s scratch directory; its create_dir_all error returned (ERR)')
d('append unless present', st='multi-same', on='none', os='forge_core (one push_unique helper, or IndexSet)',
  kinds={C+'forge-apply/src/desired/mod.rs:226': 'copy', C+'forge-apply/src/desired/tools.rs:101': 'copy', C+'forge-ecosystems/src/python/environment.rs:56': 'copy',
         C+'forge-ecosystems/src/python/probe.rs:40': 'copy', C+'forge-ecosystems/src/type_server.rs:212': 'copy', C+'forge-ecosystems/src/typescript/types.rs:57': 'copy',
         C+'forge-extensions/src/typescript/public_api.rs:199': 'copy'}, diffs=[],
  enf='one forge-core helper; CI pattern for `if !x.contains(&y) { x.push(y) }`')
d("apply's tour", st='single', on=C+'forge-cli/src/tour.rs:44', os='forge_cli::tour (screen); forge_app::apply::tour (stages built from the plan)',
  kinds={C+'forge-app/src/apply/tour.rs:1': 'owner', C+'forge-app/src/port.rs:84': 'delegate', C+'forge-app/src/port.rs:171': 'delegate',
         C+'forge-core/src/ids.rs:248': 'delegate', C+'forge-packs/src/model/mod.rs:55': 'delegate', C+'forge-cli/src/tour.rs:64': 'owner', C+'forge-cli/src/tour.rs:1': 'owner'},
  diffs=[], enf='The tour receives PackId (typed) and calls PackId::depth/last; CI check for rsplit(\'/\') on ids in forge-cli')
d('body of a top-level Python function', st='multi-differ', on='none', os='forge_extensions::support::pyast (body of a definition)',
  kinds={C+'forge-extensions/src/python/alembic/fk_index.rs:165': 'copy'}, add={C+'forge-extensions/src/support/pyast.rs:54': 'owner'},
  diffs=[D('upgrade() with op.execute("""\\nCREATE INDEX ix_t_user ON t (user_id)\\n""")', 'crates/forge-extensions/src/python/alembic/fk_index.rs:165 function_body: ends at the column-0 CREATE INDEX line (user_id reported unindexed)', 'crates/forge-extensions/src/support/pyast.rs:54 body: includes it')],
  enf='fk_index reads the revision through pyast')
d('calendar arithmetic', st='no-owner', on='none', os='forge_core (a time module: civil dates, ISO 8601, DAY)', diffs=[],
  enf='one forge-core time module; CI pattern for 86_400 / 86400 outside it')
d('candidate built by pack code', st='multi-same', on=C+'forge-sdk/src/action.rs:429', os='forge_sdk::action (Candidate::at_file, at_line, nowhere)',
  kinds={C+'forge-check/src/functions/mod.rs:134': 'copy', C+'forge-check/src/functions/mod.rs:139': 'copy', C+'forge-extensions/src/support/mod.rs:226': 'copy',
         C+'forge-extensions/src/support/mod.rs:235': 'copy', C+'forge-extensions/src/support/mod.rs:241': 'copy'}, diffs=[],
  findings=[{'code': 'DUP', 'family': 'sdk', 'at': C+'forge-sdk/src/action.rs:461', 'others': [C+'forge-check/src/outcome.rs:28', C+'forge-sdk/src/tools.rs:91', C+'forge-tools/src/read/mod.rs:87', C+'forge-tools/src/sdk.rs:151'],
             'what': 'Hit, ToolFinding, sdk Candidate and core Finding hold the same fields with field-by-field conversions; two pub types named Candidate mean different things (check: finding+origin, sdk: raw finding).',
             'evidence': 'outcome.rs:28 Candidate{finding,origin}; action.rs:461 Candidate{location,message,code,severity}; tools.rs:91 ToolFinding{...}; read/mod.rs:87 Hit{...}; sdk.rs:151 Hit->ToolFinding field by field',
             'severity': 'drift', 'input': '', 'gap': 'G1', 'src': ['conv/fresh-r0:0']}],
  enf='Candidate constructors on the SDK type; extensions\' Call::at_line and engine at_file delegate; one finding type below the process boundary (forge-core Finding) that Hit and ToolFinding reuse')
d('candidate of a tool finding', st='multi-differ', on='none', os='forge_extensions::support (Call::candidate_of(&ToolFinding))',
  kinds={C+'forge-extensions/src/kubernetes/manifests.rs:69': 'copy', C+'forge-extensions/src/openapi/specs.rs:98': 'copy', C+'forge-extensions/src/terraform/tflint.rs:104': 'copy', C+'forge-extensions/src/support/mod.rs:226': 'delegate'},
  enf='one Call::candidate_of in support; the three checks call it')
d('change as pack code reads it', st='multi-differ', on='none', os='forge_sdk (Change/FileView: text_now, text_at_base, existed), used by engine functions and extensions',
  kinds={C+'forge-check/src/functions/mod.rs:77': 'copy', C+'forge-check/src/functions/mod.rs:82': 'copy', C+'forge-check/src/functions/mod.rs:86': 'copy', C+'forge-check/src/functions/mod.rs:94': 'copy',
         C+'forge-check/src/functions/mod.rs:99': 'copy', C+'forge-check/src/functions/mod.rs:104': 'copy', C+'forge-check/src/functions/mod.rs:109': 'copy', C+'forge-check/src/functions/mod.rs:115': 'copy',
         C+'forge-check/src/functions/mod.rs:124': 'copy', C+'forge-extensions/src/support/mod.rs:134': 'copy', C+'forge-extensions/src/support/mod.rs:143': 'copy', C+'forge-extensions/src/support/mod.rs:149': 'copy',
         C+'forge-sdk/src/action.rs:154': 'owner', C+'forge-sdk/src/action.rs:159': 'owner', C+'forge-sdk/src/files.rs:55': 'owner', C+'forge-sdk/src/files.rs:65': 'owner'},
  enf='Change.changed private (sorted on construction); Moments and Call::before go; one FileView-based reader in forge-sdk')
d('char boundary at or before an offset', st='multi-same', on=C+'forge-ecosystems/src/lsp.rs:237', os='std str::floor_char_boundary (or one forge-core text helper)',
  kinds={C+'forge-ecosystems/src/lsp.rs:237': 'owner'}, diffs=[], enf='clippy disallowed-methods is not applicable; CI pattern `!.*is_char_boundary` loops outside the helper')
d('choices of a tour step', st='single', on=C+'forge-cli/src/tour.rs:22', os='forge_cli::tour (one table per row kind)', diffs=[],
  enf='one const table (labels, writes, bind) read by key() and the painter')
d('closed stdout', st='multi-same', on=C+'forge-app/src/port.rs:15', os='forge_app::port (StdoutClosed, wrapped by AppError via #[from])',
  kinds={C+'forge-app/src/port.rs:15': 'owner', C+'forge-app/src/exit.rs:45': 'copy', C+'forge-app/src/exit.rs:118': 'glue'}, diffs=[],
  findings=[{'code': 'DUP', 'family': 'cli-composition', 'at': C+'forge-app/src/exit.rs:44', 'others': [C+'forge-app/src/port.rs:13', C+'forge-app/src/exit.rs:117'],
             'what': 'Two error types carry the same \'stdout is closed\' meaning and text; AppError does not wrap port::StdoutClosed (From drops the value).',
             'evidence': 'port.rs:13 #[error("stdout is closed")] struct StdoutClosed; exit.rs:44 AppError::StdoutClosed; exit.rs:117 From<StdoutClosed>', 'severity': 'smell', 'input': '', 'gap': 'G1', 'src': ['conv/fresh-r0:11']}],
  enf='AppError::StdoutClosed(#[from] StdoutClosed)')
d('code bytes of TypeScript source', st='single', on=C+'forge-ecosystems/src/typescript/tsscan/mod.rs:11', os='forge_ecosystems::typescript::tsscan',
  enf='tsscan walker pub(crate); names.rs and members.rs use it')
d('context of a command', st='single', on=C+'forge-app/src/context.rs:14', os='forge_app::context',
  kinds={C+'forge-app/src/context.rs:1': 'owner', C+'forge-app/src/context.rs:40': 'local', C+'forge-app/src/wiring.rs:1': 'delegate'},
  enf='Context is built only by forge-cli main (the composition root)')
d('crate layering', st='multi-differ', on='ARCHITECTURE.md:36', os='one machine-readable map (workspace.metadata.layers in Cargo.toml) read by the suite test and rendered into ARCHITECTURE.md',
  kinds={'ARCHITECTURE.md:56': 'owner', C+'forge-tests/tests/forge/main.rs:34': 'copy', C+'forge-tests/tests/forge/main.rs:53': 'copy',
         'docs/src/content/docs/contributing/internals.mdx:29': 'copy', 'scripts/codemap/cargo.py:30': 'copy'},
  enf='the layer table lives once in Cargo metadata; the suite test and codemap read it; internals.mdx links instead of copying')
d('cycle through a node of a graph', st='single', on=C+'forge-packs/src/load/mod.rs:345', os='forge_packs::load',
  kinds={C+'forge-packs/src/load/eco.rs:160': 'delegate', C+'forge-packs/src/load/packs.rs:124': 'delegate', C+'forge-packs/src/load/support.rs:55': 'delegate', C+'forge-packs/src/load/mod.rs:345': 'owner'},
  diffs=[], drop_dup_at=[C+'forge-packs/src/load/eco.rs:160'], enf='find_cycle pub(crate) in load; callers pass edges')
d('data name of an extension', st='single', on=C+'forge-sdk/src/registry.rs:195', os='forge_sdk::registry (data::<T>(name) registers name and schema)',
  add={C+'forge-sdk/src/registry.rs:195': 'owner'},
  enf='each extension declares its data name once at registration; the loader checks the pack\'s `data:` names against the registry inventory (load/code.rs:77)')
d('debug text of code', st='single', on=C+'forge-sdk/src/registry.rs:86', os='forge_sdk::registry',
  kinds={C+'forge-check/src/functions/mod.rs:33': 'local'}, enf='each type keeps its own Debug impl (two types, no shared text)')
d('declared data', st='multi-same', on=C+'forge-sdk/src/data.rs:15', os='forge_sdk::data (DataSet, with one `<data>.<key>` entry lookup)',
  kinds={C+'forge-sdk/src/data.rs:1': 'owner', C+'forge-sdk/src/data.rs:15': 'owner', C+'forge-sdk/src/data.rs:19': 'glue', C+'forge-tools/src/sdk.rs:199': 'copy'},
  add={C+'forge-check/src/exec/action.rs:204': 'copy', C+'forge-check/src/exec/action.rs:210': 'copy'}, diffs=[],
  patch={'DUP '+C+'forge-tools/src/sdk.rs:199': {'severity': 'drift', 'input': '', 'others': [C+'forge-check/src/exec/action.rs:204', C+'forge-check/src/exec/action.rs:210']}},
  enf='DataSet::entry("<data>.<key>") in forge-sdk used by forge-check and forge-tools')
d('declared inputs of a request', st='multi-same', on='none', os='forge_sdk (DataSet::declared(catalog, kind, name))',
  kinds={C+'forge-app/src/wiring.rs:36': 'copy', C+'forge-check/src/exec/action/code.rs:90': 'copy', C+'forge-check/src/exec/action/code.rs:106': 'copy', C+'forge-sdk/src/error.rs:9': 'owner', C+'forge-sdk/src/error.rs:25': 'owner'},
  diffs=[], enf='one builder of the declared data map in forge-sdk; forge-app and forge-check call it')
d('definitions on a changed line', st='single', on=C+'forge-extensions/src/docs/mentions.rs:42', os='forge_extensions::docs::mentions (definition syntax from pack data per language)',
  kinds={C+'forge-extensions/src/support/pyast.rs:77': 'delegate'}, enf='private to docs-mentions; language syntax moved to the pack\'s data (INV4)')
d('dependencies directory of a language', st='multi-differ', on='none', os='forge_ecosystems::type_server (one DEPENDENCIES per language, used by declared_in and library_root)',
  kinds={C+'forge-ecosystems/src/python/types.rs:58': 'copy', C+'forge-ecosystems/src/typescript/types.rs:150': 'copy'},
  enf='the trait const is the only spelling; library_root reads it')
d('dependencies of a Poetry/Pipenv constraints table', st='multi-differ', on=C+'forge-ecosystems/src/python/mod.rs:135', os='forge_ecosystems::python (constraints form; extensions read the request\'s dependencies)',
  kinds={C+'forge-ecosystems/src/python/mod.rs:135': 'owner', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:15': 'copy', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:19': 'copy', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:56': 'copy'},
  diffs=[D('`python` under tool.poetry.dependencies', 'crates/forge-ecosystems/src/python/mod.rs:135 (pack data form): read as a dependency', 'crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:19 NOT_PACKAGES: skipped')],
  enf='new-deps reads dependencies now and at base from the request')
d('dependencies of an npm ranges form', st='multi-same', on=C+'forge-ecosystems/src/typescript/mod.rs:41', os='forge_ecosystems::typescript (ranges form)',
  kinds={C+'forge-ecosystems/src/typescript/mod.rs:41': 'owner', C+'forge-extensions/src/supply_chain/new_deps/npm.rs:12': 'copy', C+'forge-extensions/src/supply_chain/new_deps/npm.rs:15': 'copy'},
  diffs=[], enf='new-deps reads dependencies from the request (now and at base) instead of re-parsing package.json')
d('dependency a manifest declares', st='multi-differ', on='packs/typescript/ecosystem.yaml:40', os='pack data ecosystem.yaml dependencies (read by forge-packs/forge-model); extensions receive the result through the request',
  kinds={C+'forge-ecosystems/src/typescript/mod.rs:146': 'copy', C+'forge-ecosystems/src/typescript/mod.rs:202': 'copy', C+'forge-extensions/src/supply_chain/new_deps/npm.rs:12': 'copy',
         C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:11': 'copy', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:15': 'copy', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:19': 'copy',
         C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:106': 'copy', C+'forge-extensions/src/docker/compose/advice.rs:71': 'copy', C+'forge-extensions/src/support/mod.rs:288': 'delegate',
         C+'forge-model/src/facts.rs:267': 'delegate'},
  drop_impl=[C+'forge-model/src/deps.rs:16'],
  enf='extensions read req.dependencies through Setup/Call::depends_on only; the section lists exist only in ecosystem.yaml (CI pattern for "devDependencies" in crates/)')
d('dependency names a pyproject declares', st='multi-differ', on='packs/python/ecosystem.yaml:71', os='pack data ecosystem.yaml (pyproject keys), read by the engine',
  kinds={C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:106': 'copy', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:11': 'copy'}, add={'packs/python/ecosystem.yaml:71': 'owner'},
  diffs=[D('a manager added to the packs (pdm\'s tool.pdm.dev-dependencies)', 'packs/python ecosystem.yaml (engine): read', 'crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:11 REQUIREMENT_KEYS: not read')],
  enf='new-deps takes dependencies from the request')
d('detached download', st='multi-same', on=C+'forge-launcher/src/lib.rs:246', os='forge_launcher (spawn) with the words taken from forge-cli\'s clap Internal::DownloadForge',
  kinds={C+'forge-launcher/src/lib.rs:246': 'owner', C+'forge-launcher/src/lib.rs:38': 'copy'}, add={C+'forge-cli/src/cli.rs:240': 'copy'}, diffs=[],
  enf='a test asserts BACKGROUND_DOWNLOAD parses with clap into Internal::DownloadForge')
d('directories never scanned as project sources', st='multi-differ', on=C+'forge-model/src/files.rs:15', os='forge_model::files (is_forges_own), handed to pack code through the request listing',
  kinds={C+'forge-model/src/files.rs:15': 'owner', C+'forge-extensions/src/python/condor.rs:278': 'copy', C+'forge-app/src/hook/snapshot.rs:20': 'copy'},
  enf='pack code lists files only through the request; snapshot uses is_forges_own')
d('docker socket of this machine', st='single', on=C+'forge-ecosystems/src/docker/socket.rs:21', os='forge_ecosystems::docker',
  kinds={C+'forge-ecosystems/src/docker/mod.rs:1': 'owner', C+'forge-ecosystems/src/docker/mod.rs:28': 'local', C+'forge-ecosystems/src/docker/mod.rs:37': 'local', C+'forge-ecosystems/src/docker/mod.rs:48': 'local',
         C+'forge-ecosystems/src/docker/socket.rs:1': 'owner', C+'forge-ecosystems/src/docker/socket.rs:21': 'owner'},
  enf='socket lookup private to the docker module; home directory from Env::home_dir only')
d('ecosystem code contracts', st='single', on=C+'forge-sdk/src/ecosystem.rs:1', os='forge_sdk::ecosystem',
  kinds={C+'forge-ecosystems/src/python/mod.rs:46': 'delegate', C+'forge-ecosystems/src/python/modules.rs:11': 'delegate', C+'forge-ecosystems/src/typescript/mod.rs:34': 'delegate'},
  enf='contracts are fn types in forge-sdk; implementations registered through Registry only')
d('ecosystem declaration', st='single', on=C+'forge-packs/src/model/ecosystem.rs:16', os='forge_packs::model::ecosystem (wire in load/eco.rs)',
  kinds={C+'forge-packs/src/load/eco.rs:306': 'delegate', C+'forge-packs/src/model/ecosystem.rs:218': 'owner'},
  enf='wire types pub(crate); only load/eco.rs builds the model')
d('engine built-ins registered', st='single', on=C+'forge-check/src/functions/mod.rs:60', os='forge_check::functions',
  kinds={C+'forge-check/src/functions/mod.rs:60': 'owner', C+'forge-sdk/src/registry.rs:212': 'delegate'},
  enf='FUNCTIONS table private; registry.add_builtin called only from it')
d('engine function call', st='single', on=C+'forge-sdk/src/action.rs:22', os='forge_sdk::action (CheckFn: request in, response out)',
  kinds={C+'forge-check/src/exec/mod.rs:36': 'delegate', C+'forge-extensions/src/support/mod.rs:100': 'delegate', C+'forge-packs/src/wire/rule.rs:242': 'local', C+'forge-sdk/src/action.rs:1': 'owner'},
  enf='every function and extension has the CheckFn signature (type only the SDK defines)')
d('engine functions and pack checks by name', st='multi-differ', on=C+'forge-check/src/functions/mod.rs:53', os='forge_check::exec::action::code (the one call path; forge internal goes through it)',
  kinds={C+'forge-check/src/exec/mod.rs:38': 'delegate', C+'forge-check/src/functions/mod.rs:26': 'owner'}, add={C+'forge-cli/src/internal.rs:44': 'copy', C+'forge-check/src/exec/action/code.rs:22': 'owner', C+'forge-check/src/exec/action/code.rs:40': 'owner'},
  diffs=[D('an extension whose check entry `runs` excludes the trigger, called through `forge internal <function>`', 'crates/forge-check/src/exec/action/code.rs:48: not run (08.66 gate)', 'crates/forge-cli/src/internal.rs:44: run (no gate)'),
         D('an extension that panics', 'code.rs (catch_unwind): \'the extension broke\' forge-failure', 'internal.rs:44: the process aborts'),
         D('test-edits through forge internal', 'code.rs: the session\'s ApprovedTests', 'internal.rs:44: empty ApprovedTests (approvals ignored)')],
  findings=[{'code': 'DUP', 'family': 'sdk', 'at': C+'forge-cli/src/internal.rs:44', 'others': [C+'forge-check/src/exec/action/code.rs:22', C+'forge-check/src/exec/action/code.rs:40', C+'forge-sdk/src/registry.rs:222'],
             'what': '`forge internal <function>` re-decides the call: no runs-trigger gate, no catch_unwind, empty ApprovedTests, NoTools; registry.rs:222 claims the name was checked against the Catalog but internal.rs never checks it. No product code spawns it and no test calls it.',
             'evidence': 'internal.rs:44 Engine::call by a raw command-line name; code.rs:48 has the gate; ApprovedTests::new() empty; Ports::of(world,&NoTools)',
             'severity': 'drift', 'input': 'an extension that panics called through forge internal: the process aborts instead of a forge-failure', 'gap': 'G1', 'src': ['conv/fresh-r0:25']}],
  enf='forge internal calls forge-check\'s code.rs entry (one call path); Engine::call pub(crate)')
d('env-example check', st='single', on=C+'forge-extensions/src/support/env_template.rs:1', os='forge_extensions::support::env_template',
  kinds={C+'forge-extensions/src/python/env_example.rs:1': 'delegate', C+'forge-extensions/src/typescript/env_example.rs:1': 'delegate'},
  enf='the two language extensions only read their settings fields and hand them to env_template')
d('environment activation', st='single', on=C+'forge-packs/src/model/environment.rs:58', os='forge_packs::model::environment (data) and forge_app::activate (the act)',
  kinds={C+'forge-app/src/hook/decide/mod.rs:112': 'local'}, enf='activation exports built only by forge-app activate')
d('environment entry as written', st='single', on=C+'forge-packs/src/wire/ecosystem.rs:99', os='forge_packs::wire::ecosystem (wire) -> model::environment',
  kinds={C+'forge-packs/src/model/ecosystem.rs:152': 'delegate', C+'forge-packs/src/model/environment.rs:35': 'delegate'},
  enf='wire types pub(crate)')
d('extensions shared support', st='single', on=C+'forge-extensions/src/support/mod.rs:1', os='forge_extensions::support',
  kinds={C+'forge-extensions/src/lib.rs:1': 'glue'}, enf='support stays pub(crate)')
d('failure met through the SDK', st='single', on=C+'forge-sdk/src/error.rs:22', os='forge_sdk::error (SdkError)',
  kinds={C+'forge-extensions/src/support/mod.rs:39': 'delegate'}, enf='ExtError wraps SdkError (#[from]); no stringified failures')
d('file of a dotted Python module', st='multi-differ', on='none', os='forge_ecosystems::python (module resolution exposed through the SDK)',
  kinds={C+'forge-ecosystems/src/python/reach.rs:131': 'copy', C+'forge-ecosystems/src/python/reach.rs:148': 'copy', C+'forge-extensions/src/python/drf_permissions.rs:137': 'copy',
         C+'forge-extensions/src/python/drf_permissions.rs:155': 'copy', C+'forge-extensions/src/python/import_linter.rs:236': 'copy'},
  enf='one resolver behind the SDK; extensions call it')
d('file unwritable at a path', st='multi-same', on=C+'forge-core/src/fs.rs:11', os='forge_core::fs (WriteError, wrapped with #[from])',
  kinds={C+'forge-capabilities/src/error.rs:86': 'copy', C+'forge-core/src/world/http.rs:51': 'copy', C+'forge-extensions/src/support/mod.rs:62': 'copy', C+'forge-launcher/src/download.rs:57': 'copy', C+'forge-launcher/src/download.rs:131': 'local'},
  diffs=[], enf='variants wrap forge_core::fs::WriteError (#[from]); CI pattern for "cannot write {" outside forge-core')
d('files a reader writes for a run', st='multi-differ', on=C+'forge-check/src/exec/action/tool.rs:223', os='forge_tools (one reader-run builder both call)',
  kinds={C+'forge-tools/src/sdk.rs:169': 'copy'}, add={C+'forge-check/src/exec/action/tool.rs:223': 'owner'},
  diffs=[D('a reader whose `writes.from: blocks`', 'crates/forge-check/src/exec/action/tool.rs:223 (rule run): written', 'crates/forge-tools/src/sdk.rs:169 (pack code): refused with a forge-failure note')],
  patch={'DUP '+C+'forge-tools/src/sdk.rs:169': {'input': 'pack code calling a tool operation whose reader writes `from: blocks`: refused with a forge-failure note; the same reader in a rule run writes the blocks', 'others': [C+'forge-check/src/exec/action/tool.rs:223']}},
  enf='write_files lives once in forge-tools; forge-check calls it')
d('forge commands the agent may run', st='multi-differ', on='none', os='forge_cli::cli (one command table carrying \'agent may run\'); forge-capabilities reads USE from it',
  kinds={C+'forge-app/src/check.rs:53': 'copy', C+'forge-app/src/check.rs:56': 'copy', C+'forge-capabilities/src/deliver.rs:17': 'copy', C+'forge-app/src/exit.rs:90': 'local', C+'forge-capabilities/src/session.rs:174': 'local'},
  enf='agent-may-run as an attribute of the clap Command enum; AGENT_COMMANDS goes')
d('forge internal entry', st='single', on=C+'forge-cli/src/internal.rs:18', os='forge_cli::internal',
  kinds={C+'forge-cli/src/cli.rs:240': 'delegate', C+'forge-cli/src/internal.rs:1': 'owner', C+'forge-cli/src/internal.rs:18': 'owner'},
  enf='exits through Exit (no literal codes)')
d('framework names in pack code', st='no-owner', on='none', os='pack data of each pack (python/django, typescript ...), read by the extensions',
  enf='CI pattern for framework literals in forge-extensions; names come from the code entry\'s data')
d('how an ecosystem installs packages', st='single')
d('identifier at an offset', st='multi-differ', on=C+'forge-ecosystems/src/lsp.rs:264', os='forge_sdk text helpers taking the language\'s identifier rule (Unicode XID for Python, `$` for JS/TS) as data',
  kinds={C+'forge-ecosystems/src/python/types.rs:436': 'copy', C+'forge-extensions/src/support/text.rs:6': 'copy', C+'forge-extensions/src/docs/mentions.rs:259': 'copy', C+'forge-ecosystems/src/typescript/tsscan/names.rs:25': 'delegate', C+'forge-ecosystems/src/python/types.rs:459': 'delegate'},
  enf='one identifier module parameterised by the language\'s rule; extensions call it')
d('install method of this Forge', st='single', on=C+'forge-app/src/self_update.rs:21', os='forge_app::self_update',
  kinds={C+'forge-app/src/self_update.rs:14': 'local', 'packs/python/commands/pipx.yaml:1': 'local', 'packs/python/uv/tools/uv.yaml:39': 'local'}, diffs=[],
  enf='Method enum private to self_update')
d('interpreter of an environment', st='multi-differ', on=C+'forge-ecosystems/src/python/probe.rs:53', os='forge_ecosystems::python::probe (the probed `interpreter` value)',
  kinds={C+'forge-ecosystems/src/python/probe.rs:53': 'owner', C+'forge-ecosystems/src/python/environment.rs:118': 'copy', C+'forge-ecosystems/src/python/reach.rs:266': 'local'},
  enf='check_isolated reads the probed interpreter')
d('items of a display', st='single', on=C+'forge-extensions/src/support/pyast.rs:253', os='forge_extensions::support::pyast',
  kinds={C+'forge-extensions/src/python/drf_permissions.rs:216': 'delegate'}, enf='pyast helpers pub(crate); drf reads displays through them')
d('last name of an expression', st='multi-differ', on=C+'forge-ecosystems/src/lsp.rs:294', os='forge_sdk text helpers (identifier rule as data)',
  kinds={C+'forge-ecosystems/src/lsp.rs:294': 'owner', C+'forge-ecosystems/src/python/types.rs:436': 'copy', C+'forge-ecosystems/src/typescript/tsscan/members.rs:35': 'delegate',
         C+'forge-extensions/src/python/public_api.rs:135': 'local', C+'forge-extensions/src/support/pyast.rs:130': 'local', C+'forge-extensions/src/support/pyast.rs:142': 'local'},
  diffs=[D('Python `café.x` (non-ASCII name)', 'crates/forge-ecosystems/src/lsp.rs:294 last_word (ASCII): `x` only after an ASCII run, `caf` truncation on the left part', 'crates/forge-ecosystems/src/python/types.rs:436 last_name (Unicode): accepts `café.x`')],
  enf='one last-name helper with the identifier rule as a parameter')
d("launcher's choice when the pin is not cached", st='single', on=C+'forge-launcher/src/command.rs:27', os='forge_launcher::command',
  kinds={C+'forge-launcher/src/command.rs:7': 'local', C+'forge-launcher/src/lib.rs:186': 'delegate'}, enf='OnMissing built only by Command::on_missing')
d('level a command works on', st='single', on=C+'forge-app/src/project.rs:1', os='forge_app::project',
  kinds={C+'forge-cli/src/cli.rs:276': 'delegate', C+'forge-app/src/check.rs:149': 'delegate'}, enf='Loaded::load the only loader; forge-cli only maps flags to a Target')
d('limits of a part of Forge', st='no-owner', on='none', os='policy types of DR13 (RunPolicy, PhaseTraits, Budgets) in the crate that owns each behaviour',
  enf='CI pattern: behaviour numbers (Duration, sizes, counts) only inside policy types; module consts flagged')
d('lines joined with a trailing newline', st='multi-same', on='none', os='forge_core text helper', diffs=[],
  kinds={C+'forge-apply/src/edit/block.rs:61': 'copy', C+'forge-apply/src/setup/edit.rs:80': 'copy', C+'forge-apply/src/setup/edit.rs:130': 'copy'},
  enf='one helper; CI pattern for `.join("\\n") + "\\n"`')
d('linked grammars', st='single', on=C+'forge-sdk/src/registry.rs:285', os='forge_sdk::registry (grammar names from the registered languages)',
  kinds={C+'forge-check/src/exec/astgrep.rs:43': 'delegate'}, enf='language names only in registrations (INV4)')
d('lock files of a package manager', st='multi-differ', on='none', os='forge_packs::model::ecosystem (each manager\'s ecosystem.yaml `locks` entry: files, rank, lock op; data locks derived from it)',
  enf='one locks declaration per manager in pack data; the engine data locks, the role lockfiles and the policies derive from it (load-time check that they agree)')
d('locked versions of a lock', st='single', on=C+'forge-sdk/src/ecosystem.rs:41', os='forge_sdk::ecosystem (LockReader contract); forge-ecosystems implements',
  kinds={C+'forge-model/src/ports.rs:247': 'delegate', C+'forge-ecosystems/src/python/mod.rs:171': 'delegate', C+'forge-ecosystems/src/python/mod.rs:188': 'delegate',
         C+'forge-ecosystems/src/typescript/mod.rs:86': 'delegate', C+'forge-ecosystems/src/typescript/mod.rs:91': 'delegate', C+'forge-ecosystems/src/typescript/mod.rs:107': 'delegate',
         C+'forge-ecosystems/src/typescript/mod.rs:134': 'delegate', C+'forge-ecosystems/src/typescript/mod.rs:163': 'delegate'},
  enf='lock readers registered by name; forge-model asks through the port only')
d('lookup of a dependency on its registry', st='single', on=C+'forge-extensions/src/supply_chain/new_deps/mod.rs:62', os='forge_extensions::supply_chain::new_deps',
  kinds={C+'forge-extensions/src/supply_chain/new_deps/npm.rs:1': 'local', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:1': 'local'},
  enf='private to new-deps')
d('lowest version of a Poetry/Pipenv constraint', st='multi-same', on=C+'forge-ecosystems/src/python/mod.rs:150', os='forge_ecosystems::python (table_constraint + poetry_lowest)',
  kinds={C+'forge-ecosystems/src/python/mod.rs:150': 'owner', C+'forge-ecosystems/src/python/mod.rs:161': 'copy', C+'forge-ecosystems/src/python/requirements.rs:67': 'delegate'}, diffs=[],
  enf='table_spec replaced by table_constraint(v).map_or(Unknown, poetry_lowest)')
d('manifests reader of the engine', st='single', on=C+'forge-check/src/manifest.rs:23', os='forge_check::manifest',
  kinds={C+'forge-check/src/functions/mod.rs:44': 'delegate'}, enf='Manifests pub(crate)')
d('meaning carried by booleans and parallel options', st='no-owner', on='none', os='each owning type (enums in place of bools, DR4)',
  enf='clippy fn_params_excessive_bools / struct_excessive_bools at deny')
d('milliseconds of a duration', st='multi-same', on=C+'forge-services/src/lifecycle.rs:119', os='forge_core (one saturating conversion)',
  kinds={C+'forge-services/src/lifecycle.rs:119': 'owner', C+'forge-app/src/pack/rules.rs:123': 'copy'}, diffs=[], enf='one helper in forge-core')
d('module dependency direction', st='no-owner', on='none', os='each crate\'s module tree (DR2: siblings in one direction)',
  enf='a CI script over `use super::`/`crate::` edges that fails on sibling cycles')
d('module path separator', st='single', on=C+'forge-ecosystems/src/type_server.rs:24', os='forge_ecosystems::type_server (per-language trait const)',
  add={C+'forge-ecosystems/src/type_server.rs:24': 'owner'}, kinds={C+'forge-ecosystems/src/python/types.rs:56': 'delegate', C+'forge-ecosystems/src/typescript/types.rs:148': 'delegate'},
  enf='the trait const is the only place; each language sets it')
d('module path without its extension', st='multi-differ', on='none', os='forge_ecosystems::typescript (module resolution, extension list from the pack\'s languages.files data)',
  kinds={C+'forge-ecosystems/src/typescript/types.rs:292': 'copy', C+'forge-extensions/src/docs/mentions.rs:49': 'copy', C+'forge-extensions/src/typescript/public_api.rs:131': 'copy',
         C+'forge-extensions/src/typescript/public_api.rs:207': 'copy', C+'forge-extensions/src/typescript/public_api.rs:21': 'copy', C+'forge-extensions/src/typescript/snapshot_stale.rs:102': 'copy'},
  enf='one resolver; extension list from pack data')
d('note for the person', st='multi-same', on=C+'forge-sdk/src/action.rs:517', os='forge_sdk::action (Note::new with its kind)',
  kinds={C+'forge-sdk/src/action.rs:487': 'local', C+'forge-extensions/src/support/mod.rs:246': 'delegate'}, diffs=[], enf='Note fields private; one constructor')
d('npm packages of a release', st='multi-same', on='npm/stage.mjs:0', os='npm/stage.mjs (writes package.json and launcher per platform from one table)',
  kinds={'npm/claude-forge/bin/claude-forge.js:0': 'copy', 'npm/claude-forge/package.json:0': 'copy', 'npm/stage.mjs:0': 'owner', 'python/pyproject.toml:0': 'copy'}, diffs=[],
  enf='release.yml checks staged package names and versions against one platform table')
d('npm registries', st='single', on=C+'forge-extensions/src/supply_chain/new_deps/npm.rs:53', os='forge_extensions::supply_chain::new_deps::npm (public URL from data registries.npm.url)',
  kinds={C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:61': 'local'}, enf='the public registry URL read from data only')
d('one word per concept', st='no-owner', on='none', os='glossary (ADR 0026) checked by a CI name scan', enf='CI script: pub items with the same name in two crates must be listed as intended')
d('package added as a test dependency', st='single', on=C+'forge-sdk/src/ecosystem.rs:200', os='forge_sdk::ecosystem (WriteDeps contract); forge-ecosystems implements',
  kinds={C+'forge-sdk/src/setup.rs:58': 'local', C+'forge-ecosystems/src/python/mod.rs:206': 'delegate', C+'forge-ecosystems/src/typescript/mod.rs:195': 'delegate'},
  enf='write-deps code registered by name; extensions return packages, never edit manifests')
d('package directories of an environment', st='multi-differ', on=C+'forge-ecosystems/src/python/probe.rs:31', os='forge_ecosystems::python::probe (the environment\'s `packages` value)',
  kinds={C+'forge-ecosystems/src/python/probe.rs:31': 'owner', C+'forge-ecosystems/src/python/environment.rs:72': 'copy', C+'forge-ecosystems/src/python/reach.rs:265': 'copy'},
  enf='reach and site_files read the probed `packages` value; probe value keys typed (not a string map)')
d('parsed project Python files', st='single', on=C+'forge-extensions/src/python/drf_permissions.rs:72', os='forge_extensions::support::pyast (one parse of the unit\'s files per call)',
  kinds={C+'forge-extensions/src/python/drf_permissions.rs:78': 'local', C+'forge-extensions/src/python/public_api.rs:81': 'local'},
  enf='a parse helper in support used by drf-permissions and public-api-py')
d("platform's release target triple", st='multi-same', on=C+'forge-core/src/platform.rs:65', os='forge_core::platform (forge_triple); release.yml, install.sh, npm read one platform table',
  kinds={C+'forge-core/src/platform.rs:65': 'owner', '.github/workflows/release.yml:57': 'copy', 'install.sh:32': 'copy', 'npm/claude-forge/bin/claude-forge.js:8': 'copy', 'npm/stage.mjs:13': 'copy'}, diffs=[],
  enf='one platform table (release matrix) the scripts read; a test pins install.sh against forge_triple')
d('plugin settings', st='single', on=C+'forge-extensions/src/python/pytest_settings/mod.rs:60', os='forge_extensions::python::pytest_settings',
  enf='private to pytest_settings')
d('ports of a use case', st='single', on=C+'forge-app/src/port.rs:18', os='forge_app::port',
  kinds={C+'forge-app/src/port.rs:1': 'owner', C+'forge-cli/src/terminal.rs:1': 'delegate', C+'forge-cli/src/terminal.rs:15': 'delegate', C+'forge-core/src/world/mod.rs:23': 'local'},
  enf='forge-cli implements the port traits; use cases see only the traits')
d('process identity', st='no-owner', on='none', os='forge_core::world (a Proc/Env port answering this process\'s id)',
  enf='clippy disallowed-methods std::process::id outside forge-core world')
d('program name', st='multi-differ', on=C+'forge-core/src/lib.rs:38', os='forge_core (PROGRAM, every text formats it)',
  kinds={C+'forge-core/src/lib.rs:38': 'owner', C+'forge-core/src/lib.rs:35': 'local', C+'forge-app/src/servers.rs:413': 'copy', C+'forge-apply/src/desired/commit.rs:12': 'copy',
         C+'forge-apply/src/desired/commit.rs:15': 'copy', C+'forge-apply/src/desired/mod.rs:119': 'copy', C+'forge-apply/src/diff/blocks.rs:10': 'copy', C+'forge-capabilities/src/error.rs:111': 'copy',
         C+'forge-capabilities/src/store.rs:52': 'copy', C+'forge-core/src/world/http.rs:215': 'copy'},
  enf='CI pattern for "claude-forge" and "`forge " literals outside forge-core lib.rs; texts format PROGRAM')
d('public api removal hint', st='multi-same', on='none', os='forge_extensions::support (one removal hint shared by public-api-py and -ts)',
  kinds={C+'forge-extensions/src/python/public_api.rs:23': 'copy', C+'forge-extensions/src/typescript/public_api.rs:18': 'copy'}, diffs=[], enf='one const in support')
d('public surface of a crate', st='no-owner', on='none', os='each crate\'s lib.rs (narrowest visibility, DR16)', enf='unreachable_pub at deny plus a CI scan of pub items named by no other crate')
d('python-modules code', st='single')
d('python-paths prepare', st='single', on=C+'forge-ecosystems/src/python/environment.rs:1', os='forge_ecosystems::python::environment',
  kinds={C+'forge-sdk/src/ecosystem.rs:134': 'delegate'}, enf='prepare code registered by name; contract in forge-sdk')
d('quoted strings of a text', st='multi-differ', on='none', os='forge_core (one `quoted(&str)` for JSON/YAML scalars); forge_extensions::python::alembic (one quoted-string regex)',
  kinds={C+'forge-app/src/check.rs:427': 'copy', C+'forge-app/src/forge_yaml.rs:39': 'copy', C+'forge-app/src/servers.rs:422': 'copy', C+'forge-extensions/src/python/alembic/fk_index.rs:107': 'copy',
         C+'forge-extensions/src/python/alembic/fk_index.rs:115': 'copy', C+'forge-extensions/src/python/alembic/mod.rs:15': 'copy', C+'forge-extensions/src/typescript/prisma_drops.rs:199': 'copy', C+'forge-extensions/src/typescript/test_runners/edit.rs:220': 'copy'},
  enf='one helper per form; CI pattern for serde_json::to_string(&str) quoting outside it')
d('reading of a tool operation run', st='multi-differ', on='none', os='forge_tools (one reader-run builder: placeholders, writes, copies, report, ReadContext, keep)',
  kinds={C+'forge-check/src/exec/action.rs:204': 'copy', C+'forge-check/src/exec/action.rs:210': 'copy', C+'forge-check/src/exec/action/once.rs:36': 'copy', C+'forge-check/src/exec/action/once.rs:92': 'copy',
         C+'forge-check/src/exec/action/tool.rs:21': 'copy', C+'forge-check/src/exec/action/tool.rs:223': 'copy', C+'forge-tools/src/sdk.rs:73': 'copy', C+'forge-tools/src/sdk.rs:169': 'copy',
         C+'forge-tools/src/sdk.rs:199': 'copy', C+'forge-tools/src/sdk.rs:206': 'copy'},
  enf='one builder in forge-tools; forge-check and the SDK port call it')
d('refusal of apply --upgrade with a newer pin', st='multi-differ', on=C+'forge-launcher/src/lib.rs:175', os='forge_launcher (it runs first for every non-user command)',
  kinds={C+'forge-launcher/src/lib.rs:175': 'owner', C+'forge-launcher/src/lib.rs:128': 'owner', C+'forge-app/src/apply/ask.rs:60': 'copy'},
  enf='forge-app\'s upgrade_refusal goes; Refusal built only by the launcher')
d('registration of ecosystem code', st='single', on=C+'forge-ecosystems/src/lib.rs:27', os='forge_ecosystems (lib.rs register)',
  kinds={C+'forge-ecosystems/src/docker/mod.rs:22': 'delegate', C+'forge-ecosystems/src/python/mod.rs:28': 'delegate', C+'forge-ecosystems/src/typescript/mod.rs:21': 'delegate'},
  enf='per-pack register fns pub(crate); lib.rs register the only entry')
d('registry name and range of an npm spec', st='multi-same', on=C+'forge-ecosystems/src/typescript/mod.rs:73', os='forge_ecosystems::typescript (npm spec reader)',
  kinds={C+'forge-ecosystems/src/typescript/mod.rs:73': 'owner', C+'forge-extensions/src/supply_chain/new_deps/npm.rs:33': 'copy', C+'forge-extensions/src/typescript/test_runners/mod.rs:49': 'copy'}, diffs=[],
  enf='extensions read specs through the SDK (registered names code) or the request')
d('registry of pack code', st='multi-same', on=C+'forge-cli/src/code.rs:7', os='forge_cli::code (registry(), called by the test)',
  kinds={C+'forge-cli/src/code.rs:1': 'owner', C+'forge-cli/src/code.rs:7': 'owner', C+'forge-cli/tests/refusals.rs:17': 'copy', C+'forge-sdk/src/registry.rs:1': 'owner', C+'forge-sdk/src/registry.rs:38': 'owner', C+'forge-sdk/src/registry.rs:160': 'owner'},
  diffs=[], enf='expose code::registry() to the test (lib target or #[path]); no copy')
d('release asset name and checksum line', st='multi-same', on=C+'forge-launcher/src/download.rs:123', os='forge_launcher::download; install.sh checked against it by a test',
  kinds={C+'forge-launcher/src/download.rs:123': 'owner', C+'forge-launcher/src/download.rs:103': 'owner', 'install.sh:43': 'copy', 'install.sh:74': 'copy'}, diffs=[],
  enf='a test runs install.sh\'s name/sum logic against download.rs fixtures')
d('repository the working directory is in', st='multi-differ', on='none', os='forge_core (one workspace(env, git): start directory, toplevel, project root) used by the launcher, the CLI and the hooks',
  kinds={C+'forge-app/src/project.rs:55': 'copy', C+'forge-app/src/hook/scope.rs:89': 'copy', C+'forge-app/src/hook/scope.rs:107': 'copy', C+'forge-launcher/src/lib.rs:72': 'copy', C+'forge-launcher/src/pin.rs:74': 'copy', C+'forge-core/src/world/git.rs:22': 'owner', C+'forge-app/src/exit.rs:48': 'local'},
  enf='one forge-core workspace() all three call')
d('request about a unit', st='multi-differ', on='none', os='forge_check (one builder of UnitRequest from the plan, a unit and a code entry, called by check actions and setup actions)',
  kinds={C+'forge-app/src/pipeline.rs:299': 'copy', C+'forge-app/src/pipeline.rs:324': 'copy', C+'forge-check/src/exec/action/code.rs:98': 'copy', C+'forge-check/src/run/unit_data.rs:16': 'copy', C+'forge-check/src/run/unit_data.rs:49': 'copy', C+'forge-check/src/run/unit_data.rs:68': 'copy', C+'forge-sdk/src/action.rs:290': 'owner', C+'forge-sdk/src/setup.rs:25': 'local'},
  enf='UnitRequest fields private with one constructor in forge-check')
d('request part read as a type', st='single', on=C+'forge-sdk/src/action.rs:336', os='forge_sdk::action (typed read of settings/with/value/data, one error per part)',
  kinds={C+'forge-extensions/src/support/mod.rs:54': 'delegate', C+'forge-extensions/src/support/mod.rs:211': 'delegate', C+'forge-extensions/src/support/mod.rs:278': 'delegate', C+'forge-sdk/src/data.rs:24': 'owner', C+'forge-sdk/src/error.rs:33': 'owner'},
  enf='SdkError::DataShape renamed per part (Shape{part}); extensions read only through it')
d('requirements of a requirements file', st='multi-differ', on=C+'forge-ecosystems/src/python/requirements.rs:107', os='forge_ecosystems::python::requirements (reachable from extensions through a registered form)',
  kinds={C+'forge-ecosystems/src/python/requirements.rs:107': 'owner', C+'forge-ecosystems/src/python/requirements.rs:91': 'owner', C+'forge-ecosystems/src/python/mod.rs:59': 'delegate', C+'forge-ecosystems/src/python/mod.rs:65': 'delegate',
         C+'forge-extensions/src/python/pinned_requirements.rs:38': 'copy', C+'forge-extensions/src/python/pinned_requirements.rs:54': 'copy', C+'forge-extensions/src/supply_chain/new_deps/pypi.rs:126': 'copy'},
  enf='extensions read requirements through the request or a registered form')
d('role id an extension reads', st='no-owner', on='none', os='the code entry\'s declared roles (pack data); one const per name in forge_extensions::support',
  enf='role names come from the code entry\'s declaration (load-time check that every Call::role name is declared)')
d('rule-test manifest', st='single', on=C+'forge-sdk/src/ecosystem.rs:170', os='forge_sdk::ecosystem (contract); forge-ecosystems implements',
  kinds={C+'forge-ecosystems/src/python/mod.rs:202': 'delegate', C+'forge-ecosystems/src/typescript/mod.rs:191': 'delegate', C+'forge-app/src/pack/install.rs:55': 'delegate'},
  enf='manifest code registered per ecosystem; forge-app asks the Registry')
d('running version of Forge in the launcher', st='multi-differ', on=C+'forge-launcher/src/lib.rs:95', os='forge_launcher (Situation.running)',
  kinds={C+'forge-launcher/src/lib.rs:95': 'owner', C+'forge-launcher/src/lib.rs:230': 'local', C+'forge-launcher/src/lib.rs:231': 'copy'},
  diffs=[D('a Situation built with another running version (the decide input, as tests do)', 'crates/forge-launcher/src/lib.rs:186 missing/decide: Situation.running', 'crates/forge-launcher/src/lib.rs:231 not_downloaded: FORGE_VERSION')],
  enf='FORGE_VERSION read once into Situation::read; decide paths take Situation')
d('script install of a release', st='multi-same', on='install.sh:0', os='install.sh (one installer); the curl line built from forge_core REPOSITORY',
  kinds={'install.sh:0': 'owner'}, add={'npm/claude-forge/bin/claude-forge.js:14': 'copy', C+'forge-app/src/host/hooks.rs:119': 'copy'}, diffs=[],
  enf='the curl line is one const in forge-core; the npm launcher text generated by stage.mjs from it')
d('seconds per day', st='multi-same', on='none', os='forge_core (time::DAY)',
  kinds={C+'forge-app/src/hook/budgets.rs:97': 'copy', C+'forge-extensions/src/supply_chain/new_deps/mod.rs:37': 'copy'},
  add={C+'forge-check/src/exec/keys.rs:31': 'copy', C+'forge-check/src/exec/keys/ops/requirements.rs:18': 'copy', C+'forge-packs/src/model/keys.rs:145': 'copy',
       'packs/supply-chain/rules/new-npm-dep-exists.yaml:6': 'copy', 'packs/supply-chain/rules/new-pypi-dep-exists.yaml:6': 'copy'}, diffs=[],
  findings=[{'code': 'DUP', 'family': 'other', 'at': C+'forge-check/src/exec/keys.rs:31', 'others': ['packs/supply-chain/rules/new-npm-dep-exists.yaml:6', 'packs/supply-chain/rules/new-pypi-dep-exists.yaml:6',
             'packs/python/uv/setups/setup/setup.yaml:18', 'packs/typescript/pnpm/setups/setup/setup.yaml:9', C+'forge-check/src/exec/keys/ops/requirements.rs:18', C+'forge-packs/src/model/keys.rs:145'],
             'what': 'The supply-chain release cooldown and the day in seconds: the engine literal COOLDOWN_SECONDS = 3 * 86_400 is what `at_least: cooldown` means; the rules write cooldown_seconds: 259200 again; the setups fixing those rules propose 7 days (uv exclude-newer) and 10080 minutes (pnpm minimumReleaseAge); seconds per day written again in keys/ops/requirements.rs and forge-packs model/keys.rs.',
             'evidence': "keys.rs:31 `const COOLDOWN_SECONDS: u64 = 3 * 86_400;`; new-npm-dep-exists.yaml:6 `cooldown_seconds: 259200`; uv setup.yaml:18 `exclude-newer: '7 days'`; pnpm setup.yaml:9 `minimumReleaseAge: 10080`",
             'severity': 'drift', 'input': '', 'gap': 'G2', 'src': ['ver/g09:missed0']}],
  enf='one forge-core DAY; the cooldown is one pack data value the rules and setups read')
d('setting in several forms', st='no-owner', on='none', os='forge_extensions::support (one setting-forms reader shared by pytest-settings and test-runners)',
  enf='one helper in support')
d('settings modules Django runs with', st='single', on=C+'forge-extensions/src/python/drf_permissions.rs:94', os='forge_extensions::python::drf_permissions (module resolution delegated to forge-ecosystems)',
  kinds={C+'forge-extensions/src/python/drf_permissions.rs:155': 'local'}, enf='module files through the shared resolver (see "file of a dotted Python module")')
d('setup action request', st='multi-differ', on=C+'forge-sdk/src/setup.rs:14', os='forge_check (one UnitRequest builder; SetupRequest adds its fields)',
  kinds={C+'forge-app/src/pipeline.rs:299': 'copy', C+'forge-check/src/exec/action/code.rs:98': 'copy', C+'forge-extensions/src/support/mod.rs:251': 'delegate', C+'forge-sdk/src/action.rs:372': 'owner'},
  diffs=[D('setup action code declaring role settings in unit pkg/a', 'crates/forge-app/src/pipeline.rs:313: pkg/a/app/settings.py (repository-relative)', 'crates/forge-check/src/exec/action/code.rs:98 and the UnitRequest contract: app/settings.py (unit-relative)'),
         D('a rule placed in the unit behind a run-time gate that does not hold', 'pipeline.rs:299 (setup): listed in active_rules', 'code.rs:98 (check): not listed')],
  enf='one builder in forge-check used by forge-app pipeline')
d('setup response of a setup action\'s code', st='single', on=C+'forge-extensions/src/support/mod.rs:92', os='forge_sdk::setup (SetupResponse constructors)',
  kinds={C+'forge-extensions/src/python/pytest_settings/mod.rs:226': 'delegate'}, enf='SetupResponse built through its constructors')
d('signals of a fact', st='multi-differ', on=C+'forge-packs/src/model/ecosystem.rs:81', os='forge_packs::model (Atom::time on the compiled condition)',
  kinds={C+'forge-packs/src/load/eco.rs:54': 'copy', C+'forge-packs/src/load/eco.rs:160': 'local', C+'forge-packs/src/model/ecosystem.rs:90': 'owner'},
  diffs=[D('a signal condition reading `environment`', 'crates/forge-packs/src/load/eco.rs:54 FactSeen::see (wire): not machine-reading (env, local_file only)', 'crates/forge-packs/src/model/condition.rs:303 Atom::time: machine-reading (Env, LocalFile, Environment); agree only because Site::allows refuses environment at a signal')],
  enf='FactSeen asks Atom::time of the compiled condition')
d("source files of a package's entry points", st='single', on=C+'forge-extensions/src/typescript/public_api.rs:107', os='forge_extensions::typescript::public_api (build dirs from pack data)',
  kinds={C+'forge-extensions/src/typescript/public_api.rs:207': 'local'}, enf='private to public-api-ts; build dir names from the pack\'s data')
d('starting directory of a command', st='multi-differ', on='none', os='forge_core (Env::start_dir())',
  kinds={C+'forge-app/src/hook/scope.rs:107': 'copy', C+'forge-app/src/project.rs:57': 'copy', C+'forge-launcher/src/lib.rs:72': 'copy'},
  enf='one Env::start_dir; clippy disallowed-methods on reading CLAUDE_PROJECT_DIR elsewhere')
d('testcontainers-advice check', st='single', on=C+'forge-extensions/src/docker/compose/advice.rs:29', os='forge_extensions::docker::compose::advice',
  kinds={C+'forge-extensions/src/docker/compose/advice.rs:1': 'owner', C+'forge-extensions/src/docker/compose/services.rs:1': 'delegate'},
  enf='private to docker/compose; service gathering in services.rs (see "third-party services of a compose file")')
d('text of a capability for forge use', st='multi-same', on=C+'forge-capabilities/src/use_cmd.rs:15', os='forge_capabilities (NotAvailable rendered at the edge)',
  kinds={C+'forge-capabilities/src/use_cmd.rs:9': 'owner', C+'forge-capabilities/src/use_cmd.rs:15': 'owner', C+'forge-app/src/capability.rs:39': 'copy'}, diffs=[],
  enf='forge-app renders the typed error (no `if let Ok`)')
d('tflint rulesets', st='multi-differ', on='packs/terraform/data/tflint.yaml:12', os='pack data rulesets; the tools generated per entry',
  enf='a load-time check that every data ruleset has a tool in code.tools')
d('third-party services of a compose file', st='multi-differ', on='none', os='forge_extensions::docker::compose::services (Data::services(call))',
  kinds={C+'forge-extensions/src/docker/compose/advice.rs:29': 'copy', C+'forge-extensions/src/docker/compose/setup.rs:47': 'copy', C+'forge-extensions/src/docker/compose/services.rs:133': 'owner'},
  enf='advice and setup both call services(call)')
d("this machine's OS as policies name it", st='multi-differ', on=C+'forge-app/src/pipeline.rs:108', os='forge_core::platform (one Os enum policies name)',
  enf='test oracle reads Platform::current through the product\'s mapping (no std::env::consts::OS)')
d("this machine's operating system", st='multi-differ', on=C+'forge-core/src/platform.rs:45', os='forge_core::platform (one Os enum, policies name it)',
  kinds={C+'forge-core/src/platform.rs:45': 'owner', C+'forge-core/src/platform.rs:7': 'owner', C+'forge-app/src/pipeline.rs:108': 'copy', C+'forge-app/src/environments.rs:335': 'copy', C+'forge-core/src/world/git.rs:70': 'copy', C+'forge-packs/src/model/items.rs:790': 'copy'},
  enf='clippy disallowed-macros cfg!(target_os) outside forge-core platform; forge-packs Os replaced by forge-core\'s')
d('tool id an extension runs', st='no-owner', on='none', os='the code entry\'s declared tools (pack data); one const per name in forge_extensions::support',
  enf='load-time check that every Call::tool name is declared by the code entry')
d('tool run for pack code', st='single', on=C+'forge-tools/src/sdk.rs:25', os='forge_tools::sdk (PackTools) behind forge_sdk::tools contract',
  kinds={C+'forge-sdk/src/tools.rs:1': 'owner', C+'forge-sdk/src/tools.rs:156': 'owner', C+'forge-extensions/src/support/tools.rs:1': 'delegate'},
  enf='extensions call tools only through Ports::tools')
d('top-level modules of installed distributions', st='multi-differ', on=C+'forge-ecosystems/src/python/modules.rs:22', os='forge_ecosystems::python::modules (ModulesCode.installed over FileView), used by reach',
  kinds={C+'forge-ecosystems/src/python/modules.rs:22': 'owner', C+'forge-ecosystems/src/python/reach.rs:170': 'copy', C+'forge-ecosystems/src/python/reach.rs:177': 'copy', C+'forge-ecosystems/src/python/reach.rs:240': 'copy', C+'forge-ecosystems/src/python/reach.rs:35': 'copy'},
  enf='reach calls modules::installed')
d('trigger of a run', st='multi-same', on=C+'forge-packs/src/model/code.rs:165', os='forge_packs::model::code (RunsAt as the one trigger-kind enum; Trigger carries its area beside it)',
  kinds={C+'forge-packs/src/model/code.rs:165': 'owner', C+'forge-sdk/src/action.rs:70': 'copy', C+'forge-check/src/exec/action/code.rs:68': 'glue', C+'forge-app/src/hook/decide/mod.rs:172': 'copy'},
  add={C+'forge-check/src/change.rs:65': 'owner', C+'forge-app/src/hook/runtime/checks.rs:19': 'copy', C+'forge-app/src/check.rs:32': 'copy'}, diffs=[],
  findings=[{'code': 'DUP', 'family': 'session', 'at': C+'forge-app/src/hook/runtime/checks.rs:19', 'others': [C+'forge-check/src/change.rs:65', C+'forge-app/src/hook/decide/mod.rs:172', C+'forge-app/src/check.rs:32'],
             'what': 'The hook models the request again (Asked, with Outside as a second form of AfterEdit) and the area again (OutsideArea, two of sdk Area\'s three variants); forge check keys its report shape and accept suggestion on its CLI Scope instead of the run\'s trigger. Nothing keeps the variant lists in step.',
             'evidence': 'checks.rs:59-77 `Asked::Outside(file) => Request::AfterEdit { area: match file.area { OutsideArea::Scratch => Area::Scratch, OutsideArea::Elsewhere => Area::Outside }`; check.rs:89-91 `Scope::Changed => Request::Commit ...`',
             'severity': 'drift', 'input': '', 'gap': 'G1', 'src': ['conv/fresh-r2:0']}],
  enf='Request (forge-check change.rs) the one request model; SDK Trigger projected from it')
d('type alias body end', st='single', on=C+'forge-ecosystems/src/typescript/tsscan/members.rs:113', os='forge_ecosystems::typescript::tsscan',
  kinds={C+'forge-ecosystems/src/typescript/tsscan/names.rs:39': 'delegate'}, enf='tsscan pub(crate)')
d('type server skeleton', st='single', on=C+'forge-ecosystems/src/type_server.rs:1', os='forge_ecosystems::type_server',
  kinds={C+'forge-ecosystems/src/lsp.rs:1': 'delegate'}, enf='both languages implement the type_server trait')
d('type-service contract', st='single', on=C+'forge-sdk/src/types.rs:1', os='forge_sdk::types',
  kinds={C+'forge-ecosystems/src/python/types.rs:1': 'delegate', C+'forge-ecosystems/src/python/types.rs:21': 'delegate', C+'forge-ecosystems/src/typescript/types.rs:1': 'delegate', C+'forge-ecosystems/src/typescript/types.rs:24': 'delegate'},
  enf='type-service code registered through the Registry')
d('unit files a glob matches', st='single', on=C+'forge-core/src/glob.rs:44', os='forge_core::glob',
  kinds={C+'forge-sdk/src/error.rs:60': 'local', C+'forge-sdk/src/action.rs:404': 'dead'}, enf='forge_core::glob the only matcher')
d('value of a plain assignment', st='single', on=C+'forge-extensions/src/support/pyast.rs:95', os='forge_extensions::support::pyast',
  kinds={C+'forge-extensions/src/python/public_api.rs:264': 'delegate'}, enf='pyast pub(crate)')
d('value of a setup action', st='single', on=C+'forge-sdk/src/setup.rs:32', os='forge_sdk::setup (typed read, schema registered per setup kind)',
  kinds={C+'forge-extensions/src/support/mod.rs:273': 'delegate', C+'forge-extensions/src/docker/compose/setup.rs:20': 'local', C+'forge-extensions/src/python/pytest_settings/mod.rs:28': 'local', C+'forge-extensions/src/typescript/test_runners/mod.rs:28': 'local'},
  enf='register value schemas like data schemas so the loader checks them (DR1)')
d('value of an environment variable', st='multi-same', on=C+'forge-core/src/world/env.rs:92', os='forge_core::world::env (Env::get)',
  kinds={C+'forge-core/src/world/env.rs:20': 'owner', C+'forge-app/src/environments.rs:246': 'copy', C+'forge-sdk/src/ports.rs:35': 'copy'}, diffs=[],
  enf='Ports::var and environments call Env::get without re-filtering')
d('variable naming the launched version', st='multi-same', on='none', os='forge_core (one const used by the writer (launcher) and the reader (Env))',
  kinds={C+'forge-core/src/world/env.rs:214': 'copy', C+'forge-launcher/src/lib.rs:34': 'copy'}, diffs=[], enf='one const in forge-core')
d('version of a dependency', st='multi-differ', on='none', os='forge_core::version (one DepVersion), re-exported by forge-model and forge-sdk',
  kinds={C+'forge-sdk/src/version.rs:1': 'copy', C+'forge-model/src/deps.rs:21': 'copy'},
  enf='one DepVersion in forge-core')
d('version the launcher ran', st='single', on=C+'forge-launcher/src/lib.rs:226', os='forge_launcher (writes) with the variable from forge_core',
  kinds={C+'forge-core/src/world/env.rs:214': 'delegate', C+'forge-launcher/src/lib.rs:1': 'local'}, enf='see "variable naming the launched version"')
d('what a DRF view lacks', st='single', on=C+'forge-extensions/src/python/drf_permissions.rs:26', os='forge_extensions::python::drf_permissions',
  kinds={C+'forge-extensions/src/python/condor.rs:82': 'local'}, enf='private to drf-permissions; DRF names from pack data')
d('what a form reads', st='multi-differ', on=C+'forge-model/src/ports.rs:184', os='forge_sdk::ecosystem (one FormInput with Value | Text, re-used by forge-model)',
  kinds={C+'forge-model/src/ports.rs:184': 'owner', C+'forge-sdk/src/ecosystem.rs:19': 'copy', C+'forge-model/src/deps.rs:329': 'delegate', C+'forge-model/src/ports.rs:214': 'local', C+'forge-model/src/ports.rs:244': 'local', C+'forge-packs/src/model/code.rs:148': 'local'},
  add={C+'forge-sdk/src/ecosystem.rs:218': 'glue'},
  diffs=[D('a read entry handing text (Read::Text)', 'crates/forge-model/src/ports.rs:184 FormInput::Text(&str)', 'crates/forge-sdk/src/ecosystem.rs:226 adapter: Value::String(text) (form code must re-decide by inspecting the value type)')],
  findings=[{'code': 'DUP', 'family': 'sdk', 'at': C+'forge-sdk/src/ecosystem.rs:19', 'others': [C+'forge-model/src/ports.rs:184', C+'forge-sdk/src/ecosystem.rs:226'],
             'what': 'Two input types for the same call; the model distinguishes text from value and the adapter erases it by wrapping text in a JSON string.',
             'evidence': 'ports.rs:184 enum FormInput{Value(&Value),Text(&str)}; ecosystem.rs:19 struct FormInput{value:&Value}; ecosystem.rs:226 `Read::Text(t) => { text = Value::String(t.to_owned()); &text }`',
             'severity': 'smell', 'input': '', 'gap': 'G1', 'src': ['conv/fresh-r0:1']}],
  enf='one FormInput type in forge-sdk')
d('what an Alembic call says of columns', st='single', on=C+'forge-extensions/src/python/alembic/fk_index.rs:70', os='forge_extensions::python::alembic::fk_index',
  kinds={C+'forge-extensions/src/support/pyast.rs:153': 'delegate', C+'forge-extensions/src/support/pyast.rs:159': 'delegate'}, enf='private to fk_index')
d('what one SQL statement does to tables', st='multi-same', on=C+'forge-extensions/src/typescript/prisma_drops.rs:111', os='forge_extensions::support (one SQL statement reader for Alembic and Prisma migrations)',
  kinds={C+'forge-extensions/src/python/alembic/fk_index.rs:93': 'copy'}, diffs=[], enf='one SQL reader in support')
d('where pack code reads the repository', st='single', on=C+'forge-sdk/src/files.rs:1', os='forge_sdk::files (FileView)',
  kinds={C+'forge-sdk/src/error.rs:41': 'local'}, enf='pack code reads only through FileView (clippy disallowed-methods std::fs in forge-extensions)')
d('whether a Python name is private', st='multi-differ', on='none', os='forge_extensions::support (one fn) or the python pack data',
  kinds={C+'forge-extensions/src/docs/mentions.rs:183': 'copy', C+'forge-extensions/src/python/condor.rs:102': 'copy', C+'forge-extensions/src/python/public_api.rs:67': 'copy'},
  enf='one helper in support')
d('whether a condition reads the machine', st='multi-differ', on=C+'forge-packs/src/model/condition.rs:303', os='forge_packs::model::condition (Atom::time on the compiled condition)',
  kinds={C+'forge-packs/src/model/condition.rs:303': 'owner', C+'forge-packs/src/load/eco.rs:54': 'copy', C+'forge-packs/src/model/ecosystem.rs:66': 'local'},
  diffs=[D('a signal condition reading `environment`', 'crates/forge-packs/src/load/eco.rs:54 FactSeen::see: not machine-reading', 'crates/forge-packs/src/model/condition.rs:303 Atom::time: machine-reading (agree today only because Site::allows refuses environment at a signal)')],
  enf='FactSeen asks Atom::time')
d('whether a name matches a scope wildcard', st='multi-same', on=C+'forge-ecosystems/src/typescript/mod.rs:36', os='forge_sdk::ecosystem (NamesCode::wildcard via the Registry)',
  kinds={C+'forge-ecosystems/src/typescript/mod.rs:36': 'owner', C+'forge-extensions/src/docker/compose/services.rs:123': 'copy', C+'forge-sdk/src/ecosystem.rs:87': 'dead'}, diffs=[],
  enf='is_testcontainers calls NamesCode::wildcard')
d('whether a path is a glob pattern', st='multi-differ', on=C+'forge-core/src/glob.rs:168', os='forge_core::glob (has_wildcard)',
  kinds={C+'forge-core/src/glob.rs:168': 'owner', C+'forge-packs/src/model/environment.rs:77': 'copy', C+'forge-tools/src/launch.rs:136': 'copy'},
  diffs=[D('`{venv,.venv}`', 'crates/forge-core/src/glob.rs:168 has_wildcard: a pattern', 'crates/forge-packs/src/model/environment.rs:77 is_pattern and crates/forge-tools/src/launch.rs:136: a literal name (never globbed)')],
  findings=[{'code': 'DUP', 'family': 'tool-resolution-provision', 'at': C+'forge-tools/src/launch.rs:136', 'others': [C+'forge-core/src/glob.rs:168', C+'forge-packs/src/model/environment.rs:77'],
             'what': 'A third copy of whether a path is a glob pattern, without `{` (has_wildcard counts brace alternation).',
             'evidence': "launch.rs:136 `name.contains(['*', '?', '['])`; glob.rs:168 `pattern.contains(['*', '?', '[', '{'])`",
             'severity': 'defect', 'input': 'a launcher path whose file name is `{a,b}`: launch.rs treats it as a literal name, has_wildcard as a pattern', 'gap': 'G2', 'src': ['ver/g09:missed2']}],
  enf='clippy disallowed-methods is not expressive enough: CI pattern for contains([\'*\' outside forge-core glob')
d('whether a requirements entry pins an exact version', st='multi-same', on=C+'forge-ecosystems/src/python/requirements.rs:13', os='forge_ecosystems::python::requirements',
  kinds={C+'forge-ecosystems/src/python/requirements.rs:13': 'owner', C+'forge-extensions/src/python/pinned_requirements.rs:38': 'copy', C+'forge-extensions/src/python/pinned_requirements.rs:54': 'copy', C+'forge-extensions/src/python/pinned_requirements.rs:44': 'local'},
  diffs=[], enf='pinned-requirements reads requirements_lines through a registered form')
d('whether a version is in a range', st='multi-differ', on=C+'forge-core/src/version.rs:109', os='forge_core::version (DepVersion::satisfies defined once next to VersionRange)',
  kinds={C+'forge-core/src/version.rs:109': 'owner', C+'forge-model/src/deps.rs:30': 'copy', C+'forge-sdk/src/version.rs:35': 'copy', C+'forge-extensions/src/typescript/test_runners/mod.rs:220': 'delegate'},
  add={C+'forge-check/src/exec/keys/ops/versions.rs:73': 'copy'},
  diffs=[D('value `1.0.0-rc.1` at the key and range `>=0.9`', 'crates/forge-check/src/exec/keys/ops/versions.rs:73 keys satisfies (Prerelease::Excluded, full_version digits only): outside the range', 'crates/forge-model/src/deps.rs:30 and crates/forge-sdk/src/version.rs:35 DepVersion::satisfies (Prerelease::Included): in range')],
  findings=[{'code': 'DUP', 'family': 'conditions-plan', 'at': C+'forge-check/src/exec/keys/ops/versions.rs:73', 'others': [C+'forge-core/src/version.rs:109', C+'forge-model/src/deps.rs:30', C+'forge-sdk/src/version.rs:35'],
             'what': 'The keys `satisfies` assertion decides its own prerelease policy (Excluded where the two DepVersion copies use Included), and its value reader full_version accepts only digits, so a pre-release value never satisfies.',
             'evidence': 'versions.rs:65-70 regex `^v?(\\d+)(?:\\.(\\d+))?(?:\\.(\\d+))?$`; versions.rs:87-89 `rg.contains(v, Prerelease::Excluded)`; deps.rs/sdk version.rs `range.contains(v, Prerelease::Included)`',
             'severity': 'drift', 'input': 'value `1.0.0-rc.1` at the key and range `>=0.9`: keys reports outside the range, DepVersion::satisfies says in range', 'gap': 'G1', 'src': ['conv/fresh-r1:2']}],
  enf='one satisfies in forge-core with the prerelease policy as a parameter')
d('whether identifiers take a dollar', st='single', on=C+'forge-ecosystems/src/type_server.rs:24', os='forge_ecosystems::type_server (per-language trait const)',
  add={C+'forge-ecosystems/src/type_server.rs:24': 'owner'}, kinds={C+'forge-ecosystems/src/python/types.rs:57': 'delegate', C+'forge-ecosystems/src/typescript/types.rs:149': 'delegate'},
  enf='the trait const is the only place; extensions\' is_word reads the language rule (see "identifier at an offset")')
d('whole-project Python checks support', st='multi-differ', on=C+'forge-check/src/base_tree.rs:149', os='forge_check (the base tree offered to extensions, request field or ToolCall base)',
  kinds={C+'forge-check/src/base_tree.rs:149': 'owner', C+'forge-check/src/exec/action/check.rs:157': 'owner', C+'forge-extensions/src/python/whole.rs:1': 'copy', C+'forge-extensions/src/python/whole.rs:22': 'copy', C+'forge-extensions/src/python/whole.rs:30': 'copy',
         C+'forge-extensions/src/python/whole.rs:105': 'copy', C+'forge-extensions/src/python/condor.rs:144': 'copy', C+'forge-extensions/src/python/condor.rs:210': 'copy', C+'forge-extensions/src/python/import_linter.rs:121': 'copy',
         C+'forge-extensions/src/python/import_linter.rs:185': 'copy', C+'forge-extensions/src/openapi/specs.rs:121': 'copy', C+'forge-extensions/src/support/mod.rs:191': 'delegate'},
  enf='extensions receive the engine\'s base tree; no std::fs tree building in forge-extensions')
d('with of an extension', st='single', on=C+'forge-sdk/src/action.rs:410', os='forge_sdk::action (typed read of `with`)',
  kinds={C+'forge-extensions/src/support/mod.rs:216': 'delegate', C+'forge-check/src/functions/locks.rs:27': 'local', C+'forge-extensions/src/kubernetes/manifests.rs:26': 'local',
         C+'forge-extensions/src/openapi/specs.rs:37': 'local', C+'forge-extensions/src/python/alembic/squawk.rs:37': 'local', C+'forge-extensions/src/supply_chain/new_deps/mod.rs:70': 'local'},
  enf='register `with` schemas per code entry so the loader checks them (DR1)')
d('working directory at start', st='single')
d('asking the person a question', st='single')
d('command class as the launcher sees it', st='multi-differ', on=C+'forge-cli/src/cli.rs:24', os='forge_cli::cli (clap parse once; forge-launcher takes the parsed classification as a typed value)',
  kinds={C+'forge-cli/src/cli.rs:24': 'owner', C+'forge-cli/src/main.rs:48': 'copy', C+'forge-launcher/src/command.rs:1': 'copy', C+'forge-launcher/src/command.rs:11': 'copy', C+'forge-launcher/src/command.rs:38': 'copy',
         C+'forge-launcher/src/command.rs:7': 'copy', C+'forge-launcher/src/lib.rs:38': 'copy', C+'forge-app/src/check.rs:53': 'copy', C+'forge-capabilities/src/deliver.rs:17': 'copy', C+'forge-launcher/src/command.rs:59': 'local'},
  enf='forge-cli parses once and hands forge-launcher a Command value; the launcher has no word list')
d('command line of Forge', st='multi-differ', on=C+'forge-cli/src/cli.rs:100', os='forge_cli::cli (with forge_services ServeTarget the one serve-word parser, lsp relay included)',
  kinds={C+'forge-capabilities/src/deliver.rs:17': 'copy', C+'forge-services/src/serve.rs:24': 'owner', C+'forge-services/src/serve.rs:41': 'owner', C+'forge-services/src/mcp/mod.rs:122': 'copy', C+'forge-app/src/servers.rs:413': 'copy'},
  diffs=[D('`forge serve types app` or `forge serve lsp python --hub` (the forms the help text gives)', 'crates/forge-cli/src/cli.rs:254 help: accepted', 'crates/forge-services/src/serve.rs:24 ServeTarget::parse: refused as a usage error')],
  enf='clap help derived from ServeTarget; ServerName gains the lsp relay so mcp::prepare and forge-app stop spelling words')
d('exit code of an ended process', st='multi-differ')
d('exit of a use case', st='single')
d('install method of this Forge', st='single', on=C+'forge-app/src/self_update.rs:21', os='forge_app::self_update', diffs=[],
  kinds={C+'forge-app/src/self_update.rs:14': 'local', 'packs/python/commands/pipx.yaml:1': 'local', 'packs/python/uv/tools/uv.yaml:39': 'local'}, enf='Method enum private to self_update')
d('failure of a function or extension', st='multi-differ', on=C+'forge-sdk/src/action.rs:554', os='forge_sdk::action (ActionResponse::failure)',
  kinds={C+'forge-sdk/src/action.rs:554': 'owner', C+'forge-check/src/functions/mod.rs:144': 'copy', C+'forge-extensions/src/support/mod.rs:72': 'copy'},
  diffs=[D('a tool a declared call skips (ToolAnswer::Skipped)', 'crates/forge-extensions/src/support/mod.rs:72 ExtError::into_response: ran with a note', 'crates/forge-check/src/functions/locks.rs:88 engine functions: ActionResponse::skipped')],
  enf='functions::failed goes; all failures through ActionResponse::failure')
d('lock files of a package manager', st='multi-differ', on='none', os='forge_packs::model::ecosystem (each manager\'s ecosystem.yaml `locks` entry: files, rank, lock op; data locks, the lockfiles role and the policies derived from it)',
  enf='one locks declaration per manager in pack data; a load-time check that data locks, role lockfiles and policy lists agree with it')
d('version of a dependency', st='multi-differ', on='none', os='forge_core::version (one DepVersion), re-exported by forge-model and forge-sdk',
  kinds={C+'forge-sdk/src/version.rs:1': 'copy', C+'forge-model/src/deps.rs:21': 'copy', C+'forge-check/src/exec/keys/ops/versions.rs:16': 'copy', C+'forge-check/src/exec/keys/ops/versions.rs:65': 'copy', C+'forge-packs/src/load/support/versions.rs:15': 'copy'},
  enf='one DepVersion in forge-core')
d('Testcontainers module of an image', st='single')
d('candidate of a tool finding', st='multi-differ', on='none', os='forge_extensions::support (Call::candidate_of(&ToolFinding))',
  kinds={C+'forge-extensions/src/kubernetes/manifests.rs:69': 'copy', C+'forge-extensions/src/openapi/specs.rs:98': 'copy', C+'forge-extensions/src/terraform/tflint.rs:104': 'copy', C+'forge-extensions/src/support/mod.rs:226': 'delegate'},
  enf='one Call::candidate_of in support; the three checks call it')
d('note of an unavailable tool given to pack code', st='multi-differ', on=C+'forge-tools/src/resolve.rs:162', os='forge_tools::resolve (Unavailable::note, carried whole into the tool slot)',
  add={C+'forge-tools/src/resolve.rs:162': 'owner', C+'forge-check/src/exec/action/code.rs:131': 'copy', C+'forge-extensions/src/support/mod.rs:74': 'copy', C+'forge-tools/src/sdk.rs:219': 'glue'},
  diffs=[D('a rule whose extension declares a pinned tool whose pin is missing', 'crates/forge-extensions/src/support/mod.rs:74 via code.rs:131 slot: `skipped: <tool> is unavailable: ...` (NotEnforced, no next)', 'crates/forge-tools/src/resolve.rs:162 (rule\'s own tool or shell action): MissingTool note with `next: forge apply`')],
  findings=[{'code': 'DUP', 'family': 'sdk', 'at': C+'forge-check/src/exec/action/code.rs:131', 'others': [C+'forge-tools/src/resolve.rs:162', C+'forge-extensions/src/support/mod.rs:74', C+'forge-tools/src/sdk.rs:219'],
             'what': 'An unavailable tool is turned into its note in forge-tools (kind + next step), but the tool slot handed to pack code keeps only the Display text and the extension turns it into a skip of its own wording.',
             'evidence': 'code.rs:131 `ToolSlot::Unavailable { why: u.to_string() }`; support/mod.rs:74 `ActionResponse::skipped(format!("{tool} is unavailable: {why}"))`; resolve.rs:166-170 Unavailable::note',
             'severity': 'defect', 'input': 'a rule whose extension declares a pinned tool whose pin is missing: `skipped: <tool> is unavailable` with no `next: forge apply`', 'gap': 'G1', 'src': ['conv/fresh-r2:2']}])
d('forge types request', st='single')
d('resolved tool command line', st='multi-same', on=C+'forge-tools/src/resolve.rs:51', os='forge_tools::resolve (ResolvedTool; the SDK type built from it by one conversion)',
  add={C+'forge-tools/src/resolve.rs:51': 'owner', C+'forge-check/src/exec/action/code.rs:120': 'glue'}, kinds={C+'forge-sdk/src/action.rs:221': 'copy'}, diffs=[],
  findings=[{'code': 'DUP', 'family': 'sdk', 'at': C+'forge-sdk/src/action.rs:233', 'others': [C+'forge-tools/src/resolve.rs:51', C+'forge-check/src/exec/action/code.rs:124'],
             'what': 'Two pub types named ResolvedTool for one resolution; the conversion maps an empty argv to an empty program path instead of making it unrepresentable; version goes from Version to String.',
             'evidence': "code.rs:124 `r.argv.split_first().map_or((String::new(), Vec::new()), ...)`", 'severity': 'smell', 'input': '', 'gap': 'G1', 'src': ['conv/fresh-r0:2']}])
d('sandbox value contract', st='multi-same', on=C+'forge-sdk/src/sandbox.rs:12',
  add={C+'forge-apply/src/desired/mod.rs:71': 'copy', C+'forge-app/src/wiring.rs:59': 'glue'}, diffs=[], os='forge_sdk::sandbox (one Result<Vec<PathBuf>, Missing> type through to forge-apply)',
  findings=[{'code': 'DR7', 'family': 'sdk', 'at': C+'forge-app/src/wiring.rs:63', 'others': [C+'forge-sdk/src/sandbox.rs:19', C+'forge-apply/src/desired/mod.rs:74', C+'forge-packs/src/model/items.rs:799'],
             'what': 'The SDK SandboxValue re-invents Result inside a Result, folded into a third Result<Vec<String>, String> (paths to lossy strings): a broken extension and \'this machine has none\' become indistinguishable; two pub enums named SandboxValue mean different things.',
             'evidence': 'sandbox.rs:19 SandboxValue{Found(Vec<PathBuf>),Missing(String)} in Result<_,SdkError>; wiring.rs:63-67 folds Missing and Err into Err(String)', 'severity': 'smell', 'input': '', 'gap': 'G1', 'src': ['conv/fresh-r0:8']}],
  enf='forge-apply SandboxValues::find returns the SDK result type')
d('TypeScript source extensions', st='multi-differ', on='packs/typescript/ecosystem.yaml:97', os='pack data (typescript ecosystem.yaml files), read by forge-ecosystems and the extensions',
  add={'packs/typescript/ecosystem.yaml:97': 'owner', C+'forge-ecosystems/src/typescript/types.rs:48': 'copy', C+'forge-ecosystems/src/typescript/types.rs:293': 'copy'}, kinds={C+'forge-extensions/src/typescript/public_api.rs:21': 'copy'},
  diffs=[D('package.json main `dist/index` whose source is index.cjs', 'crates/forge-extensions/src/typescript/public_api.rs:21 SOURCE (no .cjs): entry file not found', 'crates/forge-ecosystems/src/typescript/types.rs:293 without_ext: strips .cjs')],
  findings=[{'code': 'DUP', 'family': 'extensions', 'at': C+'forge-extensions/src/typescript/public_api.rs:21', 'others': ['packs/typescript/ecosystem.yaml:97', C+'forge-ecosystems/src/typescript/types.rs:48', C+'forge-ecosystems/src/typescript/types.rs:293'],
             'what': 'Three Rust lists of TS/JS extensions next to pack data, and they differ: public_api\'s SOURCE lacks .cjs.',
             'evidence': 'public_api.rs:21 SOURCE = [.ts,.tsx,.mts,.cts,.js,.mjs,.jsx]; types.rs:293 without_ext includes .cjs; ecosystem.yaml:97 lists *.cjs',
             'severity': 'defect', 'input': 'package.json main `dist/index` whose source is index.cjs: public_api does not find the entry file', 'gap': 'G1', 'src': ['conv/fresh-r0:15']}],
  enf='extension list read from the pack\'s languages files data')
d('test support blocks of a source', st='single',
  findings=[{'code': 'DOC', 'family': 'pack-data', 'at': 'packs/typescript/data/test-blocks.yaml:1', 'others': ['packs/python/pytest/data/test-blocks.yaml:1', 'packs/typescript/data/test-blocks.yaml:16'],
             'what': 'Both test-blocks files carry their header comment twice; the TypeScript mock util matches only vi.mock/jest.mock, so bun\'s and node:test\'s mock.module calls are not test support blocks though the runner packs own those APIs.',
             'evidence': "test-blocks.yaml lines 1-4 == 6-9; pytest test-blocks.yaml 1-3 == 5-7; :16 `regex: '^(vi|jest)[.](do)?[mM]ock[(]'`",
             'severity': 'drift', 'input': 'a bun test file calling mock.module(...): not a test support block', 'gap': 'G1', 'src': ['conv/fresh-r1:9']}])
d('forge types request', st='single',
  findings=[{'code': 'DUP', 'family': 'servers', 'at': C+'forge-services/src/types/client.rs:240', 'others': [C+'forge-cli/src/internal.rs:45', C+'forge-services/src/types/client.rs:246', C+'forge-services/src/types/service/connections.rs:174'],
             'what': 'The `unreadable request:` wording is formatted into strings at four sites while typed Unreadable variants exist; the same variant also carries `no status` and an answer serialisation error without the prefix, so its text depends on the site.',
             'evidence': 'client.rs:42-43 `#[error("{0}")] Unreadable(String)`; client.rs:248 `.map_err(|e| TypesError::Unreadable(e.to_string()))`', 'severity': 'smell', 'input': '', 'gap': 'G1', 'src': ['conv/fresh-r2:11']}])

json.dump(M, open('manual.json', 'w'), indent=1)
print(len(M))
M['command class as the launcher sees it']['patch']={
 'DUP '+C+'forge-cli/src/main.rs:48': {'severity':'drift','input':'','what':'The command is classified by clap, by is_hook (first non-flag word), by the launcher\'s Command::classify and by agent_may_run (first word, flags included), each from its own literal list; they agree on every current command word, nothing ties them (ver/g09 missed7: the serve input belongs to the DOC defect at command.rs:41)'},
 'DUP '+C+'forge-launcher/src/command.rs:38': {'severity':'drift','input':'','others':[C+'forge-cli/src/cli.rs:24',C+'forge-cli/src/cli.rs:240']}}
M["apply's tour"]['findings']=[{'code':'DOC','family':'cli-composition','at':C+'forge-app/src/apply/round.rs:58','others':[C+'forge-app/src/forge_yaml.rs:13',C+'forge-cli/src/tour.rs:30'],
 'what':'round.rs repeats forge_yaml\'s DECLINED text ("declined at forge apply") as a literal inside the prompt instead of using the constant (tour.rs OFF "off at forge apply" is a distinct word for rules).',
 'evidence':'forge_yaml.rs:13 DECLINED; round.rs:58 literal in the prompt','severity':'smell','input':'','gap':'G2','src':['ver/g09:missed5']}]
M['type-service contract']['findings']=[{'code':'ERR','family':'ecosystems','at':C+'forge-ecosystems/src/python/types.rs:38','others':[],
 'what':'The tool file\'s `unresolved` pattern (a fancy_regex Pattern at load) is compiled again with the regex crate and dropped silently when it uses lookaround: unresolved imports are then not recognised, no note.',
 'evidence':'python/types.rs:38 `regex::Regex::new(p).ok()`','severity':'smell','input':'an `unresolved` pattern with a lookahead `(?=...)`: no unresolved import is ever recognised','gap':'G2','src':['ver/g09:missed3']}]
json.dump(M, open('manual.json', 'w'), indent=1)
def u(name, **kw):
    M.setdefault(name, {}).update(kw)
u('Testcontainers module of an image', st='single', on=C+'forge-extensions/src/docker/compose/services.rs:192', os='forge_extensions::docker::compose::services',
  kinds={C+'forge-extensions/src/docker/compose/setup.rs:47': 'delegate'}, enf='module_of pub(super) in docker/compose; setup asks it')
u('asking the person a question', st='single', on=C+'forge-app/src/port.rs:45', os='forge_app::port (Question/Reply); forge_cli::terminal answers it',
  kinds={C+'forge-app/src/port.rs:63': 'owner', C+'forge-app/src/port.rs:80': 'owner', C+'forge-cli/src/terminal.rs:108': 'delegate', C+'forge-cli/src/terminal.rs:143': 'local', C+'forge-cli/src/terminal.rs:158': 'local'},
  enf='use cases ask only through the Prompt port')
u('library entry', st='single', on=C+'forge-packs/src/model/ecosystem.rs:171', os='forge_packs::model::ecosystem', kinds={C+'forge-packs/src/load/eco.rs:431': 'delegate'}, enf='Library built only by load/eco.rs')
u('matches of an ast-grep rule', st='single', on=C+'forge-check/src/exec/astgrep.rs:68', os='forge_check::exec::astgrep (forge_sdk::types::Match the answer type)',
  kinds={C+'forge-sdk/src/types.rs:98': 'local'}, enf='hits() pub(crate); the SDK Match is only its wire answer')
u('modules a Python text imports', st='single', on=C+'forge-ecosystems/src/python/imports.rs:36', os='forge_ecosystems::python::imports',
  kinds={C+'forge-ecosystems/src/python/reach.rs:214': 'delegate', C+'forge-ecosystems/src/python/reach.rs:117': 'delegate'}, enf='import_spans pub(crate); reach reads statements through it')
u('pattern ready to match', st='single', on=C+'forge-packs/src/model/values.rs:29', os='forge_packs::model::values (Pattern); forge-check Compiled wraps it with its render',
  kinds={C+'forge-check/src/exec/pattern.rs:15': 'delegate', C+'forge-packs/src/model/values.rs:34': 'owner', C+'forge-packs/src/model/values.rs:39': 'owner'}, enf='Pattern compiled only at load (DR1)')
u("planned edit of a runner's config", st='single', on=C+'forge-extensions/src/typescript/test_runners/edit.rs:1', os='forge_extensions::typescript::test_runners::edit',
  kinds={C+'forge-extensions/src/typescript/test_runners/mod.rs:168': 'local'}, enf='edit module pub(super)')
u('question a where asks', st='multi-same', on=C+'forge-packs/src/model/items.rs:184', os='forge_packs::model (TypeTest/TypeSpec), the SDK serialising it (no mirror)',
  kinds={C+'forge-packs/src/model/items.rs:203': 'owner', C+'forge-sdk/src/types.rs:65': 'copy', C+'forge-sdk/src/types.rs:76': 'copy', C+'forge-check/src/exec/astgrep.rs:99': 'glue'}, diffs=[],
  enf='SDK re-exports the model types (Serialize/JsonSchema on them)')
u('settings fields of a source', st='single', on=C+'forge-extensions/src/support/env_template.rs:18', os='forge_extensions::support::env_template (fields per language read by each extension)',
  kinds={C+'forge-extensions/src/python/env_example.rs:27': 'local', C+'forge-extensions/src/typescript/env_example.rs:20': 'local'}, enf='each language reads its own fields; env_template owns the field model')
u("tool's settings file", st='single', on=C+'forge-extensions/src/python/pytest_settings/file.rs:1', os='forge_extensions::python::pytest_settings::file',
  kinds={C+'forge-cli/src/main.rs:186': 'local', C+'forge-extensions/src/python/drf_permissions.rs:116': 'local'}, enf='file module pub(super)')
u('whether a person can be asked', st='single', on=C+'forge-app/src/port.rs:36', os='forge_app::port (Terminal); forge_cli::terminal answers it',
  kinds={C+'forge-cli/src/terminal.rs:100': 'delegate', C+'forge-app/src/port.rs:75': 'owner', C+'forge-app/src/port.rs:77': 'owner'}, enf='NoTerminal/NoTour removed (DEAD); Console the only answer')
u('whether a venv imports project code from the working tree', st='single', on=C+'forge-ecosystems/src/python/environment.rs:112', os='forge_ecosystems::python::environment',
  kinds={C+'forge-sdk/src/ecosystem.rs:144': 'local'}, enf='check_isolated private; the probed interpreter used (see "interpreter of an environment")')
u('working directory at start', st='single', on=C+'forge-core/src/world/env.rs:107', os='forge_core::world::env', kinds={C+'forge-app/src/exit.rs:51': 'local'}, enf='Env::cwd the only reader')
u("your-files stage of apply's tour", st='single', on=C+'forge-app/src/port.rs:176', os='forge_app::port (stage); forge_cli::tour draws it', kinds={C+'forge-cli/src/tour.rs:680': 'delegate'}, enf='tour reaches it through the port')
u('note of an unavailable tool given to pack code', enf='ToolSlot::Unavailable carries the Unavailable value (not its text); support turns it into the note forge-tools builds')
u('resolved tool command line', enf='one From<&ResolvedTool> for the SDK type, argv non-empty by construction')
u('test support blocks of a source', on=C+'forge-check/src/functions/tests.rs:20', os='forge_check::functions::tests', enf='language punctuation moved to the test-blocks data (INV4)')
json.dump(M, open('manual.json', 'w'), indent=1)
u("apply's tour", st='multi-same', kinds={C+'forge-cli/src/tour.rs:110': 'copy', C+'forge-core/src/ids.rs:248': 'owner'})
u('choices of a tour step', st='multi-same', kinds={C+'forge-cli/src/tour.rs:300': 'copy'})
u('exit of a use case', st='multi-differ', on=C+'forge-app/src/exit.rs:96', os='forge_app::exit (Exit and AppError::exit)',
  kinds={C+'forge-cli/src/internal.rs:18': 'copy', C+'forge-cli/src/main.rs:158': 'copy', C+'forge-cli/src/main.rs:175': 'copy'},
  diffs=[D('`forge internal download-forge` failing', 'crates/forge-cli/src/internal.rs:18: exits 1', 'its doc and Exit::CouldNotRun (crates/forge-app/src/exit.rs:24): 2 when it could not answer')],
  enf='forge-cli returns Exit values only (CI pattern for ExitCode::from(<literal>) in forge-cli)')
u('forge types request', st='multi-same', add={C+'forge-cli/src/internal.rs:45': 'copy', C+'forge-services/src/types/service/connections.rs:174': 'copy'}, enf='TypesError::Unreadable carries its prefix in its #[error]; sites pass the source error')
u('npm registries', st='multi-same', add={'packs/supply-chain/data/new-deps.yaml:5': 'owner'}, kinds={C+'forge-extensions/src/supply_chain/new_deps/npm.rs:92': 'copy'})
u('pseudo-terminal size', st='multi-same', on=C+'forge-tests/src/terminal.rs:49', os='forge_tests::terminal (one SIZE const)', kinds={C+'forge-tests/src/terminal.rs:49': 'owner', C+'forge-tests/src/terminal.rs:121': 'copy'}, enf='one const read by start() and screen()')
u('version of a package the project runs', st='multi-differ', on='none', os='forge_packs::model::environment (Installed::version over the ecosystem\'s installed data), handed to pack code',
  add={C+'forge-packs/src/model/environment.rs:25': 'owner', C+'forge-app/src/wiring.rs:121': 'delegate'}, kinds={C+'forge-extensions/src/typescript/test_runners/mod.rs:205': 'copy'},
  diffs=[D('a project whose packages are installed outside node_modules/<name> (pnpm virtual store, hoisted workspace root)', 'crates/forge-packs/src/model/environment.rs:25 package_dir (engine): found', 'crates/forge-extensions/src/typescript/test_runners/mod.rs:205: not found (path literal node_modules/<name>/package.json)')],
  enf='pack code receives installed versions through the request')
u('Testcontainers module of an image', drop_dup_at=[C+'forge-extensions/src/docker/compose/setup.rs:57'])
u('whether a venv imports project code from the working tree', drop_dup_at=[C+'forge-ecosystems/src/python/environment.rs:118'])
u('dependencies directory of a language', add={C+'forge-ecosystems/src/python/types.rs:372': 'copy', C+'forge-ecosystems/src/type_server.rs:117': 'owner', C+'forge-ecosystems/src/typescript/types.rs:314': 'copy'},
  diffs=[D('a declaration at `<repo>/.venv/lib/python3.12/dist-packages/pkg/m.py`', 'crates/forge-ecosystems/src/python/types.rs:372 library_rel: a library file', 'crates/forge-ecosystems/src/type_server.rs:117 (DEPENDENCIES = /site-packages/): project code, its hierarchy not cached')])
u('command class as the launcher sees it', diffs=[
  D('`forge serve types` in a project pinning another cached release', 'crates/forge-launcher/src/command.rs:41 classify: Exempt, the installed binary runs', 'spec 11.35: every command is launched, serve included'),
  D('a forge line in the agent\'s Bash with a flag before the subcommand (`forge --json hook stop`)', 'crates/forge-cli/src/main.rs:48 is_hook and crates/forge-launcher/src/command.rs:38 classify: skip flags, read `hook`', 'crates/forge-app/src/check.rs:56 agent_may_run: reads `--json` as the command and refuses it')])
u('dependency a manifest declares', diffs=[
  D('`python` under tool.poetry.dependencies', 'packs/python/poetry/ecosystem.yaml:13 (engine): a dependency', 'crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:19 NOT_PACKAGES: skipped'),
  D('a peer dependency locked in pnpm-lock.yaml', 'crates/forge-ecosystems/src/typescript/mod.rs:146 pnpm_lock (dependencies/devDependencies/optionalDependencies only): keeps its declared lowest', 'packs/typescript/ecosystem.yaml:40 (peerDependencies read): declared'),
  D('a manager added to the packs (pdm\'s tool.pdm.dev-dependencies)', 'pack data (engine): read', 'crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:11 REQUIREMENT_KEYS: not read')])
u('file of a dotted Python module', diffs=[
  D('`from config.base import *` with files config/base.py and appconfig/base.py', 'crates/forge-extensions/src/python/drf_permissions.rs:155 imported(): follows both (ends_with without a path boundary)', 'crates/forge-extensions/src/python/import_linter.rs:236: requires `/config/base.py` or exact', 'crates/forge-ecosystems/src/python/reach.rs:131: resolves from the roots only'),
  D('several matching files', 'import_linter.rs:236: the shortest path', 'drf_permissions.rs:155: all of them')])
u('identifier at an offset', diffs=[
  D('Python `class Café` named by a definition location', 'crates/forge-ecosystems/src/python/types.rs:459 word_at (ASCII): `Caf`', 'crates/forge-ecosystems/src/python/types.rs:436 last_name (Unicode): `Café`'),
  D('Python text `$x`', 'crates/forge-extensions/src/support/text.rs:6 is_word: one word `$x`', 'crates/forge-ecosystems/src/lsp.rs:264 is_word with DOLLAR=false (Python): `x`')])
u('lock files of a package manager', diffs=[
  D('stale bun.lock', 'packs/typescript/bun/data/locks.yaml:11 (told to the agent): `bun install --lockfile-only` (scripts run)', 'packs/typescript/bun/tools/bun.yaml:74 lock op (lock-sync): `--ignore-scripts`'),
  D('a repository holding both bun.lock and package-lock.json', 'data locks rank (lock-updated): npm 2 before bun 4', 'ecosystem.yaml locks rank (dependency readers): bun 10 before npm 40'),
  D('a project locked with npm-shrinkwrap.json', 'js-packaging-files role and npm environment setup: a lock', 'js-type-environment role, data locks.npm and lockfile-lint read.names: not a lock'),
  D('a rule using @lockfiles on Pipfile.lock', 'packs/code/roles/lockfiles.yaml (6 names): not a lock (source)', 'packs/safety/policies/lockfile-hand-edit.yaml (19 names): a lock')])
u('program name', diffs=[
  D('advice text naming a command, with only the claude-forge binary on PATH (cargo install)', 'crates/forge-capabilities/src/store.rs:52 OffReason/KeyRefused, apply/ask.rs, apply/mod.rs: `forge …` (no such command on PATH)', 'texts formatting PROGRAM (crates/forge-core/src/lib.rs:38): `claude-forge …`')])
u('role id an extension reads', diffs=[
  D('a Django project whose migrations live outside migrations/', 'path literal `migrations/` in the extension: judged as source', 'a declared role would name them: judged as migrations')])
u('top-level modules of installed distributions', diffs=[
  D('RECORD listing `_cffi_backend.cpython-311-darwin.so` and no top_level.txt', 'crates/forge-ecosystems/src/python/modules.rs:22 record_module: `_cffi_backend`', 'crates/forge-ecosystems/src/python/reach.rs:240 tops_of: dropped (contains \'.\')'),
  D('an empty top_level.txt', 'modules.rs:22 installed: no module', 'reach.rs:240 tops_of: falls back to RECORD'),
  D('a dist-info named `Foo_Bar-1.0.dist-info`', 'modules.rs installed: normalised with the names code', 'reach.rs:177: its own normalized()')])
u('version of a dependency', diffs=[
  D("lock version '1.2.3-rc.1'", 'crates/forge-sdk/src/version.rs:12 DepVersion::coerce: keeps the pre-release', 'crates/forge-model/src/deps.rs:21 (Version::coerce): drops it'),
  D('unreadable version text', "forge-sdk: 'unknown'", "forge-model: 'an unreadable version' (the text UnitRequest.dependencies carries to pack code)"),
  D("range '*' or '<5'", 'crates/forge-check/src/exec/keys/ops/versions.rs:16 lowest: None (0.0.0 filtered)', 'DepVersion::npm_lowest: Known(0.0.0)'),
  D("'v2.16'", 'crates/forge-packs/src/load/support/versions.rs:15 version(): refused', 'DepVersion::coerce: 2.16.0', 'versions.rs:65 full_version: missing parts filled with 9999')],
  patch={' '+C+'forge-sdk/src/version.rs:23': {'code': 'ERR', 'severity': 'smell', 'input': "lock text 'github:org/foo#v2': Known(2.0.0) instead of Unknown (03.26 unreadable satisfies every range)", 'others': [C+'forge-ecosystems/src/typescript/mod.rs:63']}})
u('whether a Python name is private', diffs=[
  D("`__version__` in a deleted module's base __all__", 'crates/forge-extensions/src/python/public_api.rs:67 and docs/mentions.rs:183: private (no finding)', 'crates/forge-extensions/src/python/condor.rs:102: public')])
u('whole-project Python checks support', diffs=[
  D('a project whose venv adds repository paths through .pth', 'crates/forge-check/src/base_tree.rs:149 (engine tree): the prepared PYTHONPATH (python_paths)', 'crates/forge-extensions/src/python/whole.rs:105 base_tree: none, so lint-imports at base imports from the working tree'),
  D('ignored directories (node_modules, .venv)', 'engine tree: linked', 'extension trees: absent'),
  D('a stale file left in openapi-base by an earlier run', 'engine tree: dest removed first', 'crates/forge-extensions/src/openapi/specs.rs:121: kept and read')])
u('helm check', patch={'DUP '+C+'forge-extensions/src/kubernetes/helm/lint.rs:79': {'severity': 'drift', 'family': 'extensions', 'others': [C+'forge-tests/src/pack_test.rs:132'], 'evidence': "lint.rs:79 `chart.replace('/', \"_\")`"}})
u('unresolved imports of declared dependencies', patch={' '+C+'forge-check/src/exec/action/tool.rs:125': {'code': 'DUP', 'severity': 'defect', 'family': 'tool-run',
  'others': [C+'forge-ecosystems/src/python/types.rs:97', C+'forge-packs/src/model/tool_diagnostics.rs:111'],
  'evidence': 'tool.rs:125 `diagnostics.unresolved(&format!("[{c}] {}", f.message))`; python/types.rs:97 `format!("[{}] {}", d.code.as_deref().unwrap_or(""), d.message)`',
  'input': 'a diagnostic with no code: tool.rs:125 matches the bare message, python/types.rs:97 matches `[] <message>`, so an anchored `unresolved` pattern holds in one and not the other; types.rs also ignores the pattern\'s `relative` exclusion'}})
json.dump(M, open('manual.json', 'w'), indent=1)
u('unresolved imports of declared dependencies', st='multi-differ', add={C+'forge-ecosystems/src/python/types.rs:97': 'copy', C+'forge-packs/src/model/tool_diagnostics.rs:111': 'owner'},
  os='forge_packs::model::tool_diagnostics (Diagnostics::unresolved over one rendered line)',
  diffs=[D('a diagnostic with no code checked against an anchored `unresolved` pattern', 'crates/forge-check/src/exec/action/tool.rs:125: the bare message', 'crates/forge-ecosystems/src/python/types.rs:97: `[] <message>` (and the pattern\'s `relative` exclusion ignored)')],
  enf='one renderer of the diagnostic line next to Diagnostics::unresolved; python types ask it')
u('lock files of a package manager', patch={'DOC packs/python/uv/data/locks.yaml:1': {'severity': 'smell', 'others': ['packs/supply-chain/data/new-deps.yaml:1']}})
json.dump(M, open('manual.json', 'w'), indent=1)
u('SDK contract types', drop_findings=['close/c08-api.f:49'])
u('what a server found for a metavariable', drop_findings=['close/c14-modules.f:27'])
u('crate layering', on='ARCHITECTURE.md:56')
u('unresolved imports of declared dependencies', on=C+'forge-packs/src/model/tool_diagnostics.rs:111')
json.dump(M, open('manual.json', 'w'), indent=1)
