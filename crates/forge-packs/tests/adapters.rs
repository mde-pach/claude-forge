//! §16 Tool adapters as pack data: `<pack>/adapters/<tool>.yaml`, a local pack's, the project's
//! `.forge/adapters/<tool>.yaml`; the registry facts the loader reads unparsed.

use std::path::Path;

use forge_packs::adapter::{Adapter, Adapters, Named, Runner, builtin_index};
use forge_packs::{ErrorKind, LoadError, Options};

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn adapters(files: &[(&str, &str)]) -> Result<Adapters, LoadError> {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    Adapters::load(dir.path())
}

const PACK: &str = "id: acme\ndescription: Acme.\nlevel: project\n";
const PACK2: &str = "id: other\ndescription: Other.\nlevel: project\n";

fn adapter(tool: &str, extra: &str) -> String {
    format!(
        "tool: \"{tool}\"\nverified: \"1.0.0\"\nusage: null\n{extra}ranges:\n  - from: \"1.0.0\"\n    source: \"acme 1.0.0\"\n    ops:\n      \"lint\": \"check --strict\"\n"
    )
}

#[test]
fn every_built_in_adapter_is_its_packs_and_the_index_reads_it() {
    let all = Adapters::builtin().all().unwrap();
    assert_eq!(all.len(), builtin_index().len());
    let pack = |tool: &str| {
        let a = Adapter::builtin(tool).unwrap();
        a.file
            .strip_prefix("packs/")
            .and_then(|f| f.rsplit_once("/adapters/"))
            .map(|(p, _)| p.to_string())
            .unwrap()
    };
    assert_eq!(pack("ruff"), "python");
    assert_eq!(pack("eslint"), "typescript/eslint");
    assert_eq!(pack("hadolint"), "docker");
    assert_eq!(pack("tflint"), "terraform");
    assert_eq!(pack("squawk"), "sql");
    // what build.rs read without parsing is what the files say
    for b in builtin_index() {
        let a = Adapter::builtin(b.tool).unwrap_or_else(|| panic!("{}", b.tool));
        assert_eq!(a.file, format!("packs/{}", b.path));
        assert_eq!(a.direct.as_deref(), b.direct, "{}", b.tool);
        let runner = match a.runner {
            Runner::Project => "project",
            Runner::Path => "path",
            Runner::Pinned => "pinned",
        };
        assert_eq!(runner, b.runner, "{}", b.tool);
        let named = if a.named == Named::Command {
            "command"
        } else {
            "word"
        };
        assert_eq!(named, b.named, "{}", b.tool);
        assert_eq!(a.run_by, b.run_by, "{}", b.tool);
        assert_eq!(a.adapted(), b.adapted, "{}", b.tool);
        assert_eq!(a.audit.is_some(), b.audit, "{}", b.tool);
        assert_eq!(a.own_config.is_some(), b.own_config, "{}", b.tool);
        assert_eq!(
            a.types_engine.as_ref().map(|t| t.engine.as_str()),
            b.types_engine,
            "{}",
            b.tool
        );
        assert_eq!(a.is_tool(), b.is_tool, "{}", b.tool);
    }
    // the audited tools and the types engine are data
    let audited: Vec<String> = Adapters::builtin()
        .entries()
        .into_iter()
        .filter(|e| e.audit)
        .map(|e| e.tool)
        .collect();
    assert_eq!(audited, ["biome", "eslint", "oxlint", "ruff", "tsc", "ty"]);
    assert_eq!(
        Adapters::builtin().types_engine("python").unwrap().tool,
        "ty"
    );
    // ruff's baseline is its adapter's
    let ruff = Adapter::builtin("ruff").unwrap();
    let sel = ruff.own_config.as_ref().unwrap().select.as_ref().unwrap();
    assert_eq!(sel.baseline, ["E4", "E7", "E9", "F"]);
}

#[test]
fn a_local_packs_adapter_adds_a_tool() {
    let a = adapters(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (
            ".forge/packs/acme/adapters/acme-lint.yaml",
            &adapter("acme-lint", ""),
        ),
    ])
    .unwrap();
    let got = a.get("acme-lint").unwrap();
    assert_eq!(got.file, ".forge/packs/acme/adapters/acme-lint.yaml");
    assert!(a.entries().iter().any(|e| e.tool == "acme-lint"));
    // the built-in ones are still there
    assert!(a.get("ruff").is_some());
}

#[test]
fn a_project_adapter_replaces_a_packs() {
    let a = adapters(&[(".forge/adapters/tsc.yaml", &adapter("tsc", ""))]).unwrap();
    let tsc = a.get("tsc").unwrap();
    assert_eq!(tsc.file, ".forge/adapters/tsc.yaml");
    assert_eq!(tsc.verified, "1.0.0");
    assert!(
        tsc.audit.is_none(),
        "the project's adapter is the whole adapter"
    );
    assert_eq!(
        a.all().unwrap().iter().filter(|x| x.tool == "tsc").count(),
        1
    );
}

#[test]
fn two_packs_adapting_one_tool_is_an_error() {
    // a local pack and a built-in one
    let e = adapters(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (".forge/packs/acme/adapters/ruff.yaml", &adapter("ruff", "")),
    ])
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Layout);
    assert_eq!(e.file, ".forge/packs/acme/adapters/ruff.yaml");
    assert!(e.message.contains("packs/python/adapters/ruff.yaml"), "{e}");
    // two local packs
    let e = adapters(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (".forge/packs/acme/adapters/x.yaml", &adapter("x", "")),
        (".forge/packs/other/pack.yaml", PACK2),
        (".forge/packs/other/adapters/x.yaml", &adapter("x", "")),
    ])
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Layout);
    assert!(
        e.message.contains(".forge/packs/acme/adapters/x.yaml"),
        "{e}"
    );
    // a file named after another tool
    let e = adapters(&[(".forge/adapters/x.yaml", &adapter("y", ""))]).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Layout);
    // the pack loader reports it too
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            (".forge/packs/acme/pack.yaml", PACK),
            (".forge/packs/acme/adapters/ruff.yaml", &adapter("ruff", "")),
        ],
    );
    let e = forge_packs::load(Some(dir.path()), Options::default()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Layout);
}

/// A pin is provisioned from Forge's catalog (§17): a local adapter keeps the built-in one's.
#[test]
fn a_built_in_pin_cannot_be_overridden() {
    let e = adapters(&[(
        ".forge/adapters/ty.yaml",
        &adapter("ty", "pinned: \"9.9.9\"\nrunner: pinned\n"),
    )])
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Schema);
    assert!(e.message.contains("pins a release Forge does not"), "{e}");
    // a new tool cannot be pinned, nor a project tool given a fallback
    for (tool, extra) in [
        ("acme", "pinned: \"1.0.0\"\nrunner: pinned\n"),
        ("acme", "runner: pinned\n"),
        ("biome", "fallback: \"1.0.0\"\n"),
    ] {
        let file = format!(".forge/adapters/{tool}.yaml");
        assert!(
            adapters(&[(file.as_str(), &adapter(tool, extra))]).is_err(),
            "{tool}: {extra}"
        );
    }
    // the built-in pin itself is kept
    let pin = Adapter::builtin("ty").unwrap().pinned.clone().unwrap();
    let a = adapters(&[(
        ".forge/adapters/ty.yaml",
        &format!(
            "tool: \"ty\"\npinned: \"{pin}\"\nverified: \"{pin}\"\nrunner: pinned\nusage: null\nranges:\n  - from: \"{pin}\"\n    source: \"mine\"\n    ops:\n      \"typecheck\": \"check\"\n"
        ),
    )])
    .unwrap();
    assert_eq!(a.get("ty").unwrap().file, ".forge/adapters/ty.yaml");
}

/// §17: only the built-in adapters say where a pinned tool is downloaded from. A local adapter
/// with a `provision` section is refused when it loads, whether it adds a tool or replaces a
/// built-in adapter (keeping that adapter's very section), in `.forge/adapters/` or a local pack.
#[test]
fn only_a_built_in_adapter_provisions() {
    let section = "provision:\n  release:\n    url: \"https://example.com/acme/v{version}/\"\n    assets:\n      Linux-x86_64: {file: acme, sha256: \"0000000000000000000000000000000000000000000000000000000000000000\"}\n      Linux-aarch64: {file: acme, sha256: \"0000000000000000000000000000000000000000000000000000000000000000\"}\n      Darwin-arm64: {file: acme, sha256: \"0000000000000000000000000000000000000000000000000000000000000000\"}\n      Darwin-x86_64: {file: acme, sha256: \"0000000000000000000000000000000000000000000000000000000000000000\"}\n";
    let new_tool = format!("{}{section}", adapter("acme", "pinned: \"1.0.0\"\n"));
    for (file, text) in [
        (".forge/adapters/acme.yaml", new_tool.clone()),
        (".forge/packs/acme/adapters/acme.yaml", new_tool.clone()),
    ] {
        let mut files = vec![(file, text.as_str())];
        if file.starts_with(".forge/packs") {
            files.push((".forge/packs/acme/pack.yaml", PACK));
        }
        let e = adapters(&files).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Schema, "{e}");
        assert!(e.message.contains("has a provision section"), "{e}");
    }
    // the built-in osv-scanner's own section, copied into a replacement, is refused too
    let builtin = builtin_index()
        .iter()
        .find(|b| b.tool == "osv-scanner")
        .unwrap();
    let text = std::str::from_utf8(forge_packs::builtin_file(builtin.path).unwrap()).unwrap();
    assert!(text.contains("\nprovision:\n"));
    let e = adapters(&[(".forge/adapters/osv-scanner.yaml", text)]).unwrap_err();
    assert!(e.message.contains("has a provision section"), "{e}");
    // and what Forge downloads stays the built-in table, whatever the repository holds
    assert!(
        forge_packs::provision::builtin_pins()
            .iter()
            .all(|p| p.tool != "acme")
    );
}

/// A `provision` section's own checks: a version, one source, sha256s of 64 lowercase hex digits,
/// every platform, an https URL, `path` among the release's files.
#[test]
fn a_provision_section_is_checked() {
    let sha = "a".repeat(64);
    let assets = |sha: &str, plats: &[&str]| -> String {
        plats
            .iter()
            .map(|p| format!("      {p}: {{file: acme, sha256: \"{sha}\"}}\n"))
            .collect()
    };
    let all = [
        "Linux-x86_64",
        "Linux-aarch64",
        "Darwin-arm64",
        "Darwin-x86_64",
    ];
    let release =
        |url: &str, a: String| format!("  release:\n    url: \"{url}\"\n    assets:\n{a}");
    let ok = release("https://example.com/v{version}/", assets(&sha, &all));
    for (extra, why) in [
        (format!("provision:\n{ok}"), "no version"),
        ("provision:\n  version: \"1.0.0\"\n".to_string(), "a release or a package"),
        (
            format!("provision:\n  version: \"1.0.0\"\n{}", release("http://example.com/", assets(&sha, &all))),
            "https://",
        ),
        (
            format!("provision:\n  version: \"1.0.0\"\n{}", release("https://example.com/", assets("ABC", &all))),
            "64 lowercase hex",
        ),
        (
            format!("provision:\n  version: \"1.0.0\"\n{}", release("https://example.com/", assets(&sha, &all[..3]))),
            "has no Darwin-x86_64",
        ),
        (
            format!("pinned: \"1.0.0\"\nprovision:\n  version: \"2.0.0\"\n{ok}"),
            "is not the pin",
        ),
        (
            format!("provision:\n  version: \"1.0.0\"\n  path: [other]\n{ok}"),
            "path other",
        ),
        (
            "packages: {pypi: \"acme\"}\nprovision:\n  version: \"1.0.0\"\n  package: {from: pypi, name: other}\n".to_string(),
            "is not its pypi package",
        ),
    ] {
        let e = forge_packs::adapter::parse(&adapter("acme", &extra), "acme.yaml").unwrap_err();
        assert!(e.message.contains(why), "{why}: {e}");
    }
    forge_packs::adapter::parse(
        &adapter("acme", &format!("pinned: \"1.0.0\"\nprovision:\n{ok}")),
        "acme.yaml",
    )
    .unwrap();
}

/// §17.8: an MCP server is a built-in adapter's: a local adapter with an `mcp` section, a copy
/// of Serena's included, is refused, and the servers stay the build's.
#[test]
fn only_a_built_in_adapter_sets_up_an_mcp_server() {
    let builtin = builtin_index().iter().find(|b| b.tool == "serena").unwrap();
    assert_eq!(builtin.mcp_server, Some("serena"));
    let text = std::str::from_utf8(forge_packs::builtin_file(builtin.path).unwrap()).unwrap();
    let mcp = &text[text.find("\nmcp:\n").unwrap()..];
    let local = format!(
        "tool: \"acme\"\nprovision:\n  version: \"1.0.0\"\n  package: {{from: pypi, name: acme}}\n{mcp}"
    );
    for text in [text.to_string(), local] {
        let file = if text.contains("tool: \"acme\"") {
            ".forge/adapters/acme.yaml"
        } else {
            ".forge/adapters/serena.yaml"
        };
        let e = adapters(&[(file, text.as_str())]).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Schema, "{e}");
        assert!(e.message.contains("has an mcp section"), "{e}");
    }
    assert!(forge_packs::mcp::servers().iter().all(|s| s.tool != "acme"));
}

/// §17.8: an `mcp` section's own checks.
#[test]
fn an_mcp_section_is_checked() {
    let base = |tools: &str, extra: &str| {
        format!(
            "tool: \"acme\"\nprovision:\n  version: \"1.0.0\"\n  package: {{from: pypi, name: acme}}\nmcp:\n  server: acme\n  label: Acme\n  languages: [{{id: py, pack: python, exts: [py], provider: server}}]\n  start: {{args: [serve, \"{{project}}\"], project: [--root, \"{{root}}\"], without_forge: [acme]}}\n  paths: [path]\n  tools: {tools}\n{extra}"
        )
    };
    forge_packs::adapter::parse(&base("{read: [look], edit: [write]}", ""), "acme.yaml").unwrap();
    for (text, why) in [
        (
            base("{read: [look], edit: [look]}", ""),
            "both read and edit",
        ),
        (
            base("{read: [look]}", "  edits: {look: insert}\n"),
            "is not an edit tool",
        ),
        (
            base("{read: [look]}", "").replace("  paths: [path]\n", ""),
            "need `paths`",
        ),
        (
            base("{read: [look]}", "").replace("[serve, \"{project}\"]", "[serve]"),
            "no {project}",
        ),
        (
            base("{read: [look]}", "").replace("pack: python, ", ""),
            "no pack and no files",
        ),
        (
            base("{read: [look]}", "").replace(
                "  package: {from: pypi, name: acme}\n",
                "  release: {url: \"https://e.com/\", assets: {}}\n",
            ),
            "a package Forge provisions",
        ),
    ] {
        let e = forge_packs::adapter::parse(&text, "acme.yaml").unwrap_err();
        assert!(e.message.contains(why), "{why}: {e}");
    }
}

const RULE_TOOL: &str = "id: local/acme-code\ndescription: Acme code.\nscope: {language: python}\nenforce:\n  - target: tool\n    tool: acme\n    expects: A1\n    snippet: \"[tool.acme] select = [\\\"A1\\\"]\"\n";

/// A tool target names an adapter that audits: a pack's or the project's.
#[test]
fn a_tool_target_names_an_audited_adapter() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[(".forge/rules/acme-code.yaml", RULE_TOOL)]);
    let e = forge_packs::load(Some(dir.path()), Options::default()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Rule);
    assert!(e.message.contains("no adapter audits acme"), "{e}");
    let audit = "audit:\n  op: lint\n  example: file\n  report: {format: json, json: {items: \"[]\", fields: {code: code}}}\n  unsatisfied: \"acme codes not selected\"\n  places: {files: [acme.toml]}\n";
    write(
        dir.path(),
        &[(".forge/adapters/acme.yaml", &adapter("acme", audit))],
    );
    forge_packs::load(Some(dir.path()), Options::default()).unwrap();
}

/// Commands' grammars (§9.7): every built-in one parses, in the adapter its index names; an
/// adapter with only commands is no tool of the registry.
#[test]
fn every_built_in_command_grammar_parses_and_is_no_tool_alone() {
    use forge_packs::cli::{Commands, Does, builtin_index};
    let g = Commands::builtin();
    for b in builtin_index() {
        let cli = g.get(b.name).unwrap_or_else(|| panic!("{}", b.name));
        let a = Adapter::builtin(b.tool).unwrap();
        assert_eq!(a.commands.get(b.name), Some(&*cli), "{}", b.name);
    }
    let git = Adapter::builtin("git").unwrap();
    assert!(!git.is_tool());
    let entries = Adapters::builtin().entries();
    assert!(!entries.iter().any(|e| e.tool == "git" || e.tool == "pip"));
    assert!(
        entries
            .iter()
            .any(|e| e.tool == "npm" || e.tool == "python")
    );
    // a versioned name, and a subcommand of two words
    assert!(g.get("python3.12").is_some() && g.get("pip3").is_some());
    assert!(g.get("git2").is_none());
    let uv = g.get("uv").unwrap();
    let (sub, n) = uv.sub(&["pip", "install", "x"]).unwrap();
    assert_eq!((sub.does, n), (Some(Does::Install), 2));
    assert_eq!(uv.sub(&["add"]).unwrap().0.does, Some(Does::Add));
    // the package managers a fact names
    let names =
        |fact: &str| -> Vec<String> { g.managing(fact).into_iter().map(|(n, _)| n).collect() };
    assert_eq!(names("js.pm"), ["bun", "npm", "pnpm", "yarn"]);
    assert_eq!(names("python.pm"), ["pdm", "pip", "pipenv", "poetry", "uv"]);
}

#[test]
fn a_project_adapter_adds_or_replaces_commands_grammar() {
    use forge_packs::cli::{Commands, Does};
    let a = adapters(&[
        (
            ".forge/adapters/acme.yaml",
            "tool: \"acme\"\ncommands:\n  acme:\n    options: {value: [--env]}\n    subcommands:\n      - {sub: [exec], does: run}\n",
        ),
        // the project's git: only `log` reads, `-C` takes no directory
        (
            ".forge/adapters/git.yaml",
            "tool: \"git\"\ncommands:\n  git:\n    subcommands:\n      - {sub: [log], does: read}\n",
        ),
    ])
    .unwrap();
    let g = Commands::of(&a);
    let acme = g.get("acme").unwrap();
    assert!(acme.options.takes_value("--env"));
    assert_eq!(acme.sub(&["exec"]).unwrap().0.does, Some(Does::Run));
    let git = g.get("git").unwrap();
    assert!(git.sub(&["diff"]).is_none() && !git.options.takes_value("-C"));
    // the built-in ones are still there
    assert!(g.get("npm").is_some());
    assert!(!a.entries().iter().any(|e| e.tool == "acme"));
    // a local pack's adapter does not take a command another adapter declares
    let e = adapters(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (
            ".forge/packs/acme/adapters/acme.yaml",
            "tool: \"acme\"\ncommands:\n  git: {}\n",
        ),
    ])
    .unwrap_err();
    assert!(
        e.message.contains("command git is also adapter git's"),
        "{e}"
    );
    // the vocabulary is checked
    let e = adapters(&[(
        ".forge/adapters/acme.yaml",
        "tool: \"acme\"\ncommands:\n  acme: {does: exec}\n",
    )])
    .unwrap_err();
    assert!(e.message.contains("need `exec`"), "{e}");
    let e = adapters(&[(
        ".forge/adapters/acme.yaml",
        "tool: \"acme\"\ncommands:\n  acme: {does: launch}\n",
    )])
    .unwrap_err();
    assert!(e.message.contains("invalid adapter"), "{e}");
}

/// §16.5: every built-in adapter is valid against the adapter schema (a local one is validated
/// against it when it loads), and the schema refuses an unknown field of a reader.
#[test]
fn every_built_in_adapter_validates_against_the_adapter_schema() {
    use forge_packs::schema::{Kind, validate};
    for b in builtin_index() {
        let text = std::str::from_utf8(forge_packs::builtin_file(b.path).unwrap()).unwrap();
        let v = forge_packs::yaml::parse_strict(text).unwrap().value;
        validate(Kind::Adapter, &v).unwrap_or_else(|e| panic!("{}: {e}", b.path));
    }
    let bad = format!(
        "{}findings:\n  lint:\n    read: [{{pattern: '^x$'}}]\n    files: scope\n    rows: 2\n",
        adapter("acme", "")
    );
    let err = adapters(&[(".forge/adapters/acme.yaml", &bad)]).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Schema, "{err}");
    assert!(err.message.contains("rows"), "{err}");
}

/// §16.5: a reader's operation is the tool's, its patterns parse, its placeholders are known and
/// its words pass the files.
#[test]
fn a_reader_is_checked_when_it_loads() {
    let with = |op: &str, reader: &str| {
        let text = format!(
            "tool: \"acme\"\nverified: \"1.0.0\"\nusage: null\nranges:\n  - from: \"1.0.0\"\n    source: \"acme 1.0.0\"\n    ops:\n      \"lint\": \"{op}\"\nfindings:\n  lint:\n{reader}"
        );
        adapters(&[(".forge/adapters/acme.yaml", &text)])
    };
    let ok = "    read: [{pattern: '^(?P<path>[^:]+):(?P<line>[0-9]+): (?P<message>.*)$'}]\n";
    with("check {files}", ok).unwrap();
    for (op, reader, why) in [
        ("check", ok, "passes no file"),
        ("check {files} {nope}", ok, "{nope}"),
        ("check {file}", ok, "{file} needs each: file"),
        (
            "check {files}",
            "    read: [{pattern: '^(x$'}]\n",
            "does not parse",
        ),
        ("check {files}", "    read: []\n", "at least one pattern"),
        (
            "check {files}",
            "    first: {op: migrate, says: x}\n    read: [{pattern: x}]\n",
            "first: operation migrate",
        ),
        (
            "check {files}",
            "    read: [{pattern: x, once: true}]\n",
            "once needs shared",
        ),
    ] {
        let err = with(op, reader).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Schema, "{op}: {err}");
        assert!(err.message.contains(why), "{op}: {err}");
    }
}
