//! A tool that is an MCP server every session of a project gets (§17.8): its adapter's `mcp`
//! section, only the built-in packs' (Forge launches it with its pinned copy, `provision`).
//! What the engine does with one is generic: it writes the server's files and its `.mcp.json`
//! entry (Claude Code's protocol), starts it behind its launcher (`claude-forge mcp <server>`),
//! checks and indexes it at `forge apply`, and puts each of its tools under the rules of the
//! built-in tool it stands next to. Which server, its files, its arguments, its languages and
//! what each of its tools is are the section's:
//!
//! ```yaml
//! mcp:
//!   server: serena
//!   label: Serena
//!   files: {.serena/.gitignore: "/cache\n"}
//!   start: {args: [start-mcp-server, "{project}"], project: [--project, "{root}"], …}
//!   tools: {read: [find_symbol], edit: [replace_content], own: [write_memory]}
//! ```
//!
//! The built-in adapters' sections are indexed at build time (the adapters' index holds each one
//! as JSON, and its server's name), so a hook reads them without parsing a pack, and only for a
//! call of one of their tools.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The section, as an adapter file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mcp {
    /// Its name in `.mcp.json`; Claude Code names its tools `mcp__<server>__<tool>`.
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub server: String,
    /// How it is named to the person (`Serena`).
    pub label: String,
    /// The languages it serves: the project gets the server where it has one of them.
    pub languages: Vec<McpLanguage>,
    /// Its files in the repository, by path, as templates: `{name}` is the repository directory's
    /// name (a YAML double-quoted string), `{languages}` (alone on its line) the project's
    /// languages' ids, one `- <id>` line each at that line's indent. A file holding `{languages}` is the one the
    /// launcher reads the project's languages back from.
    #[serde(default)]
    pub files: IndexMap<String, String>,
    pub start: Start,
    /// Its home in Forge's cache (`<cache>/<tool>/home`), shared by every repository.
    #[serde(default)]
    pub home: Option<Home>,
    /// `forge apply`: the arguments of its index of the project (`{root}`: the repository root);
    /// none, no index.
    #[serde(default)]
    pub index: Vec<String>,
    /// `forge apply`: the tool asked about one source file of each language (named by its first
    /// `paths` argument), so a session never starts with a language it cannot serve.
    #[serde(default)]
    pub probe: Option<String>,
    /// The arguments naming a file, relative to the repository root; the first is the file an
    /// edit or a read names.
    #[serde(default)]
    pub paths: Vec<String>,
    pub tools: Tools,
    /// What each `edit` tool does to its file, for the test-edit ask before it runs (§9.4); an
    /// edit tool not here has its tests checked after it only.
    #[serde(default)]
    pub edits: IndexMap<String, Effect>,
    /// What turns off where Forge sets it up.
    #[serde(default)]
    pub conflicts: Conflicts,
}

/// A language the server serves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpLanguage {
    /// The server's name for it.
    pub id: String,
    /// The project has it when this pack is active…
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    /// … or when one of these files (globs) is at the repository root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Its source files' extensions (the probe asks about one of them).
    pub exts: Vec<String>,
    /// And when the project's version of a package is in a range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<VersionIf>,
    pub provider: Provider,
}

/// The project's version of a package (the installed one, the ecosystem's `installed`, else
/// the one its manifest declares) by its major number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VersionIf {
    /// The ecosystem id (`npm`).
    pub ecosystem: String,
    /// The package whose version is read (`typescript`).
    pub package: String,
    /// The least major version (`7`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// The greatest major version (`6`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
    /// Whether it holds when the project has no version of the package.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub absent: bool,
}

impl VersionIf {
    /// Whether it holds for the project's `major` version of the package.
    pub fn holds(&self, major: Option<u32>) -> bool {
        let majors = crate::types_engine::Majors {
            min: self.min,
            max: self.max,
        };
        major.map_or(self.absent, |m| majors.holds(m))
    }
}

/// How Forge's language-server hub runs a tool as an MCP server's language server (§17.8): an
/// adapter's `lsp` section, only the built-in packs'. `run` and `init` are templates whose
/// `{<name>}` is the first of `paths.<name>` that is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lsp {
    /// The MCP servers' language ids it serves (`python_ty`).
    pub languages: Vec<String>,
    /// Its command line; or, with `server`, none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run: Vec<String>,
    /// The adapter's types engine server (`types_engine.servers[].name`) it is: that server's
    /// command (Forge's pinned tool, then its args), described once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Merged into the first client's `initializationOptions`.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub init: Value,
    /// The paths the templates name, each the first candidate that is there.
    #[serde(default)]
    pub paths: IndexMap<String, LspPath>,
}

/// A path the hub's command names: its candidates, and why none is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LspPath {
    pub candidates: Vec<LspCandidate>,
    /// Why the server cannot run without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
}

/// Where a path may be: a file of the repository (a `*` matches one directory) when the
/// project's version of a package holds; Forge's pinned tool (its executable, or a file of its
/// install directory); a program on the PATH.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LspCandidate {
    /// A repository file, a `*` matching one directory (`node_modules/typescript/lib/tsserver.js`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// With `project`: only when the project's version of a package is in this range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<VersionIf>,
    /// Forge's pinned tool: its executable, or with `file` a file of its install directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// With `tool`: a file of the tool's install directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// A program found on the PATH (`node`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
}

/// Who provides a language's server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Provider {
    /// `server`: the MCP server runs its own.
    Named(ProviderName),
    /// Forge's hub runs it (`claude-forge lsp <language>`), shared by every session of the
    /// repository; these pinned tools of Forge's are installed for it.
    Forge {
        /// Forge's pinned tools installed for the hub (`[ty]`).
        forge: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderName {
    Server,
}

impl Provider {
    /// The pinned tools of Forge's that serve it, when Forge's hub does.
    pub fn forge(&self) -> Option<&[String]> {
        match self {
            Provider::Forge { forge } => Some(forge),
            Provider::Named(_) => None,
        }
    }
}

/// How it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// Its arguments; the word `{project}` is `project` (Forge's launcher) or `from_cwd`.
    pub args: Vec<String>,
    /// The arguments naming the project for Forge's launcher (`{root}`: the repository root).
    #[serde(default)]
    pub project: Vec<String>,
    /// The arguments naming the project where `.mcp.json` starts it without Forge, in the
    /// directory Claude Code started in.
    #[serde(default)]
    pub from_cwd: Vec<String>,
    /// The command running the pinned copy without Forge (a teammate's clone): `{runtime}` is
    /// the runtime Forge's installer installs it on, `{package}`, `{version}`, `{tool}` its pin.
    pub without_forge: Vec<String>,
}

/// Its home in Forge's cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Home {
    /// The environment variable naming it to the server.
    pub variable: String,
    /// A YAML settings file in it whose one top-level key Forge writes, the rest as it is.
    #[serde(default)]
    pub settings: Option<HomeSettings>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HomeSettings {
    /// The settings file in the home (`serena_config.yml`).
    pub file: String,
    /// The key: an entry per language of the project whose server Forge provides.
    pub key: String,
    /// The language's entry, as keys and values; the value `{command}` is the server's command
    /// (`[<claude-forge>, "lsp", "<language>"]`).
    pub entry: IndexMap<String, Value>,
    /// Top-level keys the file must have (added before the rest when it does not).
    #[serde(default)]
    pub required: IndexMap<String, Value>,
}

/// What each of its tools is under Forge's rules (§8.6, §9.3, §9.4), as the built-in tool it
/// stands next to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tools {
    /// Reads or navigates (as Read, Grep, Glob): the internals refusal on the file it names.
    #[serde(default)]
    pub read: Vec<String>,
    /// Edits the one file it names (as Edit and Write): the test-edit ask before, the checks
    /// after.
    #[serde(default)]
    pub edit: Vec<String>,
    /// The server's own state (its notes, its instructions): nothing more.
    #[serde(default)]
    pub own: Vec<String>,
    /// Refused, with what the agent reads.
    #[serde(default)]
    pub refused: Vec<Refused>,
    /// A tool not listed (a newer server).
    #[serde(default)]
    pub other: OtherKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refused {
    /// The tools refused (`[execute_shell_command]`).
    pub tools: Vec<String>,
    /// What the agent reads instead (`Run commands with Bash in this project.`).
    pub says: String,
}

/// What a tool the section does not list is taken as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OtherKind {
    /// May edit any number of files (as a Bash command that edits).
    #[default]
    MultiEdit,
    Read,
    Own,
}

/// What an edit tool does to the file it names, from its arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Effect {
    /// Replaces a text in it.
    Replace(
        #[schemars(
            description = "The arguments holding the text replaced, its replacement, and how it matches."
        )]
        Replace,
    ),
    /// Writes it whole: the argument holding its text.
    Write(
        #[schemars(description = "The argument holding the file's whole text (`content`).")] String,
    ),
    /// Replaces a symbol's body.
    Body(
        #[schemars(description = "The arguments naming the symbol and holding its new body.")] Body,
    ),
    /// Inserts beside a symbol: no test changes.
    Insert,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    /// The argument holding the text replaced.
    pub find: String,
    /// The argument holding its replacement.
    pub with: String,
    /// The text is a regular expression (multi-line, `.` matching newlines) when these
    /// arguments have these values.
    #[serde(default)]
    pub regex: IndexMap<String, String>,
    /// The boolean argument allowing several matches (else a text matching more than once is
    /// refused by the server, and no test is known).
    #[serde(default)]
    pub all: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// The arguments naming the symbol, the first present.
    pub symbol: Vec<String>,
    /// The separator of its path's names (`Class/method`).
    pub separator: char,
    /// The argument holding the new body.
    pub text: String,
}

/// What turns off where Forge sets the server up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Conflicts {
    /// Claude Code plugins (`<name>@<marketplace>` in the person's settings) giving the agent a
    /// second copy of the server: turned off for the project.
    #[serde(default)]
    pub plugins: Vec<String>,
}

/// What a tool is under Forge's rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Read,
    Edit,
    MultiEdit,
    Own,
    /// Refused: the reason is [`Mcp::refusal`].
    Refused,
}

impl Mcp {
    /// The kind of `tool` (its name without `mcp__<server>__`).
    pub fn kind(&self, tool: &str) -> Kind {
        let t = &self.tools;
        let has = |l: &[String]| l.iter().any(|n| n == tool);
        if has(&t.read) {
            Kind::Read
        } else if has(&t.edit) {
            Kind::Edit
        } else if has(&t.own) {
            Kind::Own
        } else if t.refused.iter().any(|r| has(&r.tools)) {
            Kind::Refused
        } else {
            match t.other {
                OtherKind::MultiEdit => Kind::MultiEdit,
                OtherKind::Read => Kind::Read,
                OtherKind::Own => Kind::Own,
            }
        }
    }

    /// What the agent reads when it calls `tool`, a refused one.
    pub fn refusal(&self, tool: &str) -> Option<&str> {
        self.tools
            .refused
            .iter()
            .find(|r| r.tools.iter().any(|n| n == tool))
            .map(|r| r.says.as_str())
    }

    /// The argument naming the file a call reads or edits.
    pub fn path_arg(&self) -> Option<&str> {
        self.paths.first().map(String::as_str)
    }

    /// The project's languages: those whose pack is active or whose file (a glob) is at the
    /// root, and whose version condition holds (`major`: the project's major version of a
    /// package of an ecosystem).
    pub fn languages(
        &self,
        pack_active: impl Fn(&str) -> bool,
        has_file: impl Fn(&str) -> bool,
        major: impl Fn(&str, &str) -> Option<u32>,
    ) -> Vec<&McpLanguage> {
        self.languages
            .iter()
            .filter(|l| {
                l.pack.as_deref().is_some_and(&pack_active) || l.files.iter().any(|f| has_file(f))
            })
            .filter(|l| {
                l.version
                    .as_ref()
                    .is_none_or(|v| v.holds(major(&v.ecosystem, &v.package)))
            })
            .collect()
    }

    /// The language served under `id` (the first entry).
    pub fn language(&self, id: &str) -> Option<&McpLanguage> {
        self.languages.iter().find(|l| l.id == id)
    }

    /// Its files for a project named `name` with `languages`.
    pub fn project_files(
        &self,
        name: &str,
        languages: &[&McpLanguage],
    ) -> BTreeMap<String, String> {
        let quoted = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
        self.files
            .iter()
            .map(|(path, text)| {
                // the `{languages}` line's indent is each item's
                let text: String = text
                    .split_inclusive('\n')
                    .map(|line| match line.trim_end().strip_suffix("{languages}") {
                        Some(indent) if indent.trim().is_empty() => languages
                            .iter()
                            .map(|l| format!("{indent}- {}\n", l.id))
                            .collect(),
                        _ => line.to_string(),
                    })
                    .collect();
                (path.clone(), text.replace("{name}", &quoted))
            })
            .collect()
    }

    /// The file the project's languages are listed in (the one holding `{languages}`).
    pub fn languages_file(&self) -> Option<&str> {
        self.files
            .iter()
            .find(|(_, t)| t.contains("{languages}"))
            .map(|(p, _)| p.as_str())
    }

    /// The languages `listed` (that file's text) names.
    pub fn listed(&self, listed: &str) -> Vec<&McpLanguage> {
        let mut out: Vec<&McpLanguage> = Vec::new();
        for l in &self.languages {
            if out.iter().any(|o| o.id == l.id) {
                continue;
            }
            if listed
                .lines()
                .any(|line| line.trim() == format!("- {}", l.id))
            {
                out.push(l);
            }
        }
        out
    }

    /// The arguments Forge's launcher starts it with on the repository at `root`.
    pub fn start_args(&self, root: &str) -> Vec<String> {
        let project: Vec<String> = self
            .start
            .project
            .iter()
            .map(|a| a.replace("{root}", root))
            .collect();
        expand(&self.start.args, &project)
    }

    /// The `.mcp.json` entry's shell command: Forge's launcher where Forge is installed, else
    /// the pinned copy run without it (`package`, `version`, `runtime`: the pin), with the same
    /// arguments on the project around the directory Claude Code started in.
    pub fn launch_command(
        &self,
        tool: &str,
        package: &str,
        version: &str,
        runtime: &str,
    ) -> String {
        let vars = [
            ("runtime", runtime),
            ("package", package),
            ("version", version),
            ("tool", tool),
        ];
        let fill = |a: &String| forge_core::template::fill_with(a, &vars);
        let mut words: Vec<String> = self.start.without_forge.iter().map(fill).collect();
        words.extend(expand(&self.start.args, &self.start.from_cwd));
        let words: Vec<String> = words.iter().map(|w| shell_word(w)).collect();
        format!(
            "command -v claude-forge >/dev/null 2>&1 && exec claude-forge mcp {}; exec {}",
            self.server,
            words.join(" ")
        )
    }

    /// The arguments of its index of the project at `root`.
    pub fn index_args(&self, root: &str) -> Vec<String> {
        self.index
            .iter()
            .map(|a| a.replace("{root}", root))
            .collect()
    }
}

/// `args` with the word `{project}` replaced by `project`.
fn expand(args: &[String], project: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for a in args {
        if a == "{project}" {
            out.extend(project.iter().cloned());
        } else {
            out.push(a.clone());
        }
    }
    out
}

/// A word for `sh`: as it is when it needs no quoting, else single-quoted.
fn shell_word(w: &str) -> String {
    let plain = !w.is_empty()
        && w.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '/' | '=' | ':' | ',' | '+' | '@')
        });
    if plain {
        w.to_string()
    } else {
        format!("'{}'", w.replace('\'', r"'\''"))
    }
}

/// Its home's settings file (`existing`, its text) with `key` holding an entry per server Forge
/// provides (`(language id, command)`), the rest of the file as it is.
pub fn home_settings(s: &HomeSettings, existing: &str, servers: &[(&str, Vec<String>)]) -> String {
    let key_line = format!("{}:", s.key);
    let mut out = String::new();
    let mut skipping = false;
    for line in existing.lines() {
        if line.starts_with(&key_line) {
            skipping = true;
            continue;
        }
        if skipping && (line.starts_with(' ') || line.starts_with('\t') || line.is_empty()) {
            continue;
        }
        skipping = false;
        out.push_str(line);
        out.push('\n');
    }
    let json = |v: &Value| serde_json::to_string(v).unwrap_or_else(|_| "null".into());
    // a file the server did not write yet: the keys it requires (it fills in the rest)
    let mut required = String::new();
    for (k, v) in &s.required {
        if !out.lines().any(|l| l.starts_with(&format!("{k}:"))) {
            required.push_str(&format!("{k}: {}\n", json(v)));
        }
    }
    out.insert_str(0, &required);
    if servers.is_empty() {
        out.push_str(&format!("{}: {{}}\n", s.key));
        return out;
    }
    out.push_str(&format!("{}:\n", s.key));
    for (id, cmd) in servers {
        out.push_str(&format!("  {id}:\n"));
        for (k, v) in &s.entry {
            let v = if v.as_str() == Some("{command}") {
                serde_json::json!(cmd)
            } else {
                v.clone()
            };
            out.push_str(&format!("    {k}: {}\n", json(&v)));
        }
    }
    out
}

/// A built-in MCP server: its tool (adapter) and section.
#[derive(Debug)]
pub struct Server {
    pub tool: &'static str,
    pub mcp: Mcp,
}

/// The built-in packs' MCP servers, read from the build's index on first use.
pub fn servers() -> &'static [Server] {
    static ALL: LazyLock<Vec<Server>> = LazyLock::new(|| {
        crate::adapter::builtin_index()
            .iter()
            .filter_map(|b| {
                Some(Server {
                    tool: b.tool,
                    mcp: serde_json::from_str(b.mcp?).ok()?,
                })
            })
            .collect()
    });
    &ALL
}

/// The server a Claude Code tool name is one of, and the tool's own name
/// (`mcp__serena__find_symbol` → serena's, `find_symbol`). Names other than a built-in server's
/// tools are told apart from the build's index alone.
pub fn tool_of(name: &str) -> Option<(&'static Server, &str)> {
    let rest = name.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    if !crate::adapter::builtin_index()
        .iter()
        .any(|b| b.mcp_server == Some(server))
    {
        return None;
    }
    let s = servers().iter().find(|s| s.mcp.server == server)?;
    Some((s, tool))
}

/// The language `id` of any server, with its server.
pub fn language(id: &str) -> Option<(&'static Server, &'static McpLanguage)> {
    servers()
        .iter()
        .find_map(|s| s.mcp.language(id).map(|l| (s, l)))
}

/// The arguments naming a file in any server's tools (`relative_path`).
pub fn path_args() -> &'static [String] {
    static ALL: LazyLock<Vec<String>> = LazyLock::new(|| {
        let mut out: Vec<String> = Vec::new();
        for s in servers() {
            for p in &s.mcp.paths {
                if !out.contains(p) {
                    out.push(p.clone());
                }
            }
        }
        out
    });
    &ALL
}

impl Mcp {
    /// The section's own consistency (the loader's check).
    pub fn check(&self) -> Result<(), String> {
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        let t = &self.tools;
        let groups = [("read", &t.read), ("edit", &t.edit), ("own", &t.own)]
            .into_iter()
            .map(|(k, l)| (k, l.iter().collect::<Vec<_>>()))
            .chain(
                t.refused
                    .iter()
                    .map(|r| ("refused", r.tools.iter().collect())),
            );
        for (k, list) in groups {
            for n in list {
                if let Some(other) = seen.insert(n, k) {
                    return Err(format!("mcp: tool {n} is both {other} and {k}"));
                }
            }
        }
        for name in self.edits.keys() {
            if !t.edit.contains(name) {
                return Err(format!("mcp: edits: {name} is not an edit tool"));
            }
        }
        if (!t.read.is_empty() || !t.edit.is_empty() || self.probe.is_some())
            && self.paths.is_empty()
        {
            return Err("mcp: tools that read or edit a file need `paths`".into());
        }
        if self
            .files
            .values()
            .filter(|t| t.contains("{languages}"))
            .count()
            > 1
        {
            return Err("mcp: one file lists the languages".into());
        }
        let names_project = !self.start.project.is_empty() || !self.start.from_cwd.is_empty();
        if names_project && !self.start.args.iter().any(|a| a == "{project}") {
            return Err("mcp: start: args has no {project}".into());
        }
        for l in &self.languages {
            if l.pack.is_none() && l.files.is_empty() {
                return Err(format!("mcp: language {}: no pack and no files", l.id));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serena() -> &'static Mcp {
        &servers()
            .iter()
            .find(|s| s.tool == "serena")
            .expect("the serena adapter's mcp")
            .mcp
    }

    #[test]
    fn every_built_in_server_reads_and_checks() {
        let index: Vec<&str> = crate::adapter::builtin_index()
            .iter()
            .filter_map(|b| b.mcp_server)
            .collect();
        assert_eq!(servers().len(), index.len());
        for s in servers() {
            s.mcp.check().unwrap();
            assert!(index.contains(&s.mcp.server.as_str()));
        }
    }

    #[test]
    fn project_files_list_the_languages() {
        let m = serena();
        let langs = m.languages(|p| p == "python", |_| false, |_, _| None);
        let files = m.project_files("app", &langs);
        let y = &files[".serena/project.yml"];
        assert!(y.contains("project_name: \"app\"\n"));
        assert!(y.contains("language_servers:\n  - python_ty\n"));
        assert!(y.contains("activation_command_timeout: 180.0\n"));
        assert_eq!(m.languages_file(), Some(".serena/project.yml"));
        assert_eq!(
            m.listed(y)
                .iter()
                .map(|l| l.id.as_str())
                .collect::<Vec<_>>(),
            ["python_ty"]
        );
    }

    #[test]
    fn languages_from_packs_manifests_and_versions() {
        let m = serena();
        let ids =
            |l: Vec<&McpLanguage>| -> Vec<String> { l.iter().map(|l| l.id.clone()).collect() };
        assert_eq!(
            ids(m.languages(|p| p == "python", |f| f == "go.mod", |_, _| None)),
            ["python_ty", "go"]
        );
        let ts = |major: Option<u32>| {
            ids(m.languages(
                |p| p == "typescript",
                |_| false,
                |e, p| {
                    assert_eq!((e, p), ("npm", "typescript"));
                    major
                },
            ))
        };
        assert_eq!(ts(None), ["typescript"]);
        assert_eq!(ts(Some(5)), ["typescript"]);
        assert_eq!(ts(Some(7)), ["typescript_tsgo"]);
        assert_eq!(
            m.language("python_ty").unwrap().provider.forge(),
            Some(&["ty".to_string()][..])
        );
    }

    #[test]
    fn home_settings_give_forge_s_commands_and_keep_the_rest() {
        let s = serena().home.as_ref().unwrap().settings.as_ref().unwrap();
        let before = "projects: []\nweb_dashboard: false\nls_specific_settings:\n  python_ty:\n    ls_path: /old\n\nlog_level: 30\n";
        let cmd = vec!["/c/forge".to_string(), "lsp".into(), "python_ty".into()];
        let after = home_settings(s, before, &[("python_ty", cmd.clone())]);
        assert_eq!(
            after,
            "projects: []\nweb_dashboard: false\nlog_level: 30\nls_specific_settings:\n  python_ty:\n    ls_base_cmd: [\"/c/forge\",\"lsp\",\"python_ty\"]\n    ls_args: []\n"
        );
        assert_eq!(home_settings(s, &after, &[("python_ty", cmd)]), after);
        // a file the server has not written yet gets the key it requires
        assert_eq!(
            home_settings(s, "", &[]),
            "projects: []\nls_specific_settings: {}\n"
        );
    }

    #[test]
    fn tool_names_kinds_and_the_launch_command() {
        let (s, t) = tool_of("mcp__serena__find_symbol").unwrap();
        assert_eq!((s.tool, t), ("serena", "find_symbol"));
        assert!(tool_of("mcp__other__find_symbol").is_none());
        assert!(tool_of("Read").is_none());
        let m = &s.mcp;
        assert_eq!(m.kind("find_symbol"), Kind::Read);
        assert_eq!(m.kind("replace_symbol_body"), Kind::Edit);
        assert_eq!(m.kind("rename_symbol"), Kind::MultiEdit);
        assert_eq!(m.kind("something_new"), Kind::MultiEdit);
        assert_eq!(m.kind("execute_shell_command"), Kind::Refused);
        assert_eq!(m.kind("write_memory"), Kind::Own);
        assert_eq!(m.kind("activate_project"), Kind::Refused);
        assert_eq!(
            m.refusal("execute_shell_command"),
            Some("Run commands with Bash in this project.")
        );
        assert!(
            m.refusal("activate_project")
                .is_some_and(|r| r.contains("use its code tools"))
        );
        assert_eq!(m.refusal("find_symbol"), None);
        assert_eq!(
            m.launch_command("serena", "serena-agent", "2.1.0", "3.12"),
            "command -v claude-forge >/dev/null 2>&1 && exec claude-forge mcp serena; exec uvx --python 3.12 --from serena-agent==2.1.0 serena start-mcp-server --project-from-cwd --context claude-code --agent-interface tools --enable-web-dashboard false --open-web-dashboard false --enable-gui-log-window false --log-level WARNING"
        );
        assert_eq!(
            m.start_args("/r")[..3],
            ["start-mcp-server", "--project", "/r"]
        );
        assert_eq!(shell_word("a b"), "'a b'");
    }

    #[test]
    fn the_role_of_serena_s_code_follows_the_languages() {
        // packs/code/roles/serena-code.yaml: one part per language, its extensions as globs
        let role = crate::builtin_file("code/roles/serena-code.yaml").expect("the role");
        let role: serde_json::Value = crate::yaml::parse_strict(std::str::from_utf8(role).unwrap())
            .unwrap()
            .value;
        let parts = role["config"].as_array().unwrap();
        let langs = &serena().languages;
        assert_eq!(parts.len(), langs.len());
        for (l, part) in langs.iter().zip(parts) {
            let re = part["from"][0]["regex"].as_str().unwrap();
            assert!(re.ends_with(&format!("^\\s*- {}$", l.id)), "{re}");
            let want: Vec<String> = l.exts.iter().map(|e| format!("*[!/].{e}")).collect();
            let got: Vec<String> = part["patterns"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap().to_string())
                .collect();
            assert_eq!(got, want, "{}", l.id);
        }
    }

    #[test]
    fn versions_by_major() {
        assert_eq!(crate::version::major("^7.0.2"), Some(7));
        assert_eq!(crate::version::major("5.9.3"), Some(5));
        assert_eq!(crate::version::major("latest"), None);
        let up_to_6 = VersionIf {
            ecosystem: "npm".into(),
            package: "typescript".into(),
            min: None,
            max: Some(6),
            absent: true,
        };
        assert!(up_to_6.holds(None) && up_to_6.holds(Some(6)) && !up_to_6.holds(Some(7)));
    }
}
