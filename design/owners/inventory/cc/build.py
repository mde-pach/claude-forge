import json
F=[]
def f(code,family,concept,at,others,what,evidence,severity,input_=""):
    F.append({"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"input":input_,"verdict":"confirmed","gap":"G1"})

f("DUP","tool-run","a tool operation run and read for a rule",
 "crates/forge-tools/src/sdk.rs:73",["crates/forge-check/src/exec/action/once.rs:36","crates/forge-check/src/exec/action/tool.rs:21","crates/forge-check/src/exec/action/tool.rs:223","crates/forge-check/src/exec/action.rs:204"],
 "The pack-code tool port (PackTools::run) re-implements the run of a bound operation with its reader that forge-check's tool_op/One::run owns: OpInputs, work dir, placeholders, reader writes, copies, report file, read::read, keep filter, bound.keeps. The two answer differently: the port gives no {dir} and no {state_dir} placeholder, sets {report} only when the reader has a report file, refuses `writes: blocks`, has no timeout, applies no `once` filter, never canonicalises a hit's code to the tool version's spelling and never drops unresolved-import findings of declared dependencies (06.82).",
 "sdk.rs: `let mut placeholders = BTreeMap::from([(\"scratch\".to_owned(), work.display().to_string())]);` ... `timeout: None,` vs tool.rs: `(\"scratch\"..), (\"dir\"..), (\"report\"..)` and once.rs `timeout: Some(self.timeout.min(...))`",
 "defect","a reader whose operation words name {dir} (or a type checker whose `unresolved` diagnostics a declared dependency explains) called from an extension through Call::read_tool: the engine run fills {dir} and drops the machine's findings; the pack-code port passes the literal `{dir}` and returns the findings; and a hung tool never times out under the port")
f("DUP","packs-loading-model","the unit request pack code receives",
 "crates/forge-app/src/pipeline.rs:343",["crates/forge-check/src/exec/action/code.rs:148","crates/forge-check/src/run/unit_data.rs:49","crates/forge-app/src/wiring.rs:36"],
 "UnitRequest is built twice: for a setup extension (pipeline.rs) and for a function/extension action (code.rs). The setup copy gives role files repository-relative (facts.role_files_in) where the SDK contract and the action copy give them unit-relative (unit.relative), and gives an empty `tools` map although the code entry declares tools, so UnitRequest::tool fails Undeclared. The dependencies map and declared data are also built twice with the same closure.",
 "pipeline.rs: `let files: Vec<String> = facts.role_files_in(role, id).map(str::to_owned).collect();` ... `tools: BTreeMap::new(),` vs code.rs: `unit.roles.get(r).map(|fs| (r.clone(), fs.iter().map(|f| unit.relative(f)).collect()))`",
 "defect","a setup extension of unit `web` declaring role `sources` with file web/src/a.ts: the setup request lists `web/src/a.ts`, an action request of the same unit lists `src/a.ts`; a setup code entry declaring tool `ruff` gets SdkError::Undeclared from req.tool(\"ruff\")")
f("DUP","guard-commands","what a command does by its model",
 "crates/forge-packs/src/model/command.rs:523",["crates/forge-guard/src/line/call.rs:87","crates/forge-app/src/hook/runtime/mod.rs:242"],
 "Command::does_with (used by the hook's only_reads, 09.42/09.43) matches the subcommand at the very first argument and falls back to the command's own `does`; forge-guard's Call::at/does (the owner, 04.102-04.107) first skips the options before the subcommand (moving the directory for `dir` options) and honours `alone`. So the hook judges a read-only command as changing the paths it names.",
 "command.rs: `match self.subcommand(args) { Some((i, _)) => self.subcommands[i].does, None => self.does }` vs call.rs: `for arg in args::tokens(words, at + 1, &model.options) { let Arg::Opt(o) = arg else { break }; ... }`",
 "defect","`git -C sub diff forge.lock` (git.yaml: dir [-C], diff does: read): forge-guard reads it as a read; only_reads gets does_with([\"-C\",\"sub\",\"diff\",...]) = git's own `does` (none), so touched() marks `forge.lock` Touch::Changes and the internals refusal fires on a read")
f("DUP","cli-composition","the catalog, config and facts of the repository a command runs in",
 "crates/forge-app/src/hook/runtime/planning.rs:71",["crates/forge-app/src/project.rs:108","crates/forge-app/src/project.rs:158","crates/forge-app/src/project.rs:209","crates/forge-cli/src/internal.rs:44"],
 "Loading the catalog (Inputs::with_project/bundled_only, trusting_bundled, Catalog::load), reading forge.yaml and the personal file, and gathering ProjectFacts from git's listing with the memory file are written in project.rs (CLI), again in the hook's Planning, and a third catalog load in forge-cli (which owns no logic). The error renderings differ.",
 "planning.rs: `HookError::Packs(issues.errors().take(3).map(ToString::to_string).collect::<Vec<_>>().join(\"; \"))` vs project.rs: `AppError::Packs(issues.into_vec())` vs internal.rs: `issues.into_vec().iter().map(ToString::to_string).collect::<Vec<_>>().join(\"\\n\")`",
 "drift","a project whose .forge/ packs have 5 load errors: `forge check` lists all 5, the hook names the first 3; internal.rs also falls back to bundled packs when repository() fails for any reason, not only outside a repository")
f("DUP","tool-resolution-provision","installed version of a package from its installed manifest",
 "crates/forge-app/src/servers.rs:365",["crates/forge-app/src/wiring.rs:113"],
 "Two readers of an ecosystem's `installed` manifest version: servers.rs coerces it (Version::coerce), wiring.rs parses it strictly (Version::parse).",
 "servers.rs: `installed.version(&t, name)).and_then(|v| Version::coerce(&v))` vs wiring.rs: `return Version::parse(&v).ok();`",
 "defect","an installed package.json with version `1.0.0-beta.1`: servers.rs gives 1.0.0 (pre-release dropped), wiring.rs 1.0.0-beta.1; a version `2.0` or `2024.1`: servers.rs 2.0.0, wiring.rs None (tool version unknown)")
f("DUP","servers","LSP diagnostic read as a diagnostic",
 "crates/forge-tools/src/served.rs:172",["crates/forge-ecosystems/src/lsp.rs:316"],
 "An LSP diagnostic's line, column, code and message are read twice: served.rs (served operations) and forge-ecosystems lsp.rs (type service). They differ on a multi-line message.",
 "served.rs: `d[\"message\"].as_str().unwrap_or_default().lines().next()` vs lsp.rs: `.unwrap_or(\"\").split('\\n').collect::<Vec<_>>().join(\" \")`",
 "drift","a diagnostic message `\"x\" is not defined\\nDid you mean y?`: the served path keeps the first line, the type-service path joins both lines with a space")
f("DUP","servers","a JSON value as a list",
 "crates/forge-ecosystems/src/lsp.rs:307",["crates/forge-sdk/src/lsp.rs:356"],
 "forge-ecosystems `as_array` is the same function as forge-sdk `list` (null: none; one value: itself), although forge-ecosystems already re-uses forge_sdk::lsp::language_id.",
 "both: `match v { Value::Array(a) => a.clone(), Value::Null => Vec::new(), other => vec![other.clone()] }`","drift")
f("DUP","servers","byte offset of an LSP position",
 "crates/forge-ecosystems/src/lsp.rs:213",["crates/forge-sdk/src/lsp.rs:250"],
 "index_of (ecosystems) and the `offset` closure of edited (sdk) both turn an LSP line/UTF-16 character position into a byte offset of a text, clamped to the line and to the text's end; they agree today.",
 "lsp.rs: `col += c.len_utf16();` vs sdk lsp.rs: `units = units.saturating_sub(c.len_utf16()); at += c.len_utf8();`","drift")
f("DUP","servers","JSON template filled with placeholder values",
 "crates/forge-tools/src/served.rs:247",["crates/forge-services/src/types/config.rs:200","crates/forge-services/src/types/config.rs:230","crates/forge-core/src/template.rs:1"],
 "Two recursive JSON-template fillers with their own lone-placeholder parser beside forge-core::template (which says it is the one reading of every {name}). Their lone-placeholder test accepts names template::parts refuses (empty, with whitespace).",
 "served.rs: `s.strip_prefix('{').and_then(|r| r.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))` = config.rs lone_placeholder",
 "drift","a configuration list item `\"{}\"`: config.rs treats it as the placeholder named \"\" and drops the item; as a plain string template::render keeps `{}`")
f("DUP","notes-text-output","{name} template filled",
 "crates/forge-app/src/servers.rs:405",["crates/forge-app/src/servers.rs:435","crates/forge-core/src/template.rs:1"],
 "mcp_entry and project_files fill `{runtime}`, `{package}`, `{version}`, `{tool}` and `{name}` with str::replace instead of forge_core::template (one pass, `{{…}}` literal).",
 "servers.rs: `let fill = |w: &str| vars.iter().fold(w.to_owned(), |t, (k, v)| t.replace(&format!(\"{{{k}}}\"), v));`",
 "drift","a `without_forge` word `{{tool}}` (a Go-template action): template::render keeps it, the fold makes it `{ruff}`; a value containing `{version}` is filled again")
f("DUP","notes-text-output","shell quoting of a word",
 "crates/forge-app/src/servers.rs:441",["crates/forge-core/src/shell.rs:4","crates/forge-app/src/exec.rs:93","crates/forge-app/src/activate.rs:171"],
 "servers.rs shell_word copies forge_core::shell::quote with a different safe set; exec.rs and activate.rs always single-quote.",
 "servers.rs: `matches!(c, '-' | '_' | '.' | '/' | '=' | ':' | ',' | '+' | '@')` vs shell.rs: `\"@%+=:,./_-\".contains(c)`",
 "drift","the word `50%`: shell::quote leaves it bare, shell_word writes `'50%'`")
f("DUP","notes-text-output","command line shown from a unit's directory",
 "crates/forge-check/src/exec/action.rs:215",["crates/forge-app/src/apply/round.rs:135"],
 "The command line as the person runs it from a unit is written twice in two forms, and forge-check's does not quote the unit directory.",
 "action.rs: `format!(\"(cd {unit} && {line})\")` vs round.rs: `format!(\"{tool} {op} (in {unit})\")`",
 "defect","a unit at `my app`: the report shows `(cd my app && ruff check .)`, which run as shown fails (cd gets two words); apply shows `ruff check (in my app)`")
f("DUP","paths-files","path normalised lexically and made repository-relative",
 "crates/forge-tools/src/served.rs:138",["crates/forge-core/src/relpath.rs:50","crates/forge-core/src/relpath.rs:7","crates/forge-tools/src/served.rs:35"],
 "served.rs `normal` and the `in_repo` closure copy relpath::normalize_lexically and relpath::relative_to. They agree on absolute input; on a relative one `normal` drops a leading `..` (pop on empty) where normalize_lexically keeps it, and in_repo is lossy on non-UTF-8 where relative_to is None.",
 "served.rs: `std::path::Component::ParentDir => { out.pop(); }` vs relpath.rs: `_ => out.push(c),`","drift","`../x`: normal gives `x`, normalize_lexically `../x`")
f("DUP","paths-files","directory and each directory above it",
 "crates/forge-app/src/servers.rs:335",["crates/forge-core/src/relpath.rs:74","crates/forge-app/src/environments.rs:272","crates/forge-tools/src/config/mod.rs:45"],
 "ProjectServers::up, Finder::up (PathBuf form) and forge-tools config `parent` loop each re-derive forge_core::relpath::ancestors (dir, then each above, the root last).",
 "servers.rs: `std::iter::successors(Some(dir), |d| d.rsplit_once('/').map(|(head, _)| head))` + `out.push(String::new())`","drift")
f("DUP","paths-files","path joined under a directory",
 "crates/forge-tools/src/config/mod.rs:37",["crates/forge-core/src/relpath.rs:84","crates/forge-apply/src/setup/mod.rs:103","crates/forge-app/src/pipeline.rs:291"],
 "Four joins of a relative path under a repository directory; only relpath::join drops `.` and empty segments.",
 "setup/mod.rs: `if dir.is_empty() { rel.to_owned() } else { format!(\"{dir}/{rel}\") }` vs relpath.rs: `.filter(|s| !s.is_empty() && *s != \".\")`",
 "drift","dir `a`, name `./x.toml`: relpath::join gives `a/x.toml`, the others `a/./x.toml`; dir `a`, name ``: setup join gives `a/`")
f("DUP","paths-files","directory part of a repository path",
 "crates/forge-check/src/catalogue.rs:67",["crates/forge-core/src/relpath.rs:69"],
 "forge-check's pub dir_of copies relpath::dir_of without its trailing-slash rule.",
 "catalogue.rs: `path.rsplit_once('/').map_or(\"\", |(d, _)| d)` vs relpath.rs: `path.trim_end_matches('/').rsplit_once('/')...`",
 "drift","`a/b/`: relpath::dir_of gives `a`, catalogue::dir_of `a/b`")
f("DUP","paths-files","last component of a /-separated path",
 "crates/forge-check/src/exec/files/sets.rs:17",["crates/forge-guard/src/line/mod.rs:250"],
 "name_of (forge-check) and basename (forge-guard) answer the same question with the same result.",
 "sets.rs: `p.rsplit_once('/').map_or(p, |(_, n)| n)` vs mod.rs: `s.rsplit('/').next().unwrap_or(s)`","smell")
f("DUP","paths-files","file under one of some directories",
 "crates/forge-tools/src/served.rs:153",["crates/forge-extensions/src/python/condor.rs:212","crates/forge-extensions/src/support/mod.rs:191","crates/forge-app/src/hook/cache.rs:50","crates/forge-check/src/exec/mod.rs:293","crates/forge-tools/src/launch.rs:175"],
 "`d.is_empty() || f.starts_with(&format!(\"{d}/\"))` is written inline at each site with no owner; the extension copies give an empty directory no meaning.",
 "condor.rs: `skip.iter().any(|d| f.starts_with(&format!(\"{d}/\")))` vs served.rs: `d.is_empty() || file.starts_with(&format!(\"{d}/\"))`",
 "drift","directory `\"\"` (the root): served/cache/exec take every file as under it, condor/support take none")
f("DUP","paths-files","the project's Forge directory",
 "crates/forge-apply/src/write.rs:114",["crates/forge-model/src/files.rs:15","crates/forge-packs/src/source.rs:86","crates/forge-tools/src/config/mod.rs:19","crates/forge-app/src/project.rs:24","crates/forge-app/src/project.rs:110","crates/forge-app/src/pack/mod.rs:35","crates/forge-app/src/hook/runtime/planning.rs:74","crates/forge-app/src/hook/cache.rs:372","crates/forge-extensions/src/python/condor.rs:286"],
 "`.forge` is spelled in 7 crates (FORGE_DIR, NEVER_SOURCES, FORGE_LAYERS, PERSONAL_LAYERS, PERSONAL_FILE, inline joins); forge-core, which owns the state paths, has no constant for it.",
 "write.rs: `const FORGE_DIR: &str = \".forge\";` files.rs: `const NEVER_SOURCES: [&str; 3] = [\".forge\", \".git\", \".claude\"];` config/mod.rs: `pub const FORGE_LAYERS: &str = \".forge/tools\";`","drift")
f("DUP","paths-files","paths that are never the project's own",
 "crates/forge-model/src/files.rs:19",["crates/forge-app/src/hook/snapshot.rs:19","crates/forge-extensions/src/python/condor.rs:282"],
 "is_forges_own (03.52) excludes `.forge/`, `.git/`, `.claude/` at any depth; the turn snapshot's left_out excludes only top-level `.git/` and `.claude/worktrees/`, and condor's excludes `.git`, `.claude/worktrees`, `.forge` at the unit and one level below.",
 "files.rs: `path.split('/').rev().skip(1).any(|dir| NEVER_SOURCES.contains(&dir))` vs snapshot.rs: `path.starts_with(\".git/\") || path.starts_with(\".claude/worktrees/\")`",
 "drift","`.claude/hooks/run.py` or `sub/.forge/x`: never a source for the model, but in the turn snapshot and scanned by condor")
f("DUP","servers","a message written in a framing",
 "crates/forge-services/src/child.rs:69",["crates/forge-services/src/rpc.rs:55","crates/forge-services/src/rpc.rs:63"],
 "Input::send writes Content-Length frames and JSON lines itself beside rpc::write_frame/write_line in the same crate.",
 "child.rs: `Framing::Frame => write!(w, \"Content-Length: {}\\r\\n\\r\\n{body}\", body.len())` vs rpc.rs: `write!(w, \"Content-Length: {}\\r\\n\\r\\n\", body.len())?;`","drift")
f("DUP","servers","JSON-RPC result message",
 "crates/forge-services/src/types/service/relay.rs:112",["crates/forge-services/src/types/service/relay.rs:84","crates/forge-services/src/types/service/relay.rs:140","crates/forge-sdk/src/types.rs:513","crates/forge-sdk/src/types.rs:495"],
 "The JSON-RPC answer `{jsonrpc, id, result}` is built inline four times while its error form has one helper (JsonRpc::error).",
 "relay.rs: `json!({\"jsonrpc\": \"2.0\", \"id\": id, \"result\": result})`","smell")
f("DUP","servers","one JSON-line request and its answer on a server socket",
 "crates/forge-services/src/types/client.rs:278",["crates/forge-services/src/socket.rs:111","crates/forge-services/src/socket.rs:140"],
 "call_while and opened repeat connect, write one line, read one line; relay() writes the request and reads the answer a third time, with no read timeout.",
 "client.rs: `let stream = UnixStream::connect(&client.socket)...; from_service.read_line(&mut line)` vs socket.rs: `let _ = stream.set_read_timeout(Some(wait));`",
 "drift","a service that accepts the connection and never answers: opened() returns CallError::Timeout after `wait`; `forge serve lsp` blocks forever")
f("DUP","state-cache","exclusive lock on a file",
 "crates/forge-app/src/hook/store.rs:182",["crates/forge-services/src/lock.rs:19","crates/forge-tools/src/provision.rs:472","crates/forge-launcher/src/download.rs:78"],
 "Four takers of an advisory file lock (open create/no-truncate, lock), each its own; only the services one waits with a deadline.",
 "store.rs: `file.lock().map_err(...)` vs lock.rs: `Err(TryLockError::WouldBlock) if Instant::now() >= until => return Err(ServiceError::Locked(..))`",
 "drift","a hook process that hangs holding the session store lock: every later hook of the session blocks without limit, where a server starter gives up at its deadline")
f("DUP","paths-files","short digest of a path",
 "crates/forge-services/src/socket.rs:26",["crates/forge-core/src/world/home.rs:33"],
 "socket address and RepoId hash a path the same way (sha256 of the OS bytes, first 8 bytes in hex); forge-services calls sha2 itself, beside forge-core's hashing utility.",
 "both: `Sha256::digest(path.as_os_str().as_encoded_bytes())` then `hex(&digest[..8])`","drift")
f("DUP","ecosystems","PEP 503 name normalisation",
 "crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:22",["crates/forge-ecosystems/src/python/mod.rs:48"],
 "The extension normalises PyPI names with its own regex instead of the ecosystem's `names` code (deps::normalise).",
 "pypi.rs: `regex!(r\"[-_.]+\").replace_all(n, \"-\").to_lowercase()` vs mod.rs: `RUN.replace_all(&name.to_lowercase(), \"-\")`","drift")
f("DUP","ecosystems","the dependencies a pyproject.toml declares",
 "crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:10",["packs/python/ecosystem.yaml:70","packs/python/uv/ecosystem.yaml:21","packs/python/poetry/ecosystem.yaml:13","crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:126"],
 "new_deps hard-codes the pyproject keys that hold dependencies (REQUIREMENT_KEYS, CONSTRAINT_KEYS) and a PEP 508 name regex, a copy of the pack data the dependency facts are read from (ecosystem.yaml `read:` keys with forms requirements/constraints); it reads them whatever manager packs are active.",
 "pypi.rs: `&[\"project.dependencies\", \"project.optional-dependencies.*\", \"dependency-groups.*\", \"tool.uv.dev-dependencies\"]`","drift")
f("DUP","documents-config","data format of a file by its extension",
 "crates/forge-packs/src/model/values.rs:315",["crates/forge-packs/src/model/tool_config.rs:40"],
 "DataFormat::from_extension and DialectKind::of_file both map an extension to a document format, with different tables.",
 "values.rs: `\"jsonc\" => DataFormat::Jsonc, ... \"ini\" | \"cfg\" => DataFormat::Ini` vs tool_config.rs: `\"json\" | \"jsonc\" => Some(DialectKind::Json)` (no ini/cfg)",
 "drift","`setup.cfg`: DataFormat Ini, DialectKind None")
f("DUP","report-status","whether a rule run was enforced",
 "crates/forge-app/src/hook/runtime/checks.rs:118",["crates/forge-check/src/outcome.rs:59"],
 "The hook decides which skipped or failed rule runs count as not enforced (09.63) by listing Skip variants and by matching the note kind ForgeFailure, beside Skip::note which forge-check owns; a new Skip variant falls into the catch-all arm.",
 "checks.rs: `RuleRun::Skipped(Skip::ByAction(_) | Skip::BudgetSpent(_) | Skip::Unserved(_) | Skip::Unmet(None)) => { continue; }` ... `rec.notes.iter().find(|n| n.kind == NoteKind::ForgeFailure)`","drift")
f("DR7","report-status","whether a rule run was enforced",
 "crates/forge-app/src/hook/runtime/checks.rs:127",[],
 "A ran rule's enforcement is read by matching a note's kind (DR7: never match on note kinds).",
 "`RuleRun::Ran(_) => rec.notes.iter().find(|n| n.kind == NoteKind::ForgeFailure).map(|n| n.text.clone()),`","smell")
f("INV8","tests","unit tests in a library crate",
 "crates/forge-ecosystems/src/python/mod.rs:228",["crates/forge-core/src/failure.rs:30"],
 "INV8: no unit tests in library crates; forge-ecosystems and forge-core still have #[cfg(test)] modules.",
 "mod.rs: `#[cfg(test)] mod tests { ... #[test] fn the_language_is_read_from_requires_python_classifiers_and_setup_py()`","drift")
f("DUP","pack-data","sample-project directories that are no units",
 "packs/python/ecosystem.yaml:99",["packs/typescript/ecosystem.yaml:56"],
 "The workspaces `skip` list of test-data directories is written per ecosystem with different entries.",
 "python: `skip: [test, tests, testdata, fixtures]` vs typescript: `skip: [node_modules, test, tests, testdata, fixtures, __fixtures__]`",
 "drift","a Python repository with `__fixtures__/demo/pyproject.toml`: a unit; the same under a JavaScript repository: not")
f("DUP","test-harness","project facts of a pack case's files",
 "crates/forge-app/src/pack/policy.rs:131",["crates/forge-app/src/pack/catalogue.rs:23"],
 "Writing a case's files and gathering ProjectFacts over them with a default config is written twice; the policy copy makes the files executable, the catalogue copy does not.",
 "policy.rs: `RepoFiles::new(paths, Box::new(WorkTree::new(dir)))` + `ProjectFacts::gather(self.catalog, &ProjectConfig::default(), ...)` = catalogue.rs","smell")
f("DUP","paths-files","a file's bytes, none when it does not exist",
 "crates/forge-app/src/project.rs:252",["crates/forge-capabilities/src/store.rs:128","crates/forge-sdk/src/files.rs:59"],
 "Read-or-None-on-NotFound is written in three crates.",
 "`Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None)`","smell")

cands=[]
for x in F:
    impl=[x["at"]]+x["others"]
    cands.append({"concept":x["concept"],"implementations":impl,"what":f'[{x["code"]}/{x["family"]}] '+x["what"]+(" Input: "+x["input"] if x["input"] else ""),"severity":x["severity"]})
out={"modality":"co-change: git log --name-only over the last 400 commits; file pairs in different crates/modules changing together (>=3 shared commits, commits of <=20 files), each pair read and confirmed","method":{"script":"inv/cc/pairs.py, pairs2.py, pairs3.py","log":"inv/cc/log.txt"},"pairs_judged_fine":[
 "forge-packs wire/* <-> load/* <-> model/*: one item's parse-once path (INV1 holds: no forge_packs::wire outside forge-packs)",
 "forge-check exec/action.rs <-> run.rs <-> exec/mod.rs: one run pipeline",
 "forge-model plan.rs <-> forge-packs model/items.rs: new item kinds",
 "forge-services types/config.rs <-> forge-sdk types.rs <-> forge-app servers.rs: types/serve config chain, delegate",
 "forge-guard decider/package.rs, ephemeral.rs <-> line/call.rs, walk.rs: deciders use Call (owner)",
 "forge-app check.rs start_types -> servers.rs ensure_types: delegate",
 "forge-ecosystems python/types.rs <-> typescript/types.rs: per-language Language trait impls (hierarchy, declared_in, module_of are language-local)",
 "forge-core glob.rs <-> forge-model files.rs/roles.rs: glob semantics owner and users",
 "forge-app hook/store.rs <-> runtime/effects.rs: effects performed on the store (INV7 shape)"],
 "candidates":cands,"findings":F}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r0-2.json','w'),indent=1)
print(len(F))
