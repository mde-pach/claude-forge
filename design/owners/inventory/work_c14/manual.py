import json
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv/work_c14'
C='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close'
g=json.load(open(S+'/gen_out.json'))
F=g['findings']
def f(code,family,concept,at,others,what,evidence,sev,inp=''):
    F.append({'code':code,'family':family,'concept':concept,'at':at,'others':others,'what':what,'evidence':evidence,'severity':sev,'input':inp,'verdict':'confirmed','gap':'G14'})
f('INV1','packs-loading-model','wire form of a pack file kind','crates/forge-packs/src/wire/tool.rs:10',
 ['crates/forge-packs/src/model/setup.rs:1','crates/forge-packs/src/model/tool_reader.rs:1','crates/forge-packs/src/model/tool_version.rs:1','crates/forge-packs/src/model/values.rs:13','crates/forge-packs/src/model/mod.rs:1','crates/forge-packs/src/wire/ecosystem.rs:5','crates/forge-packs/src/wire/rule.rs:11'],
 'Two wire->model patterns coexist in forge-packs. 47 type names are declared in wire/ and converted to a model type of the same name, but 233 derive lines in 23 model files (of about 327 top-level pub model types) give the model type Deserialize + JsonSchema, and wire/ structs embed those model types as fields (tool Audit, Config, Diagnostics, ProvisionFile, Reader, Serve, VersionRead; ecosystem Environment, Installed, Way, Install; rule PatternMode, Severity, keys types, FilesCheck; policy Decision, Os, CommandMatcher ...). So the public Catalog model is, for most file sections, the serde wire shape itself, and it leaves the crate (INV1: wire types exist only inside forge-packs; DR1: wire -> domain once). model/values.rs re-exports the wire marker publicly (forge_packs::model::values::True), and model/mod.rs still says the model is what the loader produces from the wire types. Nothing decides which pattern a new section uses.',
 'wire/tool.rs:10-16 `use crate::model::tool_audit::Audit; ... use crate::model::tool_serve::Serve;`; model/setup.rs:1 `the same types are the file\'s schema and the model`; model/values.rs:13 `pub use crate::wire::True;`; model/mod.rs:1 `The domain: what the loader produces from the wire types, once`','drift')
f('DUP','packs-loading-model','how a tool\'s failure reads','crates/forge-packs/src/wire/tool.rs:159',['crates/forge-packs/src/model/support.rs:393'],
 'wire::tool::Errors and model::support::Errors are the same struct field for field (stream: Stream, lines: Option<Pattern>); the wire one already uses the model\'s Stream and Pattern, so the model adds nothing and the conversion is a copy (the opposite choice from the 233 model types that are their own wire form).',
 'wire/tool.rs:159-162 `pub(crate) struct Errors { pub(crate) stream: crate::model::support::Stream, pub(crate) lines: Option<crate::model::values::Pattern>, }`; model/support.rs:393 `pub struct Errors { pub stream: Stream, pub lines: Option<Pattern>, }`','smell')
f('DUP','packs-loading-model','one value or a list of them','crates/forge-sdk/src/types.rs:20',['crates/forge-packs/src/wire/mod.rs:38'],
 'forge-sdk types::OneOrMany<T> and forge-packs wire::OneOrMany<T> are the same untagged enum (One(T) | Many(Vec<T>)); forge-sdk depends on forge-packs but cannot reuse the crate-private wire one, and nothing keeps their serde behaviour in step (the wire one is also copied as three one_or_many deserializers, prior DUP wire/mod.rs:54).',
 'sdk types.rs:20-26 `#[serde(untagged)] pub enum OneOrMany<T> { One(T), Many(Vec<T>), }`; wire/mod.rs:38-42 `#[serde(untagged)] pub(crate) enum OneOrMany<T> { One(T), Many(Vec<T>), }`','drift')
f('NAME','packs-loading-model','homonym types inside forge-packs','crates/forge-packs/src/wire/mod.rs:220',
 ['crates/forge-packs/src/model/tool_reader.rs:531','crates/forge-packs/src/source.rs:26','crates/forge-packs/src/model/files.rs:138','crates/forge-packs/src/model/command.rs:583','crates/forge-packs/src/model/data.rs:119','crates/forge-packs/src/model/code.rs:52','crates/forge-packs/src/model/guard.rs:287','crates/forge-packs/src/model/tool_provision.rs:94','crates/forge-packs/src/model/grep.rs:114','crates/forge-packs/src/wire/catalogue.rs:49','crates/forge-packs/src/wire/rule.rs:293'],
 'Homonyms inside forge-packs not covered by the earlier model-type-names finding (environment.rs:12): Reader (wire file reader vs a tool\'s read.<op>, both used in load/support/tool.rs), Content (a file\'s bytes vs a content test), Shell (command-model shell section vs a hook-manager block kind), Kind (wire file kind vs code-kind trait vs counted behaviour kind), Installs (installer pin installs vs grep installs), Case (catalogue test case vs rule test case).',
 'load/support/tool.rs:81 `crate::wire::Reader::yaml(...)` and :300 `mut r: crate::model::tool_reader::Reader`; source.rs:26 `pub enum Content` / model/files.rs:138 `pub struct Content`; model/code.rs:52 `pub trait Kind` / model/guard.rs:287 `pub struct Kind`','smell')
f('NAME','hooks-session','homonym types inside forge-app','crates/forge-app/src/port.rs:75',['crates/forge-app/src/hook/event.rs:249','crates/forge-app/src/catalogue.rs:132','crates/forge-app/src/environments.rs:49','crates/forge-app/src/check.rs:320','crates/forge-app/src/pack/test.rs:107'],
 'forge-app homonyms not yet flagged: Prompt (port trait for the person at the terminal vs the UserPromptSubmit text), Read (file-reading closure alias vs what finding environments read), Tally (one rule\'s findings in the full report vs pack-test cases reported).',
 'port.rs:75 `pub trait Prompt: Sync {`; hook/event.rs:249 `pub(crate) enum Prompt {`; catalogue.rs:132 `pub(crate) type Read<\'a> = &\'a dyn Fn(&str) -> Option<String>;`; environments.rs:49 `pub(crate) struct Read {`; check.rs:320 `struct Tally<\'r> {`; pack/test.rs:107 `struct Tally {`','smell')
f('NAME','git-change-turn','added lines of a change','crates/forge-check/src/change.rs:105',['crates/forge-check/src/exec/files/sets.rs:108'],
 'forge-check has a pub alias Lines = LineRange (added lines) and a pub(super) struct Lines (what counts as a change of a file, with comment prefixes); the alias adds no type, only a second name for LineRange.',
 'change.rs:105 `pub type Lines = LineRange;`; exec/files/sets.rs:108 `pub(super) struct Lines<\'a> {`','smell')
f('NAME','servers','what happened to a server','crates/forge-services/src/lifecycle.rs:48',['crates/forge-services/src/mcp/proxy.rs:37'],
 'forge-services has lifecycle::Event (the supervisor\'s events) and a private mcp proxy Event (lines both ways and server exit) in the same crate; the proxy feeds the supervisor, so both names meet in proxy.rs.',
 'lifecycle.rs:48 `pub enum Event {`; mcp/proxy.rs:37 `enum Event {`','smell')
f('NAME','ecosystems','one question\'s metavariable span','crates/forge-ecosystems/src/type_server.rs:17',['crates/forge-ecosystems/src/typescript/tsscan/mod.rs:72'],
 'Two tuple aliases named Item in forge-ecosystems with different shapes (match index, metavariable, start, end) vs (offset, byte); tuples with positional meaning behind a generic name.',
 'type_server.rs:17 `pub(crate) type Item = (usize, String, usize, usize);`; tsscan/mod.rs:72 `type Item = (usize, u8);`','smell')
# module naming
f('NAME','extensions','what the extensions share','crates/forge-extensions/src/support/mod.rs:1',['crates/forge-extensions/src/support/text.rs:1','crates/forge-extensions/src/support/tools.rs:1'],
 'forge-extensions support/ is a util-style module tree: mod.rs holds the request views (Call, Setup), the crate error ExtError and its rendering; text.rs is "small text helpers" (relpath re-exports, whole-word matching, 1-based line numbers, an "a, b and c" joiner, each duplicated elsewhere per prior DUPs); tools.rs runs declared tools. The module name names no concept.',
 'support/mod.rs:1 `//! What the extensions share: one call\'s view of its request ([`Call`], [`Setup`]), the crate\'s failures ([`ExtError`]) ... and small text helpers ([`text`])`; support/text.rs:1 `//! Small text helpers: repository paths, whole-word matches.`','smell')
f('NAME','packs-loading-model','what items stand on','crates/forge-packs/src/model/support.rs:1',['crates/forge-packs/src/load/support.rs:1','crates/forge-packs/src/model/support.rs:414','crates/forge-packs/src/model/tool_reader.rs:1'],
 'model/support.rs (585 lines) mixes four concepts under `support`: file roles, tools (Tool and its parts Codes, Versions, Errors, Usage, Served, Substitute, Need, Preferred ...), command models and pack data; the tool concept is split between it and model/tool_*.rs. load/support.rs repeats the grouping on the loader side (roles, tools, command models).',
 'model/support.rs:1 `//! What items stand on: file roles (spec 03), tools (spec 06), command models (spec 06, read by the guard), and pack data (spec 02).`; load/support.rs:1 `//! Roles (spec 03), tools and command models (spec 06).`','smell')
f('NAME','packs-loading-model','small validated values','crates/forge-packs/src/model/values.rs:1',['crates/forge-packs/src/model/values.rs:13','crates/forge-packs/src/model/values.rs:259'],
 'model/values.rs is a grab-bag ("small validated values shared by every item kind"): regexes, glob lists, file patterns, places, templates, anchors and a KeyPath that shadows forge-core\'s, plus a public re-export of the wire marker True.',
 'values.rs:1 `//! Small validated values shared by every item kind: regular expressions, glob lists, file patterns with roles, places, templates.`; :13 `pub use crate::wire::True;`','smell')
f('SIZE','packs-loading-model','packs and the items they hold','crates/forge-packs/src/model/items.rs:1',[],
 'model/items.rs is 1189 lines with 55 pub types: packs, norms, tool_off, rules and every enforcement wrapper, actions, fixes, rule tests, policies, guards, sandbox entries, capabilities, catalogues and setups, while grep, keys, files and guard matchers have modules of their own.',
 'items.rs:1 `//! Packs and the items they hold that the plan decides: rules, policies, capabilities, setups (spec 02, 04, 05).`','smell')
f('NAME','servers','modules of the type service','crates/forge-sdk/src/types.rs:1',['crates/forge-app/src/types.rs:1','crates/forge-app/src/hook/runtime/types.rs:1','crates/forge-check/src/types.rs:1','crates/forge-ecosystems/src/python/types.rs:1','crates/forge-ecosystems/src/typescript/types.rs:1','crates/forge-services/src/types/mod.rs:1'],
 'Seven modules in five crates are named `types` for the type service; in Rust `types` reads as "type definitions" (forge-sdk/src/types.rs is the type-service contract, not the SDK\'s types, while the SDK\'s request types live in action.rs).',
 'sdk/types.rs:1 `//! The contract of a `type-service` ...`; check/types.rs:1 `//! Whether a run has types, and their answers ...`','smell')
f('NAME','test-harness','what Forge leaves on disk','crates/forge-tests/src/files.rs:94',['crates/forge-tests/src/files.rs:1'],
 'forge-tests files.rs holds disk snapshots and hashes and also wait_until, a generic poll of any condition unrelated to files.',
 'files.rs:94 `pub fn wait_until(secs: u64, f: impl FnMut() -> bool) -> bool {`','smell')
for x in F: x['at']=x['at'].replace('//','/')
with open(C+'/c14-modules.items.jsonl','w') as o:
    for it in g['items']: o.write(json.dumps(it,ensure_ascii=False)+'\n')
with open(C+'/c14-modules.findings.jsonl','w') as o:
    for it in F: o.write(json.dumps(it,ensure_ascii=False)+'\n')
with open(C+'/c14-modules.rows.jsonl','w') as o:
    for it in g['rows']: o.write(json.dumps(it,ensure_ascii=False)+'\n')
print(len(g['items']),len(F),len(g['rows']))
