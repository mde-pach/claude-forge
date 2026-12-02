//! FORGE_PACKS_BUILD_ID: a hash of everything that decides what the loader makes of the
//! built-in packs (this crate's sources, the shipped schemas, the packs themselves, their tool
//! adapters included). It keys the parsed-packs cache, and its change makes Cargo re-embed `packs/`
//! (include_dir cannot tell Cargo which files it read).
//!
//! `$OUT_DIR/adapters.rs`: the packs' tool adapters (§16, `<pack>/adapters/<tool>.yaml`), with
//! what the loader's "run it through forge_do" check and the tool registry read of them, so a
//! hook parses only the adapter it runs.

use std::fs;
use std::path::{Path, PathBuf};

/// The packs' strict YAML reader, for the adapters' `commands` (§9.7).
#[allow(dead_code)]
#[path = "src/yaml.rs"]
mod yaml;

/// The engine's own builtins: an extension may not take one of their names.
#[path = "src/machinery.rs"]
mod machinery;

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// A top-level `key: <scalar>` of an adapter file: a double-quoted YAML scalar (only `\\` and
/// `\"` escapes) or a plain one. The adapter files are parsed in full by the checker, whose
/// tests load every one, so a value this cannot read is a build error here.
fn top_level(text: &str, key: &str, file: &Path) -> Option<String> {
    let line = text
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?
        .trim();
    let Some(inner) = line.strip_prefix('"') else {
        assert!(
            !line.is_empty() && !line.contains(['\'', '#', '\\']),
            "{}: write {key} as a double-quoted string",
            file.display()
        );
        return Some(line.to_string());
    };
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                assert!(
                    chars.as_str().trim().is_empty(),
                    "{}: text after {key}'s closing quote",
                    file.display()
                );
                return Some(out);
            }
            '\\' => match chars.next() {
                Some(e @ ('\\' | '"')) => out.push(e),
                e => panic!("{}: {key}: unsupported escape \\{e:?}", file.display()),
            },
            c => out.push(c),
        }
    }
    panic!("{}: {key} has no closing quote", file.display())
}

/// A top-level `key: [<scalar>, …]` of an adapter file, on one line: double-quoted or plain
/// scalars without commas.
fn top_level_list(text: &str, key: &str, file: &Path) -> Vec<String> {
    let Some(line) = text
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .map(str::trim)
    else {
        return Vec::new();
    };
    let inner = line
        .strip_prefix('[')
        .and_then(|l| l.strip_suffix(']'))
        .unwrap_or_else(|| panic!("{}: write {key} as [a, b] on one line", file.display()));
    inner
        .split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| {
            w.strip_prefix('"')
                .and_then(|w| w.strip_suffix('"'))
                .unwrap_or(w)
                .to_string()
        })
        .collect()
}

/// `$OUT_DIR/adapters.rs`: `BUILTIN_ADAPTERS`, the packs' adapters (`<pack>/adapters/<tool>.yaml`)
/// by tool, with what the loader and the registry read of them unparsed: the `direct` pattern,
/// `runner`, `named`, `run_by`, whether it has ranges, an `audit`, an `own_config`, a
/// `session_path` and a `pick`, and its `types_engine`. Two
/// packs adapting one tool is an error here.
fn adapters(packs: &Path, all: &[PathBuf]) {
    let mut files: Vec<&PathBuf> = all
        .iter()
        .filter(|p| {
            p.extension().is_some_and(|x| x == "yaml")
                && p.parent()
                    .and_then(|d| d.file_name())
                    .is_some_and(|n| n == "adapters")
                && p.parent()
                    .and_then(|d| d.parent())
                    .is_some_and(|d| d.join("pack.yaml").is_file())
        })
        .collect();
    files.sort_by_key(|f| f.file_name().map(|n| n.to_owned()));
    let mut src = String::from("const BUILTIN_ADAPTERS: &[BuiltinAdapter] = &[\n");
    let mut seen: Vec<(String, PathBuf)> = Vec::new();
    let mut servers: Vec<(String, String)> = Vec::new();
    for f in files {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let tool =
            top_level(&text, "tool", f).unwrap_or_else(|| panic!("{}: no tool", f.display()));
        assert_eq!(
            f.file_stem().and_then(|s| s.to_str()),
            Some(tool.as_str()),
            "{}: the file is named after its tool",
            f.display()
        );
        if let Some((_, other)) = seen.iter().find(|(t, _)| *t == tool) {
            panic!(
                "{}: adapter {tool} is also {}'s: one pack adapts a tool",
                f.display(),
                other.display()
            );
        }
        seen.push((tool.clone(), f.clone()));
        let rel = f
            .strip_prefix(packs)
            .expect("below packs/")
            .to_string_lossy()
            .replace('\\', "/");
        let direct = top_level(&text, "direct", f);
        let runner = top_level(&text, "runner", f).unwrap_or_else(|| "project".into());
        let named = top_level(&text, "named", f).unwrap_or_else(|| "word".into());
        let run_by = top_level_list(&text, "run_by", f);
        let adapted = text.lines().any(|l| l == "ranges:");
        let audit = text.lines().any(|l| l == "audit:");
        // its `types_engine` as JSON, and the engine it serves
        let (types_engine, types) = if text.lines().any(|l| l == "types_engine:") {
            let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            let t = &doc.value["types_engine"];
            let engine = t["engine"]
                .as_str()
                .unwrap_or_else(|| panic!("{}: types_engine: engine is a string", f.display()))
                .to_string();
            (Some(engine), Some(t.to_string()))
        } else {
            (None, None)
        };
        let own_config = text
            .lines()
            .any(|l| l.strip_prefix("own_config:").is_some());
        let session_path = text
            .lines()
            .any(|l| l.strip_prefix("session_path:").is_some());
        let pick = text.lines().any(|l| l.strip_prefix("pick:").is_some());
        let is_tool = adapted || text.lines().any(|l| l.starts_with("environment:"));
        // its `diagnostics` as JSON: the checker reads every adapter's without parsing them
        let diagnostics = text.lines().any(|l| l == "diagnostics:").then(|| {
            let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            doc.value["diagnostics"].to_string()
        });
        // its `mcp` as JSON, and the server's name: the hooks tell a server's tools apart, and
        // read the section, without parsing the adapter
        let (mcp_server, mcp) = if text.lines().any(|l| l == "mcp:") {
            let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            let m = &doc.value["mcp"];
            let server = m["server"]
                .as_str()
                .unwrap_or_else(|| panic!("{}: mcp: server is a string", f.display()))
                .to_string();
            if let Some((t, _)) = servers.iter().find(|(_, s)| *s == server) {
                panic!("{}: MCP server {server} is also {t}'s", f.display());
            }
            servers.push((tool.clone(), server.clone()));
            (Some(server), Some(m.to_string()))
        } else {
            (None, None)
        };
        src.push_str(&format!(
            "    BuiltinAdapter {{ tool: {tool:?}, path: {rel:?}, direct: {direct:?}, runner: {runner:?}, named: {named:?}, run_by: &{run_by:?}, adapted: {adapted}, audit: {audit}, types_engine: {types_engine:?}, types: {types:?}, own_config: {own_config}, session_path: {session_path}, pick: {pick}, is_tool: {is_tool}, diagnostics: {diagnostics:?}, mcp_server: {mcp_server:?}, mcp: {mcp:?} }},\n"
        ));
    }
    src.push_str("];\n");
    // the hooks' matchers name the servers' tools (`|mcp__<server>__.*` each): a literal, for
    // the constant matchers' `concat!`
    let matchers: String = servers
        .iter()
        .map(|(_, s)| format!("|mcp__{s}__.*"))
        .collect();
    src.push_str(&format!(
        "/// The built-in MCP servers' tools as hook matchers: `|mcp__<server>__.*` each.\n#[macro_export]\nmacro_rules! mcp_tool_matchers {{ () => {{ {matchers:?} }}; }}\n"
    ));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("adapters.rs"), src).expect("adapters.rs");
    commands(&seen);
    provision(&seen);
}

/// `$OUT_DIR/provision.rs`: `BUILTIN_PINS`, the adapters' `provision` (§17) by tool, `{version}`
/// filled in, as static data: forge-tools downloads from it without parsing a pack. Its fields are
/// checked when the adapters are parsed (forge-packs' tests load every one); here, what the table
/// needs to be built.
fn provision(adapters: &[(String, PathBuf)]) {
    use serde_json::Value;
    let s = |v: Option<&Value>, what: &str, f: &Path| -> String {
        v.and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{}: provision: {what} is a string", f.display()))
            .to_string()
    };
    let list = |v: Option<&Value>, what: &str, f: &Path| -> Vec<String> {
        v.and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|x| s(Some(x), what, f))
                    .collect::<Vec<String>>()
            })
            .unwrap_or_default()
    };
    let pairs = |v: Option<&Value>, what: &str, f: &Path| -> Vec<(String, String)> {
        v.and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .map(|(k, x)| (k.clone(), s(Some(x), what, f)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut src = String::from("const BUILTIN_PINS: &[Pin] = &[\n");
    for (tool, f) in adapters {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        if !text.lines().any(|l| l.starts_with("provision:")) {
            continue;
        }
        let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let p = doc
            .value
            .get("provision")
            .unwrap_or_else(|| panic!("{}: provision is a map", f.display()));
        let version = p
            .get("version")
            .or_else(|| doc.value.get("pinned"))
            .or_else(|| doc.value.get("fallback"))
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{}: provision has no version", f.display()))
            .to_string();
        let fill = |t: String| t.replace("{version}", &version);
        let source = if let Some(r) = p.get("release") {
            let url = fill(s(r.get("url"), "release url", f));
            let mut files = list(r.get("files"), "release files", f);
            if files.is_empty() {
                files.push(tool.clone());
            }
            let assets: Vec<String> = r
                .get("assets")
                .and_then(Value::as_object)
                .unwrap_or_else(|| panic!("{}: provision: release assets", f.display()))
                .iter()
                .map(|(k, a)| {
                    format!(
                        "Asset {{ platform: {k:?}, file: {:?}, sha256: {:?} }}",
                        fill(s(a.get("file"), "asset file", f)),
                        s(a.get("sha256"), "asset sha256", f)
                    )
                })
                .collect();
            format!(
                "Source::Release(Release {{ url: {url:?}, files: &{files:?}, assets: &[{}] }})",
                assets.join(", ")
            )
        } else if let Some(k) = p.get("package") {
            let binary = k
                .get("binary")
                .and_then(Value::as_str)
                .map_or_else(|| tool.clone(), str::to_string);
            format!(
                "Source::Package(Package {{ ecosystem: {:?}, name: {:?}, binary: {binary:?}, sha256: &{:?} }})",
                s(k.get("from"), "package from", f),
                s(k.get("name"), "package name", f),
                pairs(k.get("sha256"), "package sha256", f)
            )
        } else {
            panic!("{}: provision: a release or a package", f.display())
        };
        let installs = match p.get("installs") {
            None => "None".to_string(),
            Some(i) => {
                let manifest = match i.get("manifest") {
                    None => "None".to_string(),
                    Some(m) => format!(
                        "Some(({:?}, {:?}))",
                        s(m.get("file"), "manifest file", f),
                        s(m.get("text"), "manifest text", f)
                    ),
                };
                let runtime = match i.get("runtime") {
                    None => "None".to_string(),
                    Some(r) => format!(
                        "Some(({:?}, {:?}))",
                        s(r.get("name"), "runtime name", f),
                        s(r.get("version"), "runtime version", f)
                    ),
                };
                format!(
                    "Some(Installs {{ ecosystem: {:?}, args: &{:?}, env: &{:?}, unset: &{:?}, manifest: {manifest}, bin: {:?}, launch: &{:?}, runtime: {runtime} }})",
                    s(i.get("ecosystem"), "installs ecosystem", f),
                    list(i.get("args"), "installs args", f),
                    pairs(i.get("env"), "installs env", f),
                    list(i.get("unset"), "installs unset", f),
                    s(i.get("bin"), "installs bin", f),
                    list(i.get("launch"), "installs launch", f),
                )
            }
        };
        let path = list(p.get("path"), "path", f);
        src.push_str(&format!(
            "    Pin {{ tool: {tool:?}, version: {version:?}, source: {source}, path: &{path:?}, installs: {installs} }},\n"
        ));
    }
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("provision.rs"), src).expect("provision.rs");
}

/// `$OUT_DIR/commands.rs`: `BUILTIN_COMMANDS`, the adapters' `commands` (§9.7) by command name,
/// each with its adapter's tool, the facts its `manager` and `declared` name, and its grammar as
/// JSON, parsed at run time one command at a time. A command two adapters declare is an error
/// here; the grammar's fields are checked when the adapters are parsed (forge-packs' tests load
/// every one).
fn commands(adapters: &[(String, PathBuf)]) {
    let mut all: Vec<(String, String, Vec<String>, String)> = Vec::new();
    for (tool, f) in adapters {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        if !text.lines().any(|l| l.starts_with("commands:")) {
            continue;
        }
        let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let Some(cmds) = doc.value.get("commands").and_then(|c| c.as_object()) else {
            panic!("{}: commands is a map of command names", f.display());
        };
        for (name, cli) in cmds {
            if let Some((_, other, _, _)) = all.iter().find(|(n, ..)| n == name) {
                panic!(
                    "{}: command {name} is also adapter {other}'s: one adapter declares a command",
                    f.display()
                );
            }
            let mut facts: Vec<String> = Vec::new();
            if let Some(m) = cli
                .get("manager")
                .and_then(|m| m.get("fact"))
                .and_then(|v| v.as_str())
            {
                facts.push(m.to_string());
            }
            for d in cli
                .get("declared")
                .and_then(|d| d.as_array())
                .into_iter()
                .flatten()
            {
                if let Some(fact) = d.get("fact").and_then(|v| v.as_str()) {
                    if !facts.iter().any(|x| x == fact) {
                        facts.push(fact.to_string());
                    }
                }
            }
            all.push((name.clone(), tool.clone(), facts, cli.to_string()));
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let mut src = String::from("const BUILTIN_COMMANDS: &[BuiltinCommand] = &[\n");
    for (name, tool, facts, json) in &all {
        src.push_str(&format!(
            "    BuiltinCommand {{ name: {name:?}, tool: {tool:?}, facts: &{facts:?}, json: {json:?} }},\n"
        ));
    }
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("commands.rs"), src).expect("commands.rs");
}

/// `$OUT_DIR/languages.rs`: `BUILTIN_LANGUAGES`, the packs' languages
/// (`<pack>/languages/<name>.yaml`, §6.1) as static data, so a hook looks one up without parsing
/// a pack. Their fields are checked when the packs load (forge-packs' tests load every one);
/// here, what the table needs: the file is named after its language, one pack declares it.
fn languages(packs: &Path, all: &[PathBuf]) {
    use serde_json::Value;
    let mut files: Vec<&PathBuf> = all
        .iter()
        .filter(|p| {
            p.extension().is_some_and(|x| x == "yaml")
                && p.parent()
                    .and_then(|d| d.file_name())
                    .is_some_and(|n| n == "languages")
        })
        .collect();
    files.sort_by_key(|f| f.file_name().map(|n| n.to_owned()));
    let s = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_string);
    let list = |v: Option<&Value>| -> Vec<String> {
        v.and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut src = String::from("const BUILTIN_LANGUAGES: &[LanguageDef] = &[\n");
    let mut seen: Vec<String> = Vec::new();
    for f in files {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let v = &doc.value;
        let name = s(v.get("name")).unwrap_or_else(|| panic!("{}: no name", f.display()));
        assert_eq!(
            f.file_stem().and_then(|s| s.to_str()),
            Some(name.as_str()),
            "{}: the file is named after its language",
            f.display()
        );
        assert!(
            !seen.contains(&name),
            "{}: language {name} is declared twice: one pack declares a language",
            f.display()
        );
        seen.push(name.clone());
        let rel = f
            .strip_prefix(packs)
            .expect("below packs/")
            .to_string_lossy()
            .replace('\\', "/");
        let modules = match v.get("modules") {
            None => "None".to_string(),
            Some(m) => format!(
                "Some(Modules {{ strip: {:?}, index: {:?}, roots: &{:?}, separator: {:?} }})",
                s(m.get("strip")).unwrap_or_default(),
                s(m.get("index")),
                list(m.get("roots")),
                s(m.get("separator"))
            ),
        };
        let types = match v.get("types") {
            None => "None".to_string(),
            Some(t) => format!(
                "Some(Types {{ engine: {:?}, says: {:?}, edits: &{:?}, deprecated: {} }})",
                s(t.get("engine")).unwrap_or_default(),
                s(t.get("says")).unwrap_or_default(),
                list(t.get("edits")),
                t.get("deprecated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            ),
        };
        src.push_str(&format!(
            "    LanguageDef {{ name: {name:?}, path: {rel:?}, files: &{:?}, grammar: {:?}, parses: &{:?}, example: {:?}, ecosystem: {:?}, modules: {modules}, types: {types} }},\n",
            list(v.get("files")),
            s(v.get("grammar")),
            list(v.get("parses")),
            s(v.get("example")).unwrap_or_default(),
            s(v.get("ecosystem")),
        ));
    }
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("languages.rs"), src).expect("languages.rs");
}

/// `$OUT_DIR/data_files.rs`: `DATA_FILES`, the packs' files outside `rules/`, `init/`,
/// `capabilities/`, `roles/`, `adapters/` and `languages/` other than `pack.yaml` (pack data such as `test-blocks.yaml`),
/// by path below `packs/`: found once here, not by walking the embedded tree at run time.
fn data_files(packs: &Path) {
    let mut all = Vec::new();
    files(packs, &mut all);
    let mut rel: Vec<String> = all
        .iter()
        .filter_map(|p| p.strip_prefix(packs).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|p| {
            !p.split('/').any(|s| {
                [
                    "rules",
                    "init",
                    "capabilities",
                    "roles",
                    "adapters",
                    "languages",
                ]
                .contains(&s)
            }) && !p.ends_with("pack.yaml")
        })
        .collect();
    rel.sort();
    let mut src = String::from("const DATA_FILES: &[&str] = &[\n");
    for p in &rel {
        src.push_str(&format!("    {p:?},\n"));
    }
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("data_files.rs"), src).expect("data_files.rs");
}

/// Whether `text` calls `forge_<name>` (a whole word).
fn calls(text: &str, name: &str) -> bool {
    let needle = format!("forge_{name}");
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let b = text.as_bytes();
    text.match_indices(&needle).any(|(i, _)| {
        let end = i + needle.len();
        (i == 0 || !word(b[i - 1])) && (end == b.len() || !word(b[end]))
    })
}

fn strings(v: Option<&serde_json::Value>, what: &str, file: &Path) -> Vec<String> {
    match v {
        None => Vec::new(),
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .map(|x| {
                x.as_str()
                    .unwrap_or_else(|| panic!("{}: {what} is a list of names", file.display()))
                    .to_string()
            })
            .collect(),
        Some(_) => panic!("{}: {what} is a list of names", file.display()),
    }
}

/// `$OUT_DIR/extensions.rs`: `BUILTIN_EXTENSIONS`, the packs' `extensions:` (§6.4) by name, and
/// the macro `for_each_extension!`, which hands a macro of the extensions' crate each one's name
/// and its pack's module path (`python/sqlalchemy/alembic` → `python::sqlalchemy::alembic`), from
/// which that crate builds its registry: a declared extension without its function there does
/// not compile. Checked here: names are unique and not the machinery's; each data name is some
/// pack's `builtins/<name>.yaml` and the data of one pack's extensions only (other packs may give
/// keys of it, as §6.4 merges them); each role and tool exists in some pack; the rules listed are
/// exactly the rule files that call `forge_<name>`.
fn extensions(packs: &Path, all: &[PathBuf]) {
    let rel = |p: &Path| {
        p.strip_prefix(packs)
            .expect("below packs/")
            .to_string_lossy()
            .replace('\\', "/")
    };
    let named = |dir: &str, ext: &str| -> Vec<String> {
        all.iter()
            .filter(|p| {
                p.extension().is_some_and(|x| x == ext)
                    && p.parent()
                        .and_then(|d| d.file_name())
                        .is_some_and(|n| n == dir)
            })
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect()
    };
    let roles = named("roles", "yaml");
    let data_names = named("builtins", "yaml");
    let mut data_owner: Vec<(String, String)> = Vec::new();
    let tools = named("adapters", "yaml");
    let rule_files: Vec<(String, String)> = all
        .iter()
        .filter(|p| {
            p.extension().is_some_and(|x| x == "yaml")
                && p.parent()
                    .and_then(|d| d.file_name())
                    .is_some_and(|n| n == "rules")
        })
        .map(|p| {
            let r = rel(p);
            let id = r
                .strip_suffix(".yaml")
                .expect("yaml")
                .replacen("/rules/", "/", 1);
            (id, fs::read_to_string(p).unwrap_or_default())
        })
        .collect();
    let mut manifests: Vec<&PathBuf> = all
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "pack.yaml"))
        .collect();
    manifests.sort();
    let mut src = String::from("const BUILTIN_EXTENSIONS: &[BuiltinExtension] = &[\n");
    let mut mac = String::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for f in manifests {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        if !text.lines().any(|l| l.starts_with("extensions:")) {
            continue;
        }
        let pack = rel(f.parent().expect("dir"));
        let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let Some(list) = doc.value.get("extensions").and_then(|e| e.as_array()) else {
            panic!("{}: extensions is a list", f.display());
        };
        for e in list {
            let name = e
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or_else(|| panic!("{}: an extension has no name", f.display()))
                .to_string();
            assert!(
                !machinery::MACHINERY.contains(&name.as_str()),
                "{}: extension {name} takes the name of one of the engine's builtins",
                f.display()
            );
            if let Some((_, other)) = seen.iter().find(|(n, _)| *n == name) {
                panic!(
                    "{}: extension {name} is also pack {other}'s: extension names are global",
                    f.display()
                );
            }
            seen.push((name.clone(), pack.clone()));
            let description = e
                .get("description")
                .and_then(|n| n.as_str())
                .unwrap_or_default()
                .to_string();
            let data = strings(e.get("data"), "data", f);
            for d in &data {
                assert!(
                    data_names.contains(d),
                    "{}: extension {name} reads builtin data {d}, which no pack gives (builtins/{d}.yaml)",
                    f.display()
                );
                if let Some((_, other)) = data_owner.iter().find(|(n, p)| n == d && *p != pack) {
                    panic!(
                        "{}: extension {name} reads builtin data {d}, which is pack {other}'s extensions' data",
                        f.display()
                    );
                }
                data_owner.push((d.clone(), pack.clone()));
            }
            let ext_roles = strings(e.get("roles"), "roles", f);
            for r in &ext_roles {
                assert!(
                    roles.contains(r),
                    "{}: extension {name} reads role {r}, which no pack defines",
                    f.display()
                );
            }
            let ext_tools = strings(e.get("tools"), "tools", f);
            for t in &ext_tools {
                assert!(
                    tools.contains(t),
                    "{}: extension {name} runs {t}, which no pack adapts",
                    f.display()
                );
            }
            let rules = strings(e.get("rules"), "rules", f);
            let calling: Vec<&String> = rule_files
                .iter()
                .filter(|(_, t)| calls(t, &name))
                .map(|(id, _)| id)
                .collect();
            for r in &rules {
                assert!(
                    calling.contains(&r),
                    "{}: extension {name} lists rule {r}, which does not call forge_{name}",
                    f.display()
                );
            }
            for r in &calling {
                assert!(
                    rules.contains(r),
                    "{}: rule {r} calls forge_{name}: list it in the extension's rules",
                    f.display()
                );
            }
            src.push_str(&format!(
                "    BuiltinExtension {{ name: {name:?}, pack: {pack:?}, description: {description:?}, data: &{data:?}, roles: &{ext_roles:?}, tools: &{ext_tools:?}, rules: &{rules:?} }},\n"
            ));
            let module = pack.replace('-', "_").replace('/', "::");
            mac.push_str(&format!("        ({name}, {module}),\n"));
        }
    }
    src.push_str("];\n\n");
    src.push_str("/// Hands `$m` every extension as `(name, pack::module::path)` (§6.4).\n#[macro_export]\nmacro_rules! for_each_extension {\n    ($m:ident) => {\n        $m! {\n");
    src.push_str(&mac);
    src.push_str("        }\n    };\n}\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("extensions.rs"), src).expect("extensions.rs");
}

/// The kinds of code an ecosystem declares (`ecosystems.<id>.code.<kind>` in `ecosystem.yaml`),
/// each with the macro that hands it to the ecosystems' crate.
const CODE_KINDS: &[(&str, &str)] = &[
    ("forms", "for_each_form"),
    ("locks", "for_each_lock_reader"),
    ("prepare", "for_each_prepare"),
    ("types", "for_each_types_code"),
    ("modules", "for_each_modules"),
    ("names", "for_each_names"),
];

/// `$OUT_DIR/ecosystem_code.rs`: `BUILTIN_CODE`, the code the built-in packs' ecosystems declare
/// (`ecosystems.<id>.code: {forms, locks, prepare, types, modules}`, by name), and one macro per kind
/// (`for_each_form!` …) handing a macro of `forge-ecosystems` each one's name, its function's
/// name and its pack's module path (`python` → `python`), from which that crate builds its
/// registry: a declaration without its function does not compile. Checked here: names are unique
/// across kinds and ecosystems.
fn ecosystem_code(packs: &Path, all: &[PathBuf]) {
    let mut files: Vec<&PathBuf> = all
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "ecosystem.yaml"))
        .collect();
    files.sort();
    let mut src = String::from("const BUILTIN_CODE: &[EcosystemCode] = &[\n");
    let mut macros: Vec<String> = vec![String::new(); CODE_KINDS.len()];
    let mut seen: Vec<(String, String)> = Vec::new();
    for f in files {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        if !text.contains("code:") {
            continue;
        }
        let pack = f
            .parent()
            .expect("dir")
            .strip_prefix(packs)
            .expect("below packs/")
            .to_string_lossy()
            .replace('\\', "/");
        let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let Some(ecos) = doc.value.get("ecosystems").and_then(|e| e.as_object()) else {
            continue;
        };
        for (eco, decl) in ecos {
            let Some(code) = decl.get("code") else {
                continue;
            };
            let code = code
                .as_object()
                .unwrap_or_else(|| panic!("{}: {eco}: code is a map", f.display()));
            for (kind, names) in code {
                let Some(k) = CODE_KINDS.iter().position(|(n, _)| n == kind) else {
                    panic!(
                        "{}: {eco}: code has no kind {kind} (kinds: forms, locks, prepare, types, modules, names)",
                        f.display()
                    );
                };
                let names = names.as_object().unwrap_or_else(|| {
                    panic!("{}: {eco}: code.{kind} is a map by name", f.display())
                });
                for (name, description) in names {
                    assert!(
                        !name.is_empty()
                            && name
                                .bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                        "{}: {eco}: code name {name:?} is lower-case words joined by -",
                        f.display()
                    );
                    if let Some((_, other)) = seen.iter().find(|(n, _)| n == name) {
                        panic!(
                            "{}: code {name} is also {other}'s: the ecosystems' code names are global",
                            f.display()
                        );
                    }
                    seen.push((name.clone(), pack.clone()));
                    let description = description
                        .as_str()
                        .or_else(|| description.get("description").and_then(|d| d.as_str()))
                        .unwrap_or_else(|| {
                            panic!("{}: {eco}: code {name}: a description", f.display())
                        });
                    src.push_str(&format!(
                        "    EcosystemCode {{ kind: {kind:?}, name: {name:?}, ecosystem: {eco:?}, pack: {pack:?}, description: {description:?} }},\n"
                    ));
                    let module = pack.replace('-', "_").replace('/', "::");
                    macros[k].push_str(&format!(
                        "            ({name:?}, {}, {module}),\n",
                        name.replace('-', "_")
                    ));
                }
            }
        }
    }
    src.push_str("];\n");
    for ((kind, mac), entries) in CODE_KINDS.iter().zip(&macros) {
        src.push_str(&format!(
            "\n/// Hands `$m` the ecosystems' code of kind `{kind}` as `(name, function, pack::module)`.\n#[macro_export]\nmacro_rules! {mac} {{\n    ($m:ident) => {{\n        $m! {{\n{entries}        }}\n    }};\n}}\n"
        ));
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("ecosystem_code.rs"), src).expect("ecosystem_code.rs");
}

/// `$OUT_DIR/offer_code.rs`: `BUILTIN_OFFER_CODE`, the offer code the built-in packs declare
/// (pack.yaml `offer_code: {actions, services}`, by name), and the macros `for_each_offer_action!`
/// and `for_each_offer_services!` handing a macro of the extensions' crate each one's name, its
/// function's name and its pack's module path, from which that crate builds its registry: a
/// declaration without its function does not compile. Checked here: names are unique per kind.
fn offer_code(packs: &Path, all: &[PathBuf]) {
    const KINDS: &[(&str, &str)] = &[
        ("actions", "for_each_offer_action"),
        ("services", "for_each_offer_services"),
    ];
    let mut manifests: Vec<&PathBuf> = all
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "pack.yaml"))
        .collect();
    manifests.sort();
    let mut src = String::from("const BUILTIN_OFFER_CODE: &[OfferCode] = &[\n");
    let mut macros: Vec<String> = vec![String::new(); KINDS.len()];
    let mut seen: Vec<(String, String)> = Vec::new();
    for f in manifests {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        if !text.lines().any(|l| l.starts_with("offer_code:")) {
            continue;
        }
        let pack = f
            .parent()
            .expect("dir")
            .strip_prefix(packs)
            .expect("below packs/")
            .to_string_lossy()
            .replace('\\', "/");
        let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let code = doc.value["offer_code"]
            .as_object()
            .unwrap_or_else(|| panic!("{}: offer_code is a map", f.display()));
        for (kind, names) in code {
            let Some(k) = KINDS.iter().position(|(n, _)| n == kind) else {
                panic!(
                    "{}: offer_code has no kind {kind} (kinds: actions, services)",
                    f.display()
                );
            };
            let names = names.as_object().unwrap_or_else(|| {
                panic!("{}: offer_code.{kind} is a map by name", f.display())
            });
            for (name, description) in names {
                let key = format!("{kind} {name}");
                if let Some((_, other)) = seen.iter().find(|(n, _)| *n == key) {
                    panic!(
                        "{}: offer code {key} is also pack {other}'s: names are global",
                        f.display()
                    );
                }
                seen.push((key, pack.clone()));
                let description = description.as_str().unwrap_or_else(|| {
                    panic!("{}: offer_code.{kind}.{name}: a description", f.display())
                });
                src.push_str(&format!(
                    "    OfferCode {{ kind: {kind:?}, name: {name:?}, pack: {pack:?}, description: {description:?} }},\n"
                ));
                let module = pack.replace('-', "_").replace('/', "::");
                macros[k].push_str(&format!(
                    "            ({name:?}, {}, {module}),\n",
                    name.replace('-', "_")
                ));
            }
        }
    }
    src.push_str("];\n");
    for ((kind, mac), entries) in KINDS.iter().zip(&macros) {
        src.push_str(&format!(
            "\n/// Hands `$m` the packs' offer code of kind `{kind}` as `(name, function, pack::module)`.\n#[macro_export]\nmacro_rules! {mac} {{\n    ($m:ident) => {{\n        $m! {{\n{entries}        }}\n    }};\n}}\n"
        ));
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("offer_code.rs"), src).expect("offer_code.rs");
}

/// `$OUT_DIR/settings.rs`: `BUILTIN_SETTINGS`, the forge.yaml sections the built-in packs
/// declare (`settings:` in pack.yaml, §5.1): (section, pack, its shape as JSON). A section two
/// packs declare, or one of forge.yaml's own keys, fails the build.
fn settings(packs: &Path, all: &[PathBuf]) {
    const OWN: &[&str] = &["forge", "packs", "disable", "files", "accept"];
    let mut files: Vec<&PathBuf> = all
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "pack.yaml"))
        .collect();
    files.sort();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut src = String::from("const BUILTIN_SETTINGS: &[(&str, &str, &str)] = &[\n");
    for f in files {
        let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        if !text.lines().any(|l| l == "settings:") {
            continue;
        }
        let pack = f
            .parent()
            .expect("dir")
            .strip_prefix(packs)
            .expect("below packs/")
            .to_string_lossy()
            .replace('\\', "/");
        let doc = yaml::parse_strict(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let m = doc.value["settings"]
            .as_object()
            .unwrap_or_else(|| panic!("{}: settings is a map of sections", f.display()));
        for (section, shape) in m {
            assert!(
                !OWN.contains(&section.as_str()),
                "{}: settings: {section} is one of forge.yaml's own keys",
                f.display()
            );
            if let Some((_, other)) = seen.iter().find(|(s, _)| s == section) {
                panic!(
                    "{}: settings: {section} is also the {other} pack's",
                    f.display()
                );
            }
            seen.push((section.clone(), pack.clone()));
            src.push_str(&format!(
                "    ({section:?}, {pack:?}, {:?}),\n",
                shape.to_string()
            ));
        }
    }
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("settings.rs"), src).expect("settings.rs");
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    let packs = root.join("packs");
    let mut pack_files = Vec::new();
    files(&packs, &mut pack_files);
    adapters(&packs, &pack_files);
    extensions(&packs, &pack_files);
    languages(&packs, &pack_files);
    ecosystem_code(&packs, &pack_files);
    offer_code(&packs, &pack_files);
    settings(&packs, &pack_files);
    data_files(&packs);
    let inputs = [
        manifest.join("src"),
        manifest.join("Cargo.toml"),
        root.join("schemas"),
        packs,
    ];
    let mut hasher = blake3::Hasher::new();
    hasher.update(
        std::env::var("CARGO_PKG_VERSION")
            .unwrap_or_default()
            .as_bytes(),
    );
    for input in &inputs {
        println!("cargo::rerun-if-changed={}", input.display());
        let mut all = Vec::new();
        if input.is_dir() {
            files(input, &mut all);
        } else {
            all.push(input.clone());
        }
        all.sort();
        for f in all {
            let rel = f.strip_prefix(&root).unwrap_or(&f);
            hasher.update(rel.to_string_lossy().as_bytes());
            hasher.update(&[0]);
            hasher.update(&fs::read(&f).unwrap_or_default());
            hasher.update(&[0]);
        }
    }
    println!(
        "cargo::rustc-env=FORGE_PACKS_BUILD_ID={}",
        hasher.finalize().to_hex()
    );
}
