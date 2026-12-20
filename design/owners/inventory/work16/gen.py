import csv, json, sys
T = "crates/forge-tools/src/"
TSV = "/private/tmp/claude-503/s/086674814698/scratchpad/inv/lists/p16.tsv"
OUT = "/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/p16.jsonl"

# same_as shorthands
RP_JOIN = "crates/forge-core/src/relpath.rs:84"
RP_DIROF = "crates/forge-core/src/relpath.rs:69"
RP_ANC = "crates/forge-core/src/relpath.rs:74"
RP_NORM = "crates/forge-core/src/relpath.rs:50"
RP_REL = "crates/forge-core/src/relpath.rs:7"
UNITS_OF_PATH = "crates/forge-model/src/units.rs:119"
SHARED_OWNER = "crates/forge-check/src/exec/mod.rs:292"
PLACED_COVERS = "crates/forge-app/src/hook/cache.rs:47"
STEPS_UNDER = "crates/forge-check/src/run/steps.rs:153"
ENV_INPUTS = "crates/forge-app/src/environments.rs:298"
FAIL_REASON = "crates/forge-core/src/failure.rs:11"
SH_LAUNCHER = "crates/forge-check/src/exec/shell.rs:243"
APP_LAUNCHERS = "crates/forge-app/src/exec.rs:92"
ENV_FIND = "crates/forge-core/src/world/env.rs:128"
APP_ONPATH = "crates/forge-app/src/exec.rs:112"
SH_LOCATION = "crates/forge-check/src/exec/shell.rs:107"
CHK_REPOPATH = "crates/forge-check/src/exec/action.rs:179"
UNIT_REPOPATH = "crates/forge-check/src/exec/mod.rs:188"
UNIT_RELATIVE = "crates/forge-check/src/exec/mod.rs:180"
CHK_TOOLOP = "crates/forge-check/src/exec/action/tool.rs:21"
CHK_ONE_RUN = "crates/forge-check/src/exec/action/once.rs:36"
CHK_ONE_READ = "crates/forge-check/src/exec/action/once.rs:92"
CHK_WRITE = "crates/forge-check/src/exec/action/tool.rs:223"
CHK_DATA = "crates/forge-check/src/exec/action.rs:204"
CHK_DATALIST = "crates/forge-check/src/exec/action.rs:210"
CHK_SEV = "crates/forge-check/src/exec/action/code.rs:170"
SDK_NOTEKIND = "crates/forge-sdk/src/action.rs:502"
LSP_DIAG = "crates/forge-ecosystems/src/lsp.rs:316"
PTR_PACKS = "crates/forge-packs/src/model/support.rs:544"
PTR_APPLY = "crates/forge-apply/src/setup/edit.rs:37"
PTR_ESC = "crates/forge-packs/src/issues.rs:173"
KP_TEXT = "crates/forge-core/src/keypath.rs:11"
APPLY_LAYER = "crates/forge-apply/src/desired/tools.rs:157"
CHK_CODES = "crates/forge-check/src/exec/mod.rs:311"
REP_CANNOT = "crates/forge-app/src/report/sources/tools.rs:70"
REP_COVERED = "crates/forge-app/src/report/sources/tools.rs:90"
REP_AUDIT = "crates/forge-app/src/report/sources/rules.rs:195"
APP_AUDIT_HITS = "crates/forge-app/src/audit.rs:196"
APP_AUDIT_RULE = "crates/forge-app/src/audit.rs:84"
APP_MCP = "crates/forge-app/src/servers.rs:388"
CACHE_PINNED = "crates/forge-app/src/hook/cache.rs:253"
ENV_GLOB = "crates/forge-app/src/environments.rs:221"
ACT_PLACE = "crates/forge-app/src/activate.rs:56"
LOAD_VALUENAME = "crates/forge-packs/src/load/support/versions.rs:190"
APP_INSTALL = "crates/forge-app/src/pack/install.rs:21"
APP_PROV_NOTE = "crates/forge-app/src/apply/mod.rs:228"
CORE_COPYREPL = "crates/forge-core/src/fs.rs:64"
APP_DOWNLOADS = "crates/forge-app/src/apply/mod.rs:203"

E = {}
def e(i, concept, family, kind, same=(), rules=(), note=""):
    assert i not in E, i
    E[i] = dict(concept=concept, family=family, kind=kind, same_as=list(same), rules=list(rules), note=note)

# audit.rs
e(5623, "skip of an audit report a hit matches", "tool-run", "delegate", ["crates/forge-packs/src/model/tool_audit.rs:106"], [], "renders `on` with hit fields (absent -> empty) then asks AuditReport::skip_for")
e(5624, "status line of an audit status", "report-status", "dead", [REP_AUDIT], ["DEAD", "DUP"], "no caller; report/sources/rules.rs re-renders word + text itself")
e(5625, "audit status of an unavailable tool", "tool-run", "local", [], ["VIS"], "only called by of_refusal in this file; pub not needed")
e(5626, "audit status of a refused operation", "tool-run", "owner", [APP_AUDIT_HITS, APP_AUDIT_RULE], ["DUP"], "forge-app audit.rs builds AuditStatus::Unavailable/Skipped for usage errors/failures itself (Usage->Unavailable, Failed->Skipped)")
e(5627, "audit status of unreadable output", "tool-run", "copy", [FAIL_REASON], ["DUP"], "picks first 3 non-empty lines by position; forge_core::failure::reason owns 'why a process failed' (declared lines, else last 5)")
e(5628, "display cut of an audit test text", "notes-text-output", "local", [], ["VIS", "LIT"], "60/57 bare numbers; pub but only used in audit.rs")
e(5629, "audit status of a rule's test runs", "tool-run", "owner", [], [], "")
e(5630, "codes on in an effective-config text", "tool-run", "owner", [], [], "")
e(5631, "unsatisfied text for a code not on", "tool-run", "owner", [], [], "")
# config/dialect.rs
e(5632, "implementation of a config dialect kind", "documents-config", "owner", [], [], "")
e(5633, "include list form of a list flag", "documents-config", "local", [], ["DR4", "VIS"], "bool from model turned into enum at each use (3 call sites); model should hold ListForm")
e(5634, "value at a key path of a config text", "documents-config", "owner", [], ["ERR"], "parse error -> None (absent)")
e(5635, "include paths a config text names", "documents-config", "owner", [], [], "")
e(5636, "new config document holding only an include", "documents-config", "owner", [], ["ERR"], "write error -> empty text via unwrap_or_default: an empty file would be created")
e(5637, "manual removal text of a key", "documents-config", "local", [], [], "")
e(5638, "text before an include was added", "documents-config", "owner", [], [], "")
e(5639, "include value of a path in a list form", "documents-config", "local", [], [], "")
e(5640, "include paths of a value", "documents-config", "local", [], [], "")
e(5641, "value at a table path of a document", "documents-config", "copy", [T+"config/dialect.rs:106", T+"config/mod.rs:59", T+"config/mod.rs:568"], ["DUP"], "same try_fold key-path walk inlined in Dialect::get, holds_part, replaced_keys")
e(5642, "TOML value of a JSON value", "documents-config", "delegate", ["crates/forge-core/src/toml_doc.rs:24"], [], "")
e(5643, "TOML table filled from a JSON map", "documents-config", "local", [], [], "")
e(5644, "TOML table at a key path", "documents-config", "delegate", ["crates/forge-core/src/toml_doc.rs:8"], [], "")
e(5645, "TOML document as JSON", "documents-config", "delegate", ["crates/forge-core/src/toml_doc.rs:39"], [], "")
e(5646, "TOML text of a value", "documents-config", "owner", [], [], "")
e(5647, "TOML config made to include a path", "documents-config", "owner", [], ["SIZE"], "56 lines, 4 levels of match nesting")
e(5648, "TOML config with owned keys set", "documents-config", "owner", [], [], "")
e(5649, "TOML config with an include taken out", "documents-config", "owner", [], [], "")
e(5650, "JSON text of a value", "documents-config", "local", [], ["ERR"], "serialize error -> empty string")
e(5651, "JSONC document as JSON", "documents-config", "delegate", ["crates/forge-core/src/jsonc.rs:138"], [], "")
e(5652, "JSON text of a value (pretty)", "documents-config", "owner", [T+"config/dialect.rs:554"], [], "EslintFlat write repeats to_string_pretty")
e(5653, "JSON config made to include a path", "documents-config", "owner", [], [], "")
e(5654, "JSON config with owned keys set", "documents-config", "owner", [], [], "")
e(5655, "JSON config with an include taken out", "documents-config", "owner", [], [], "")
e(5656, "YAML document as JSON", "documents-config", "delegate", ["crates/forge-core/src/yaml.rs:94"], [], "")
e(5657, "YAML text of a value", "documents-config", "delegate", [T+"config/dialect.rs:342"], [], "")
e(5658, "YAML config made to include a path", "documents-config", "owner", [], ["DOC"], "block-root found by text prefix '{' and appends a line: module doc says never by searching the text")
e(5659, "new YAML document holding only an include", "documents-config", "owner", [], [], "")
e(5660, "YAML config with owned keys set", "documents-config", "owner", [], [], "always Manual")
e(5661, "YAML config with an include taken out", "documents-config", "owner", [], ["DOC"], "finds the line by exact text equality; contradicts module doc 'never by searching the text'")
e(5662, "syntax tree of a JS module", "documents-config", "local", [], [], "")
e(5663, "exported config array span of a module", "documents-config", "owner", [], [], "")
e(5664, "import paths of a module", "documents-config", "owner", [T+"config/dialect.rs:711"], ["DUP"], "imports() decides 'line imports path' by text contains, import_paths by syntax tree; they disagree on e.g. a comment line naming the path")
e(5665, "ESLint flat config as JSON", "documents-config", "owner", [], ["INV4"], "a tool-specific dialect in Rust (eslint): engine names a tool")
e(5666, "ESLint flat config text of a value", "documents-config", "owner", [T+"config/dialect.rs:342"], ["INV4"], "")
e(5667, "include paths of an ESLint flat config", "documents-config", "delegate", [T+"config/dialect.rs:534"], [], "")
e(5668, "ESLint flat config made to include a path", "documents-config", "owner", [], ["INV4", "DOC"], "checks `module.exports`/`import ` by text contains/starts_with; module doc says never searching text")
e(5669, "new ESLint flat config holding only an include", "documents-config", "owner", [], ["INV4"], "")
e(5670, "ESLint flat config with owned keys set", "documents-config", "owner", [], [], "always Manual")
e(5671, "value at a key of an ESLint flat config", "documents-config", "owner", [], [], "returns imports list regardless of key")
e(5672, "ESLint flat config with an include taken out", "documents-config", "owner", [], ["DOC"], "removes every line whose trimmed text is '...forge,' and every import line containing the path: text search")
e(5673, "TOML one-string list collapsed to the string", "documents-config", "owner", ["crates/forge-core/src/json_edit.rs:294"], [], "JSON counterpart is JsonDoc::collapse")
e(5674, "TOML key or include path removed", "documents-config", "owner", [], [], "")
e(5675, "whether a module line imports a path", "documents-config", "copy", [T+"config/dialect.rs:534"], ["DUP", "DOC"], "text heuristic (starts_with import / contains require( and path substring) vs syntax-tree import_paths")
e(5676, "texts a module had before its include", "documents-config", "owner", [], ["LIT"], "whitespace candidates table inline")
# config/mod.rs
e(5677, "repository path of a name under a directory", "paths-files", "copy", [RP_JOIN], ["DUP"], "differs: keeps '.' and repeated '/' segments; relpath::join('a','./x')='a/x', this gives 'a/./x'")
e(5678, "parent of a repository-relative directory", "paths-files", "copy", [RP_DIROF, RP_ANC], ["DUP"], "location() loop with parent() re-implements relpath::ancestors")
e(5679, "whether a config text holds a location's part", "documents-config", "owner", [], ["ERR"], "parse failure -> false (location skipped silently)")
e(5680, "config location of a tool for a directory", "documents-config", "owner", [], [], "reads the disk directly while include_edits/owned_key_edits read through the caller's `read` view")
e(5681, "config places of a tool for pack code", "documents-config", "owner", [], [], "")
e(5682, "whether a tool counts as configured for a directory", "documents-config", "owner", [], [], "")
e(5683, "whether the project configures a tool for a directory", "documents-config", "owner", [], [], "")
e(5684, "whether Forge gives its runs its own layer", "documents-config", "owner", [], [], "")
e(5685, "path of Forge's own layer of a tool", "documents-config", "owner", [T+"config/mod.rs:160", T+"config/mod.rs:459", APPLY_LAYER], ["DUP"], "four spellings of `.forge/tools/<file>`: own_layer(join), forge_layer(format), include_edits(format), forge-apply tools.rs:157(format)")
e(5686, "config file a tool run is given", "documents-config", "owner", [], ["VIS"], "only called by resolve.rs")
e(5687, "file name of a tool's layers", "documents-config", "local", [], [], "")
e(5688, "path of Forge's include layer of a tool", "documents-config", "copy", [T+"config/mod.rs:135", APPLY_LAYER], ["DUP", "VIS"], "format! copy of own_layer restricted to include layering; only replaced_keys calls it")
e(5689, "path of the personal layer for a directory", "documents-config", "owner", [], [], "")
e(5690, "personal layer applying to a run", "documents-config", "delegate", [T+"config/mod.rs:169"], ["VIS"], "only run_layer calls it")
e(5691, "include path of a file as a config names it", "paths-files", "owner", [], [], "")
e(5692, "whether two include paths name the same file", "paths-files", "owner", ["crates/forge-model/src/units.rs:265"], ["VIS"], "only dialect.rs uses it")
e(5693, "whether a config value holds a recorded value", "documents-config", "owner", [], ["VIS"], "only dialect.rs uses it")
e(5694, "deep merge of JSON values", "documents-config", "owner", [], ["VIS"], "only render_forge_layer uses it")
e(5695, "value put at a JSON pointer", "documents-config", "owner", ["crates/forge-core/src/json_edit.rs:193"], ["SIZE"], "45 lines; pointer segment unescape duplicated (see fill_pointer)")
e(5696, "pointer template filled with a code", "documents-config", "copy", [PTR_ESC], ["DUP"], "escapes ~ and / by hand like forge-packs issues.rs; unescape copies at config/mod.rs:306, support.rs:544, setup/edit.rs:37")
e(5697, "config place of a code", "documents-config", "owner", [T+"read/lines.rs:12"], ["DUP"], "named-groups-of-a-match extraction inlined (same as lines::fields_of)")
e(5698, "config and dialect of a tool", "documents-config", "local", [], [], "")
e(5699, "config files each directory edits", "documents-config", "owner", [], [], "")
e(5700, "content of Forge's layer", "documents-config", "owner", [], [], "")
e(5701, "include edits of each config location", "documents-config", "owner", [APPLY_LAYER], ["DUP"], "recomputes layer path with format! (copy of forge_layer); forge-apply recomputes relative() of the same path again")
e(5702, "file of owned keys alone", "documents-config", "owner", [], [], "")
e(5703, "owned key edits of each config location", "documents-config", "owner", [], [], "")
e(5704, "content of the personal layer", "documents-config", "owner", [], ["NAME"], "missing layer file name reported as RenderError::NoDialect though the tool has a dialect")
e(5705, "keys of a project config that replace Forge's settings", "documents-config", "owner", [], ["ERR"], "parse failure -> no warning lines, silently")
e(5706, "include paths a project config names", "documents-config", "delegate", [T+"config/dialect.rs:113"], ["ERR"], "dialect error -> empty list (unwrap_or_default)")
# format.rs
e(5707, "formatting operation of a tool", "tool-run", "owner", [], [], "")
e(5708, "bytes unformatted", "tool-run", "owner", [], [], "")
e(5709, "active formatters", "tool-run", "glue", [], [], "")
e(5710, "bytes as the covering formatter leaves them", "tool-run", "owner", [UNIT_RELATIVE], ["ERR", "DUP"], "unit-relative path by strip_prefix inline (copy of Unit::relative); any failure -> unchanged with no note")
# launch.rs
e(5711, "launch of a tool for the agent's calls", "tool-resolution-provision", "owner", [], [], "")
e(5712, "whether a launch is still current", "tool-resolution-provision", "owner", [], [], "")
e(5713, "argv of the agent's call of a tool", "tool-resolution-provision", "owner", [], [], "")
e(5714, "words of a template value word", "tool-run", "copy", [T+"ops.rs:319", LOAD_VALUENAME], ["DUP", "DR1"], "only `{name:flag}` form, None for empty items; ops::value_words also takes `{name}` and gives Some([]); 'environment.' prefix test repeated in 3 places")
e(5715, "identities of kept paths and globs", "state-cache", "copy", [T+"versions.rs:26", ENV_INPUTS], ["DUP"], "path:size:mtime.nsec; Identity::of and environments inputs use whole-second mtime: a same-size rewrite within one second is missed there, seen here")
e(5716, "key of a launch by tool and unit", "tool-resolution-provision", "owner", [], [], "")
e(5717, "unit holding a repository path", "units-placement", "copy", [UNITS_OF_PATH, SHARED_OWNER, PLACED_COVERS], ["DUP"], "path equal to a unit dir ('packages/a') is that unit here and in SharedRun::owner; Units::of_path gives the root")
# ops.rs
e(5718, "note kind of a refusal", "tool-run", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5719, "note of a refusal", "tool-run", "owner", [], [], "")
e(5720, "text of a refusal", "tool-run", "owner", [REP_CANNOT], ["DUP"], "forge-app report/sources/tools.rs re-renders Cannot's '(it needs T N or later)' text itself")
e(5721, "text of a file with neutralised texts", "tool-run", "copy", [CORE_COPYREPL], ["DUP"], "string replace (None for non-UTF-8 file) vs copy_replacing on bytes: a non-UTF-8 file is copied for the command line but left out of the server's overlay")
e(5722, "inputs of a run on neutralised copies", "tool-run", "owner", [], ["ERR"], "remove_dir_all error ignored")
e(5723, "note of a usage error", "tool-run", "owner", [], [], "")
e(5724, "whether a bound call keeps a finding's code", "tool-run", "copy", [CHK_CODES], ["DUP"], "same enum+keeps as forge-check exec::Codes (Vec vs BTreeSet)")
e(5725, "spec of a bound operation", "tool-run", "glue", [], [], "")
e(5726, "resolved tool of a bound operation", "tool-run", "glue", [], [], "")
e(5727, "version of a bound operation", "tool-run", "glue", [], [], "")
e(5728, "name of a bound operation", "tool-run", "glue", [], [], "")
e(5729, "arguments of a bound operation", "tool-run", "glue", [], ["VIS"], "only served.rs uses it")
e(5730, "declaration of a bound operation", "tool-run", "glue", [], ["VIS"], "only served.rs uses it")
e(5731, "whether a template names a placeholder", "tool-run", "owner", [], [], "")
e(5732, "words of an operation call", "tool-run", "owner", [], ["DR1"], "template word kinds decided by string match each call; value_words computed twice per word")
e(5733, "words of a template value word", "tool-run", "owner", [T+"launch.rs:114", LOAD_VALUENAME], ["DUP", "DR1"], "see launch::flagged; 'environment.'/provided check repeated")
e(5734, "template word filled with call inputs", "tool-run", "owner", ["crates/forge-packs/src/load/support/versions.rs:114"], ["DOC"], "`{cache}` accepted at load and documented on OpInputs but filled by no run: kept literally (trivy --cache-dir {cache})")
e(5735, "invocation of an operation call", "tool-run", "owner", [], [], "")
e(5736, "outcome of running an operation call", "tool-run", "owner", [], [], "")
e(5737, "outcome of an operation's command line", "tool-run", "owner", [], [], "")
e(5738, "usage error an output shows", "tool-run", "owner", [], ["VIS", "DR5"], "Usage::Default and Usage::None behave the same (no default reading exists though the model says one applies)")
e(5739, "operation call bound in a unit", "tool-run", "owner", [], [], "")
e(5740, "operation call bound to a resolved tool", "tool-run", "owner", [], [], "")
e(5741, "sibling operation bound", "tool-run", "delegate", [T+"ops.rs:447"], [], "")
e(5742, "operation call bound to a spec", "tool-run", "owner", [], ["DR5", "NAME"], "a resolved tool without a version is refused as NoOperation ('invalid rule: T has no operation op'), a case said impossible")
e(5743, "name a release uses for a code", "tool-run", "owner", ["crates/forge-model/src/plan.rs:868"], [], "plan decides codes too new against dependency ranges")
e(5744, "code a diagnostic counts as", "tool-run", "owner", [], [], "")
# output.rs
e(5745, "text without terminal escapes", "notes-text-output", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5746, "cleaned output of a process", "tool-run", "owner", [], ["VIS"], "only runner.rs builds it")
e(5747, "stdout then stderr of a tool run", "tool-run", "owner", [], [], "")
e(5748, "exit code of a tool run", "tool-run", "owner", [], ["LIT"], "callers each default None to -1 (read/mod.rs:40, provided.rs:71, once.rs, forge-app audit.rs:215)")
# provided.rs
e(5749, "items of a provided value", "tool-resolution-provision", "owner", [FAIL_REASON], ["SIZE", "ERR", "DR1", "LIT"], "70 lines; tool/op ids parsed at run time, parse failure -> none silently; failure line picked by position (last line) instead of failure::reason")
e(5750, "word filled with first value items", "tool-run", "owner", [], [], "")
e(5751, "glob expanded per value item", "tool-run", "owner", [], [], "")
e(5752, "globs keeping a provided value", "tool-resolution-provision", "owner", [], [], "")
e(5753, "globs keeping every provided value of a tool", "tool-resolution-provision", "delegate", [T+"provided.rs:119"], [], "")
# provision.rs
e(5754, "asset keys of a platform", "tool-resolution-provision", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5755, "network policy of an invocation", "tool-resolution-provision", "owner", [APP_DOWNLOADS], ["DUP"], "forge-app apply/mod.rs:203 branches on env.downloads()==Off again instead of the policy")
e(5756, "note kind of a provision error", "tool-resolution-provision", "owner", [APP_PROV_NOTE], ["VIS", "DUP"], "forge-app apply prints every ensure_all failure as NoteKind::Machine, ignoring this kind")
e(5757, "note of a provision error", "tool-resolution-provision", "dead", [APP_PROV_NOTE], ["DEAD"], "no caller; forge-app apply/mod.rs:228 builds Note::new(Machine, '{tool}: {e}') instead")
e(5758, "remembered failure of a provision error", "tool-resolution-provision", "owner", [T+"resolve.rs:174"], ["DUP"], "Unavailable::from_provision builds the same InstallFailure{kind,text} by hand")
e(5759, "line of the pins installed", "notes-text-output", "owner", [], [], "")
e(5760, "provisioner under a network policy", "tool-resolution-provision", "glue", [], [], "")
e(5761, "lock on the pins installed", "tool-resolution-provision", "local", [], [], "")
e(5762, "network policy of a provisioner", "tool-resolution-provision", "glue", [], ["VIS"], "only resolve.rs calls it")
e(5763, "home of a provisioner", "tool-resolution-provision", "glue", [], ["VIS"], "only resolve.rs calls it")
e(5764, "cache error of a pin", "tool-resolution-provision", "local", [], [], "")
e(5765, "installer of a package pin", "tool-resolution-provision", "owner", [], [], "")
e(5766, "shared directory of an installer", "tool-resolution-provision", "delegate", [], [], "")
e(5767, "executable of a pin in its directory", "tool-resolution-provision", "owner", [T+"provision.rs:590"], ["DUP"], "`dir/bin/<binary>` for a launched package spelled here and again in install_package")
e(5768, "executable of a complete install", "tool-resolution-provision", "owner", [], [], "")
e(5769, "path of the install failure memory", "state-cache", "owner", [], [], "")
e(5770, "remembered install failures", "state-cache", "owner", [], ["ERR"], "unreadable file -> none (documented)")
e(5771, "install failure remembered or forgotten", "state-cache", "owner", [], ["ERR"], "every IO/lock/write error ignored silently")
e(5772, "install state of a pin", "tool-resolution-provision", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5773, "executable of a pin, installed first", "tool-resolution-provision", "owner", [], [], "")
e(5774, "install of a pin by its source", "tool-resolution-provision", "local", [], [], "")
e(5775, "install of a release pin", "tool-resolution-provision", "owner", [], [], "")
e(5776, "install of a package pin", "tool-resolution-provision", "owner", [FAIL_REASON, SH_LAUNCHER, APP_LAUNCHERS, APP_MCP], ["SIZE", "DUP", "LIT"], "96 lines; last stderr line by position (failure::reason owns it); writes its own sh launcher script (3 copies); 0o755 literal")
e(5777, "pinned tools among tools", "tool-resolution-provision", "owner", [T+"provision.rs:643"], ["DUP"], "ensure_all re-filters the pinned tools with its own filter_map")
e(5778, "pins installed for tools", "tool-resolution-provision", "owner", [], [], "")
e(5779, "text of a pin without a platform asset", "notes-text-output", "owner", [], [], "")
e(5780, "name of the machine in notes", "notes-text-output", "owner", [], [], "")
e(5781, "key of a pin in the failure memory", "state-cache", "local", [], [], "")
e(5782, "placeholder values of a package install", "tool-resolution-provision", "owner", [APP_MCP], ["DUP"], "forge-app servers.rs mcp_entry recomputes package/version/runtime vars with its own replace-based fill")
e(5783, "words of a network policy", "notes-text-output", "dead", [], ["DEAD"], "no formatting of a NetPolicy found; hand-written copy of serde words")
# provision/path.rs
e(5784, "PATH directories linked and pruned", "tool-resolution-provision", "owner", [], ["VIS"], "only ensure_all calls it")
e(5785, "PATH directory of a pin linked", "tool-resolution-provision", "owner", [], ["COMPAT"], "removes 'a link or a file an earlier layout left' at the directory path")
e(5786, "PATH directories of exposed tools", "tool-resolution-provision", "owner", [CACHE_PINNED, T+"resolve.rs:395"], ["DUP"], "re-decides 'tool has a pinned source' (matches!(SourceSpec::Pinned)) like hook/cache.rs:253 and resolve.rs:395")
e(5787, "PATH root pruned to kept links", "tool-resolution-provision", "owner", [], ["ERR"], "remove errors ignored")
# read/diagnostics.rs
e(5788, "location form of plain diagnostics", "tool-run", "copy", [SH_LOCATION], ["DUP"], "requires a dotted path without spaces; shell.rs location_line accepts 'Makefile:12: x' and 'my file.py:3: x', this does not")
e(5789, "hit of a matched diagnostics line", "tool-run", "owner", [], [], "")
e(5790, "hits of plain diagnostics output", "tool-run", "owner", [], [], "")
e(5791, "grouped diagnostics line read", "tool-run", "owner", [], [], "")
e(5792, "ungrouped diagnostics line read", "tool-run", "owner", [], [], "")
e(5793, "captures of a regex on a text", "tool-run", "local", [T+"read/lines.rs:12"], [], "")
# read/json.rs
e(5794, "values a key path gives", "documents-config", "delegate", ["crates/forge-core/src/keypath.rs:73"], ["VIS", "ERR", "DR1"], "parses the key path at every call; a bad path gives [] silently")
e(5795, "text of a JSON scalar", "documents-config", "copy", [KP_TEXT], ["DUP", "VIS"], "1.0 -> '1.0' here, '1' in keypath::text; null -> None here, '' there")
e(5796, "whether a document has the items shape", "tool-run", "owner", [], [], "")
e(5797, "holder part of an items path", "tool-run", "owner", [], [], "")
e(5798, "first JSON document of an output", "tool-run", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5799, "items of a JSON report", "tool-run", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5800, "field of a JSON item", "tool-run", "owner", [], [], "")
e(5801, "values of a field source", "tool-run", "owner", [], [], "")
# read/lines.rs
e(5802, "named groups of a regex match", "tool-run", "owner", [T+"config/mod.rs:378"], ["DUP"], "code_place inlines the same capture_names loop")
e(5803, "field lookup defaulting to empty", "tool-run", "local", [T+"audit.rs:17", T+"read/mod.rs:202"], ["DUP"], "same closure inlined in audit::skip_for and ReadContext::render")
e(5804, "fields of a GitHub annotation line", "tool-run", "owner", [], [], "")
e(5805, "line of a file that quotes a text", "tool-run", "owner", [], [], "")
e(5806, "hits of a reader's line part", "tool-run", "owner", [], [], "")
e(5807, "hit of fields read", "tool-run", "delegate", [T+"read/lines.rs:207"], [], "")
e(5808, "fields made the repository's", "tool-run", "owner", [], [], "")
e(5809, "hits of a JSON report's items", "tool-run", "owner", [], [], "")
e(5810, "hits of an output's lines", "tool-run", "owner", [], [], "")
e(5811, "fields and text a line starts with", "tool-run", "owner", [], [], "")
e(5812, "fields of a matched line", "tool-run", "owner", [], [], "")
e(5813, "fields added where missing", "tool-run", "local", [], [], "")
e(5814, "pattern matching a JSON item", "tool-run", "owner", [], [], "")
e(5815, "hit of a finding's fields", "tool-run", "owner", [], [], "")
# read/mod.rs
e(5816, "reading of a run's output", "tool-run", "owner", [], [], "")
e(5817, "located error hit", "tool-run", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5818, "whole-file error hit", "tool-run", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5819, "finding of a hit", "tool-run", "owner", [], [], "")
e(5820, "note about a reader's tool", "tool-run", "local", [], [], "")
e(5821, "reader text rendered", "tool-run", "owner", [], [], "")
e(5822, "path prefixes a tool prints", "paths-files", "owner", [], [], "")
e(5823, "value without Forge's directories", "paths-files", "owner", [], [], "")
e(5824, "repository path of a path a tool printed", "paths-files", "owner", [CHK_REPOPATH, UNIT_REPOPATH], ["DUP"], "forge-check action::repo_path strips only exec.root/repo (no canonical forms): '/private/tmp/r/a.py' with root '/tmp/r' stays absolute there, 'a.py' here")
# resolve.rs
e(5825, "tool a resolution note is about", "tool-resolution-provision", "dead", [], ["DEAD"], "no caller anywhere")
e(5826, "note kind of an unavailable tool", "tool-resolution-provision", "owner", [], ["VIS"], "no caller outside forge-tools")
e(5827, "note of an unavailable tool", "tool-resolution-provision", "owner", [], [], "")
e(5828, "unavailability of a provision error", "tool-resolution-provision", "copy", [T+"provision.rs:267"], ["DUP"], "builds InstallFailure{kind,text} by hand like ProvisionError::remembered")
e(5829, "text of an unavailable tool", "tool-resolution-provision", "owner", [REP_COVERED, T+"resolve.rs:682"], ["DUP"], "NotCovered and VersionUnreadable texts re-worded in report covered_line and version_lines")
e(5830, "found executable run as itself", "tool-resolution-provision", "local", [], [], "")
e(5831, "what a search found or why not", "tool-resolution-provision", "owner", [], [], "")
e(5832, "tool resolver", "tool-resolution-provision", "glue", [], [], "")
e(5833, "tools a resolver knows", "tool-resolution-provision", "glue", [], [], "")
e(5834, "runner of a resolver", "tool-resolution-provision", "glue", [], [], "")
e(5835, "version cache of a resolver", "tool-resolution-provision", "glue", [], ["VIS"], "only provided.rs calls it")
e(5836, "provisioner of a resolver", "tool-resolution-provision", "glue", [], [], "")
e(5837, "network policy of a resolver", "tool-resolution-provision", "glue", [], ["VIS"], "only pin_search calls it")
e(5838, "home of a resolver", "tool-resolution-provision", "glue", [], [], "")
e(5839, "resolution of a tool in a unit", "tool-resolution-provision", "owner", [], [], "INV2 owner")
e(5840, "resolution of one tool id", "tool-resolution-provision", "owner", [T+"resolve.rs:395"], [], "")
e(5841, "executable of a pin", "tool-resolution-provision", "delegate", [T+"provision.rs:459"], ["ERR"], "provision error dropped (ok())")
e(5842, "pin install holding an executable", "tool-resolution-provision", "owner", [], [], "")
e(5843, "executable names a source looks for", "tool-resolution-provision", "owner", [], [], "")
e(5844, "tool on the search path", "tool-resolution-provision", "delegate", [T+"runner.rs:36"], [], "")
e(5845, "launch words with a resolved program", "tool-resolution-provision", "owner", [], ["DR1"], "decides 'is a Forge tool' by parsing argv[0] as a ToolId at run time")
e(5846, "executable a tool's sources yield", "tool-resolution-provision", "owner", [], ["DOC"], "Path source sets Provenance::Pin from the path prefix; Provenance doc says never worked out from its path")
e(5847, "tool in a unit's environment", "tool-resolution-provision", "owner", [], [], "")
e(5848, "note of a declared tool not installed", "notes-text-output", "owner", [], [], "")
e(5849, "values a tool's templates may name", "tool-resolution-provision", "owner", [LOAD_VALUENAME], ["DUP"], "builds 'environment.<k>' names; the prefix is tested again in ops, launch and forge-packs load")
e(5850, "pin found or why missing", "tool-resolution-provision", "owner", [], [], "")
e(5851, "found pin executable", "tool-resolution-provision", "local", [], [], "")
e(5852, "version of a found executable", "tool-resolution-provision", "owner", [], [], "holds the per-run Mutex while running the version process")
e(5853, "version asked through the cache", "tool-resolution-provision", "owner", [], [], "")
e(5854, "version asked of an executable", "tool-resolution-provision", "owner", [], ["LIT"], "VERSION_TIMEOUT 30 s const, not policy")
e(5855, "version cache written back", "state-cache", "delegate", [T+"versions.rs:137"], [], "")
e(5856, "names the agent calls a tool by", "tool-resolution-provision", "owner", [], [], "")
e(5857, "empty tool table", "tool-resolution-provision", "glue", [], [], "")
e(5858, "resolution kept in the table", "tool-resolution-provision", "owner", [], [], "")
e(5859, "resolution already made", "tool-resolution-provision", "glue", [], [], "")
e(5860, "every resolution of a table", "tool-resolution-provision", "glue", [], [], "")
e(5861, "version problem lines of a table", "report-status", "owner", [T+"resolve.rs:204"], ["DUP"], "re-words VersionUnreadable ('its version could not be read' vs Display 'the version of T could not be read')")
e(5862, "note subject of a resolved tool", "tool-resolution-provision", "dead", [], ["DEAD"], "no caller anywhere")
# runner.rs
e(5863, "search path of exposed and inherited dirs", "tool-run", "owner", [], [], "")
e(5864, "directories of a search path", "tool-run", "glue", [], ["VIS"], "no caller outside forge-tools")
e(5865, "first executable named on the search path", "tool-run", "copy", [ENV_FIND, APP_ONPATH], ["DUP", "VIS"], "None for a name with '/'; Env::find_executable joins it; forge-app exec.rs on_path is a third copy with its own is_executable")
e(5866, "PATH value of a search path", "tool-run", "owner", [], [], "")
e(5867, "note of a run failure", "tool-run", "owner", [], [], "")
e(5868, "tool runner", "tool-run", "glue", [], [], "")
e(5869, "servers a runner asks", "tool-run", "glue", [], [], "")
e(5870, "runner asking no server", "tool-run", "owner", [], [], "")
e(5871, "search path of a runner", "tool-run", "glue", [], [], "")
e(5872, "invocation of a tool argv", "tool-run", "owner", [], [], "")
e(5873, "output of a tool run", "tool-run", "owner", [], [], "")
# sdk.rs
e(5874, "SDK tool port", "sdk", "glue", [], [], "")
e(5875, "answer of a pack code's tool call", "sdk", "owner", [], [], "")
e(5876, "answer of a skipped call", "sdk", "local", [], [], "")
e(5877, "reading of a pack code's operation run", "sdk", "copy", [CHK_TOOLOP, CHK_ONE_RUN, CHK_ONE_READ], ["SIZE", "DUP", "ERR"], "91 lines; re-does forge-check reader setup: no 'dir' placeholder, report only when not Output, file None, no `each` groups; missing report -> read as empty")
e(5878, "files a reader writes for a run", "sdk", "copy", [CHK_WRITE], ["DUP"], "Blocks refused here, written in forge-check; Data read from request vs catalog")
e(5879, "data entry of a request", "sdk", "copy", [CHK_DATA], ["DUP"], "same '<data>.<key>' split; missing key -> Null in both")
e(5880, "codes a reader's keep names", "sdk", "copy", [CHK_DATALIST], ["DUP"], "copy of forge-check data_list")
e(5881, "directory made for a call", "sdk", "local", [], [], "")
e(5882, "SDK note of a core note", "sdk", "owner", [SDK_NOTEKIND, CHK_SEV], ["DUP"], "core->sdk kind map lives here while sdk->core is a From in forge-sdk; severity core->sdk mapped inline here (156) and in forge-check code.rs:170")
# serve.rs
e(5883, "first file matching a segment-glob path", "servers", "owner", [ENV_GLOB, T+"launch.rs:141"], ["DUP"], "sorted read_dir+one-segment glob also in environments.rs way_read and launch::identities (Dialect::FILES there, Hidden::Matched here)")
e(5884, "first available launch candidate", "servers", "owner", [], [], "")
e(5885, "launch of a tool candidate", "servers", "owner", [], [], "")
e(5886, "native candidate file for this machine", "servers", "owner", [], [], "")
e(5887, "script candidate launch", "servers", "owner", [], [], "")
# served.rs
e(5888, "output a server gives for an operation", "servers", "owner", [RP_REL], ["SIZE", "DUP", "LIT"], "64 lines; repo path by normal()+strip_prefix = copy of relpath::relative_to (root not normalised here); ASK_LIMIT 60 s const")
e(5889, "command-line output of a formatting answer", "servers", "owner", [], [], "writes project files directly (format-files emulation)")
e(5890, "path with . and .. resolved", "paths-files", "copy", [RP_NORM], ["DUP"], "'../x' gives 'x' here, kept '../x' by normalize_lexically")
e(5891, "whether a path is under a folder", "paths-files", "copy", [STEPS_UNDER, PLACED_COVERS, T+"launch.rs:175"], ["DUP"], "same d.is_empty()||starts_with(d/) predicate in 6+ places")
e(5892, "files an operation lists", "servers", "owner", [], ["DR1", "ERR"], "`served.files` op name parsed at each ask; parse/run failure -> None silently")
e(5893, "command-line output of served diagnostics", "servers", "owner", [LSP_DIAG], ["DUP", "VIS"], "LSP diagnostic read inline: message first line only; ecosystems lsp::diagnostic joins lines with ' '")
e(5894, "placeholder of a served diagnostic", "servers", "local", [], [], "")
e(5895, "JSON template filled", "servers", "owner", [], [], "")
e(5896, "level word of an LSP diagnostic", "servers", "owner", [LSP_DIAG], ["DUP", "LIT"], "missing severity = 1 literal; ecosystems maps 2->Warning,3/4->Info itself")
# spec.rs
e(5897, "tool specs of a catalog", "packs-loading-model", "copy", ["crates/forge-packs/src/catalog.rs:84"], ["DUP"], "second by-id index of the Catalog's tools, each Tool cloned into an Arc")
e(5898, "tool specs of given tools", "packs-loading-model", "local", [], ["VIS"], "only from_catalog calls it")
e(5899, "tool by id", "packs-loading-model", "copy", ["crates/forge-packs/src/catalog.rs:84"], ["DUP"], "Catalog::tool answers the same")
e(5900, "every tool spec", "packs-loading-model", "copy", ["crates/forge-packs/src/catalog.rs:86"], ["DUP"], "Catalog::tools answers the same")
e(5901, "installer of an ecosystem's packages", "tool-resolution-provision", "owner", [], [], "")
# unit.rs
e(5902, "place of an environment for notes", "project-facts", "owner", [ACT_PLACE], ["DUP"], "activate.rs:56 renders an env's place as root only, no launch words")
e(5903, "environments a tool is looked for in", "project-facts", "owner", [], ["VIS"], "no caller outside forge-tools")
# versions.rs
e(5904, "identity of an executable", "state-cache", "copy", [T+"launch.rs:126", ENV_INPUTS], ["DUP"], "whole-second mtime (no nsec) unlike launch::identities; environments.rs formats it with {:?} into a key")
e(5905, "version cache of a home", "state-cache", "glue", [], ["NAME"], "also keeps environments' and providers' answers, not only versions")
e(5906, "version cache loaded", "state-cache", "owner", [], ["ERR"], "unreadable file -> empty (documented)")
e(5907, "key of a version answer", "state-cache", "local", [], [], "")
e(5908, "version kept for an identity", "state-cache", "copy", [T+"versions.rs:107"], ["DUP", "VIS"], "same body as answer() plus Version::parse")
e(5909, "version kept for an identity stored", "state-cache", "delegate", [T+"versions.rs:118"], ["VIS"], "")
e(5910, "answer kept under a key", "state-cache", "owner", [], [], "")
e(5911, "answer kept under a key stored", "state-cache", "owner", [], ["LIT"], "ENTRIES 200 const")
e(5912, "version cache written", "state-cache", "owner", [], ["ERR", "VIS"], "write errors ignored (documented)")
e(5913, "version in a text", "tool-resolution-provision", "owner", [], ["VIS"], "no caller outside forge-tools")

TYPES = [
 ("AuditStatus", "audit.rs", 27, "audit status of a rule in a unit", "tool-run", "owner", [], "forge-app builds variants itself (audit.rs:86,89,141,200)"),
 ("Expect", "audit.rs", 74, "expectation of an audit test", "tool-run", "owner", [], ""),
 ("TestRun", "audit.rs", 85, "audit test run read", "tool-run", "owner", [], ""),
 ("Expected", "audit.rs", 102, "what a rule expects of a tool", "tool-run", "owner", [], ""),
 ("Format", "format.rs", 22, "bytes formatted as the project's formatter", "tool-run", "owner", [], ""),
 ("Unformatted", "format.rs", 30, "no formatter", "tool-run", "owner", [], ""),
 ("Covering", "format.rs", 39, "active formatter covering paths", "tool-run", "owner", [], ""),
 ("Formatters", "format.rs", 51, "active formatters", "tool-run", "owner", [], ""),
 ("Launch", "launch.rs", 19, "launch of a tool for the agent's calls", "tool-resolution-provision", "owner", [], "identities: String flattened"),
 ("LaunchOp", "launch.rs", 34, "operation of a launch", "tool-resolution-provision", "owner", [], ""),
 ("Launches", "launch.rs", 156, "launches of a repository", "state-cache", "owner", [], ""),
 ("OpCall", "ops.rs", 30, "operation call", "tool-run", "owner", [], ""),
 ("Refusal", "ops.rs", 41, "refusal of an operation call", "tool-run", "owner", [], ""),
 ("OpInputs", "ops.rs", 117, "inputs of an operation run", "tool-run", "owner", [], "timeout doc says 'from the run's policy' but provided.rs passes a const"),
 ("Copies", "ops.rs", 144, "neutralised copies of a run", "tool-run", "owner", [], ""),
 ("UsageError", "ops.rs", 182, "usage error", "tool-run", "owner", [], ""),
 ("OpOutcome", "ops.rs", 202, "outcome of an operation run", "tool-run", "owner", [], ""),
 ("BoundOp", "ops.rs", 215, "bound operation call", "tool-run", "owner", [], ""),
 ("Codes", "ops.rs", 230, "codes a reader keeps", "tool-run", "copy", [CHK_CODES.replace(":311", ":301")], "identical enum in forge-check exec"),
 ("ToolOutput", "output.rs", 23, "cleaned output of a tool run", "tool-run", "owner", [], ""),
 ("LIMIT", "provided.rs", 17, "time limit of a provider", "tool-resolution-provision", "local", [], "bare 60 s, not policy (DR13)"),
 ("MARKER", "provision.rs", 39, "marker of a complete package install", "tool-resolution-provision", "owner", ["crates/forge-app/src/pack/install.rs:27"], "same literal as forge-app INSTALLED_MARKER"),
 ("Offline", "provision.rs", 56, "reason an invocation may not download", "tool-resolution-provision", "owner", [], ""),
 ("NetPolicy", "provision.rs", 66, "network policy", "tool-resolution-provision", "owner", [], ""),
 ("INSTALL_TIMEOUT", "provision.rs", 85, "time limit of an installer", "tool-resolution-provision", "local", [APP_INSTALL], "15 min here, 600 s in forge-app pack install; not policy"),
 ("InstallFailure", "provision.rs", 89, "remembered install failure", "tool-resolution-provision", "owner", [], ""),
 ("InstallState", "provision.rs", 98, "install state of a pin", "tool-resolution-provision", "owner", [], ""),
 ("ProvisionError", "provision.rs", 116, "provision error", "tool-resolution-provision", "owner", [], ""),
 ("ProvisionReport", "provision.rs", 277, "report of ensure_all", "tool-resolution-provision", "owner", [], ""),
 ("Provisioner", "provision.rs", 299, "provisioner", "tool-resolution-provision", "owner", [], ""),
 ("ProvisionWorld", "provision.rs", 314, "world parts of a provisioner", "tool-resolution-provision", "glue", [], ""),
 ("Progress", "provision.rs", 678, "progress of ensure_all", "tool-resolution-provision", "owner", [], ""),
 ("Provenance", "resolve.rs", 34, "provenance of a resolved executable", "tool-resolution-provision", "owner", [], ""),
 ("ResolvedTool", "resolve.rs", 51, "resolved tool", "tool-resolution-provision", "owner", [], "field personal_layer also holds Forge's own layer (NAME)"),
 ("Unavailable", "resolve.rs", 80, "reason a tool is unavailable", "tool-resolution-provision", "owner", [], ""),
 ("Resolution", "resolve.rs", 221, "resolution of a tool", "tool-resolution-provision", "owner", [], ""),
 ("VERSION_TIMEOUT", "resolve.rs", 224, "time limit of a version question", "tool-resolution-provision", "local", [], "bare 30 s, not policy"),
 ("Found", "resolve.rs", 227, "executable a source yielded", "tool-resolution-provision", "local", [], ""),
 ("Search", "resolve.rs", 243, "what the sources gave", "tool-resolution-provision", "local", [], ""),
 ("ToolResolver", "resolve.rs", 264, "tool resolver", "tool-resolution-provision", "owner", [], ""),
 ("ResolverParts", "resolve.rs", 275, "parts of a resolver", "tool-resolution-provision", "glue", [], ""),
 ("ToolTable", "resolve.rs", 655, "table of resolutions", "tool-resolution-provision", "owner", [], ""),
 ("SearchPath", "runner.rs", 19, "search path of executables", "tool-run", "owner", [ENV_FIND], "Env::path_dirs is the inherited half"),
 ("RunFailure", "runner.rs", 51, "run that gave no output", "tool-run", "owner", [], ""),
 ("ToolRunner", "runner.rs", 92, "tool runner", "tool-run", "owner", [], ""),
 ("PackTools", "sdk.rs", 25, "SDK tool port", "sdk", "owner", [], ""),
 ("Launchable", "serve.rs", 18, "available launch candidate", "servers", "owner", [], ""),
 ("LaunchContext", "serve.rs", 38, "context of choosing a candidate", "servers", "glue", [], ""),
 ("NoLaunch", "serve.rs", 57, "reason no candidate is available", "servers", "owner", [], ""),
 ("ASK_LIMIT", "served.rs", 19, "time limit of a served ask", "servers", "local", ["crates/forge-app/src/environments.rs:29"], "bare 60 s, not policy"),
 ("Values", "served.rs", 222, "placeholders of a served diagnostic", "servers", "local", [], ""),
 ("ToolSpecs", "spec.rs", 13, "tools by id", "packs-loading-model", "copy", ["crates/forge-packs/src/catalog.rs:26"], "second index of Catalog.tools"),
 ("EnvironmentRecord", "unit.rs", 16, "environment of a unit", "project-facts", "owner", [], ""),
 ("UnitView", "unit.rs", 48, "unit as resolution sees it", "project-facts", "owner", [], ""),
 ("FILE", "versions.rs", 18, "file of the version cache", "state-cache", "local", [], ""),
 ("Identity", "versions.rs", 22, "identity of an executable", "state-cache", "owner", [], ""),
 ("Entry", "versions.rs", 43, "entry of the version cache", "state-cache", "local", [], "field `version` holds any kept answer text"),
 ("Stored", "versions.rs", 51, "stored version cache", "state-cache", "local", [], ""),
 ("ENTRIES", "versions.rs", 57, "entries the version cache keeps", "state-cache", "local", [], "bare 200"),
 ("VersionCache", "versions.rs", 61, "cross-run answer cache", "state-cache", "owner", [], "NAME: keeps env asks/probes and provided values too"),
 ("HasDialect", "config/dialect.rs", 16, "implementation of a dialect kind", "documents-config", "owner", [], ""),
 ("ListForm", "config/dialect.rs", 34, "include list form", "documents-config", "owner", [], "model keeps a bool"),
 ("DialectError", "config/dialect.rs", 50, "dialect error", "documents-config", "owner", [], ""),
 ("IncludeAt", "config/dialect.rs", 64, "where an include goes", "documents-config", "owner", [], "key Option for meaning (None = module import), DR4"),
 ("IncludeEdit", "config/dialect.rs", 77, "edit of a config for an include", "documents-config", "owner", [], ""),
 ("Removal", "config/dialect.rs", 90, "removal of an include", "documents-config", "owner", [], ""),
 ("Dialect", "config/dialect.rs", 102, "config format read and edited", "documents-config", "owner", [], ""),
 ("Taking", "config/dialect.rs", 145, "include removal input", "documents-config", "local", [], ""),
 ("TomlDialect", "config/dialect.rs", 201, "TOML dialect", "documents-config", "owner", [], ""),
 ("JsonDialect", "config/dialect.rs", 331, "JSON dialect", "documents-config", "owner", [], ""),
 ("YamlDialect", "config/dialect.rs", 428, "YAML dialect", "documents-config", "owner", [], ""),
 ("EslintFlatDialect", "config/dialect.rs", 504, "ESLint flat config dialect", "documents-config", "owner", [], "tool-named Rust code (INV4)"),
 ("SPREAD", "config/dialect.rs", 741, "spread line the ESLint dialect adds", "documents-config", "copy", [T+"config/dialect.rs:578", T+"config/dialect.rs:637"], "literal also inlined in include and remove_include"),
 ("FORGE_LAYERS", "config/mod.rs", 19, "Forge's layers directory", "documents-config", "owner", [], ""),
 ("PERSONAL_LAYERS", "config/mod.rs", 21, "personal layers directory", "documents-config", "owner", [], ""),
 ("FoundConfig", "config/mod.rs", 25, "config location found", "documents-config", "owner", [], "before: bool for meaning (DR4)"),
 ("LayerEntry", "config/mod.rs", 216, "enforcement as Forge's layer receives it", "documents-config", "owner", [], ""),
 ("ConfigWrite", "config/mod.rs", 227, "config write apply should make", "documents-config", "owner", [], ""),
 ("RenderError", "config/mod.rs", 236, "config render error", "documents-config", "owner", [], ""),
 ("Put", "config/mod.rs", 295, "what a pointer does at its end", "documents-config", "local", [], ""),
 ("CodePlace", "config/mod.rs", 362, "config place of a code", "documents-config", "local", [], ""),
 ("Grouped", "read/diagnostics.rs", 63, "line to the grouped forms", "tool-run", "local", [], ""),
 ("Item", "read/json.rs", 13, "JSON report item", "tool-run", "owner", [], ""),
 ("Reading", "read/json.rs", 112, "JSON field reading context", "tool-run", "local", [], ""),
 ("Fields", "read/lines.rs", 77, "fields of a hit", "tool-run", "local", [], ""),
 ("ItemRead", "read/lines.rs", 80, "one read of a text", "tool-run", "local", [], ""),
 ("Once", "read/mod.rs", 30, "who reports a finding", "tool-run", "owner", [], ""),
 ("Hit", "read/mod.rs", 87, "finding read from a tool", "tool-run", "owner", [], ""),
 ("ReadOutcome", "read/mod.rs", 159, "what a reader gave", "tool-run", "owner", [], ""),
 ("ReadContext", "read/mod.rs", 168, "what reading a run needs", "tool-run", "owner", [], ""),
]

rows = list(csv.DictReader(open(TSV), delimiter="\t"))
ids = [int(r["id"]) for r in rows]
missing = [i for i in ids if i not in E]
extra = [i for i in E if i not in ids]
if missing or extra:
    print("missing", missing, "extra", extra); sys.exit(1)
with open(OUT, "w") as f:
    for r in rows:
        i = int(r["id"]); d = E[i]
        assert len(d["note"]) <= 200, (i, len(d["note"]))
        f.write(json.dumps({"id": i, "label": r["label"], "file": r["file"], "line": int(r["line"]), **d}) + "\n")
    for (name, file, line, concept, fam, kind, same, note) in TYPES:
        assert len(note) <= 200
        f.write(json.dumps({"type": name, "file": T + file, "line": line, "concept": concept, "family": fam, "kind": kind, "same_as": same, "note": note}) + "\n")
print("ok", len(rows), len(TYPES))
