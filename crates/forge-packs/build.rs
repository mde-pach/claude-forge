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
        let types_engine = top_level(&text, "types_engine", f);
        let own_config = text
            .lines()
            .any(|l| l.strip_prefix("own_config:").is_some());
        let session_path = text
            .lines()
            .any(|l| l.strip_prefix("session_path:").is_some());
        let pick = text.lines().any(|l| l.strip_prefix("pick:").is_some());
        let is_tool = adapted || text.lines().any(|l| l.starts_with("environment:"));
        src.push_str(&format!(
            "    BuiltinAdapter {{ tool: {tool:?}, path: {rel:?}, direct: {direct:?}, runner: {runner:?}, named: {named:?}, run_by: &{run_by:?}, adapted: {adapted}, audit: {audit}, types_engine: {types_engine:?}, own_config: {own_config}, session_path: {session_path}, pick: {pick}, is_tool: {is_tool} }},\n"
        ));
    }
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("adapters.rs"), src).expect("adapters.rs");
    commands(&seen);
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

/// `$OUT_DIR/data_files.rs`: `DATA_FILES`, the packs' files outside `rules/`, `init/`,
/// `capabilities/`, `roles/` and `adapters/` other than `pack.yaml` (pack data such as `test-blocks.yaml`),
/// by path below `packs/`: found once here, not by walking the embedded tree at run time.
fn data_files(packs: &Path) {
    let mut all = Vec::new();
    files(packs, &mut all);
    let mut rel: Vec<String> = all
        .iter()
        .filter_map(|p| p.strip_prefix(packs).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|p| {
            !p.split('/')
                .any(|s| ["rules", "init", "capabilities", "roles", "adapters"].contains(&s))
                && !p.ends_with("pack.yaml")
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

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    let packs = root.join("packs");
    let mut pack_files = Vec::new();
    files(&packs, &mut pack_files);
    adapters(&packs, &pack_files);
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
