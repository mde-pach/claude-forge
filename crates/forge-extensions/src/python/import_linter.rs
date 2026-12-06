//! `import-linter` (pack `python/import-linter`, rule `contracts`): the project's own `lint-imports`, with its
//! contracts (`.importlinter`, `setup.cfg` `[importlinter]` or `pyproject.toml` `[tool.importlinter]`), on the
//! whole unit; its report read.
//!
//! A broken contract lists the import chains that break it, each link an import in a module. A chain the change
//! made holds an import it added or rerouted, so it is in or about a module the change touched: a chain counts when
//! a module of one of its links is in a file the change touched, and every chain counts when the change edited the
//! contracts themselves or there is no change. An entry that names no import (an `acyclic_siblings` contract's
//! package dependency, `.orders -> .billing (1 import)`) cannot be placed in a file: it counts when the contracts
//! changed, for the whole project, and otherwise when import-linter run on the tree as it was at the base did not
//! report it. Every chain that counts fails the check: the contracts are the project's declared architecture.

use forge_sdk::action::{ActionResponse, Attribution, Candidate, Location, NoteKind, Nowhere};
use forge_sdk::tools::{Passed, RunDir, ToolCall};
use forge_sdk::{Registry, kind};

use super::whole::{Located, base_tree, role_dirs, touches};
use crate::support::walk::walk;
use crate::support::{Answer, Call, ExtError, candidate, note, regex, respond};

/// The tool.
const TOOL: &str = "lint-imports";

/// The role of the caches test and lint runs rewrite: left out of the base tree.
const TOOL_CACHES: &str = "tool-caches";

/// lint-imports' exits: every contract kept, a contract broken.
const EXIT_KEPT: i32 = 0;
const EXIT_BROKEN: i32 = 1;

/// Where the contracts are (lint-imports' config locations).
const PLACES: &[Place] = &[
    Place { file: ".importlinter", within: Within::Whole },
    Place { file: "setup.cfg", within: Within::Section("importlinter") },
    Place { file: "pyproject.toml", within: Within::Table("tool.importlinter") },
];

/// Registers `import-linter`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("import-linter", |req, ports| respond(req, ports, check));
}

/// A file the contracts may be in, and where in it.
struct Place {
    file: &'static str,
    within: Within,
}

/// Where in a file the contracts are.
enum Within {
    /// The whole file.
    Whole,
    /// An INI section and its `section:…` subsections.
    Section(&'static str),
    /// A TOML table (dotted).
    Table(&'static str),
}

impl Place {
    /// The contracts in this place's text, as they compare between two versions.
    fn contracts(&self, text: &str) -> String {
        match self.within {
            Within::Whole => text.to_owned(),
            Within::Table(t) => forge_core::toml_doc::parse(text)
                .ok()
                .and_then(|doc| t.split('.').try_fold(doc, |v, k| v.get(k).cloned()))
                .map(|v| v.to_string())
                .unwrap_or_default(),
            Within::Section(section) => {
                let (whole, sub) = (format!("[{section}]"), format!("[{section}:"));
                let mut keep = false;
                let mut out = String::new();
                for l in text.lines() {
                    if l.starts_with('[') {
                        keep = l.starts_with(&whole) || l.starts_with(&sub);
                    }
                    if keep {
                        out.push_str(l);
                        out.push('\n');
                    }
                }
                out
            }
        }
    }
}

/// One import of a chain.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    importer: String,
    imported: String,
    lines: Vec<u32>,
}

/// One import chain that breaks a contract.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chain {
    contract: String,
    /// What the contract forbids (`shop.web is not allowed to import shop.db`).
    what: String,
    links: Vec<Link>,
}

impl Chain {
    /// `a -> b (l.3) -> c (l.2, l.6)`.
    fn text(&self) -> String {
        let mut s = self.links.first().map(|l| l.importer.clone()).unwrap_or_default();
        for l in &self.links {
            let at: Vec<String> = l.lines.iter().map(|n| format!("l.{n}")).collect();
            s.push_str(&format!(" -> {} ({})", l.imported, at.join(", ")));
        }
        s
    }

    /// What the agent reads.
    fn message(&self) -> String {
        let what = if self.what.is_empty() { String::new() } else { format!(" ({})", self.what) };
        format!(
            "the import-linter contract `{}` is broken{what}: {}. Remove the import or move the code where the contract allows it; the contracts are the project's, change them only if the user asks.",
            self.contract,
            self.text()
        )
    }
}

/// What a report's broken contracts list.
#[derive(Debug, Clone, Default)]
struct Broken {
    chains: Vec<Chain>,
    /// Entries that name no import: contract, text.
    other: Vec<(String, String)>,
}

/// A chain with the files of its modules.
#[derive(Debug, Clone)]
struct PlacedChain {
    chain: Chain,
    /// Per link: the importer's file and the imported module's file.
    files: Vec<(Option<String>, Option<String>)>,
    /// The link the finding is at (its importer's file).
    at: usize,
}

impl Located for PlacedChain {
    fn path(&self) -> &str {
        self.files.get(self.at).and_then(|(f, _)| f.as_deref()).unwrap_or("")
    }

    fn about(&self) -> Vec<&str> {
        self.files.iter().flat_map(|(a, b)| [a.as_deref(), b.as_deref()]).flatten().collect()
    }

    fn key(&self) -> String {
        format!("{} {}", self.chain.contract, self.chain.text())
    }

    fn line(&self) -> u32 {
        self.chain.links.get(self.at).and_then(|l| l.lines.first().copied()).unwrap_or(0)
    }
}

/// A Python source, or a file the contracts may be in.
fn is_input(f: &str) -> bool {
    f.ends_with(".py") || PLACES.iter().any(|p| p.file == f)
}

fn check(call: &Call<'_>) -> Answer {
    let out = lint(call, RunDir::Unit(String::new()))?;
    if out.exited_with(&[EXIT_KEPT]) {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::SelfAttributed));
    }
    let Some(broken) = report(&out).filter(|_| out.exited_with(&[EXIT_BROKEN])) else {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::SelfAttributed).with_note(note(
            NoteKind::ForgeFailure,
            format!("not checked: {TOOL} could not run ({})", out.last_line()),
        )));
    };
    let every = call.change().is_none() || contracts_changed(call)?;
    let skip = role_dirs(call, &[TOOL_CACHES.to_owned()])?;
    let sources = walk(call.unit(), &skip, is_input)?;
    let py: Vec<String> = sources.iter().filter(|f| f.ends_with(".py")).cloned().collect();
    let placed = broken.chains.iter().cloned().map(|chain| place(call, &py, chain));
    let counted: Vec<PlacedChain> =
        if every { placed.collect() } else { placed.filter(|c| touches(c, &|p| call.is_changed(p))).collect() };
    let mut found: Vec<Candidate> = counted.iter().map(|c| located(c, c.chain.message(), call)).collect();
    let mut notes = Vec::new();
    // the entries the base run reported too, by contract and dependency (not its import count)
    let before: Result<Vec<(String, String)>, String> =
        if every || broken.other.is_empty() { Ok(Vec::new()) } else { base_entries(call, &sources)? };
    for (contract, text) in &broken.other {
        let new = before.as_ref().is_ok_and(|base| !base.contains(&(contract.clone(), dependency(text))));
        let nowhere = |message: String| candidate(Location::Nowhere(Nowhere::Nowhere), message, call.severity());
        if new {
            // the entry is where import-linter would cut the cycle, not necessarily the import the change added
            found.push(nowhere(format!(
                "the change made a dependency cycle between sibling packages, which the import-linter contract `{contract}` forbids (import-linter would cut it at {text}). Remove the import the change added that closes the cycle; the contracts are the project's, change them only if the user asks."
            )));
        } else if every {
            found.push(nowhere(format!(
                "the import-linter contract `{contract}` is broken: {text}. Remove those imports; the contracts are the project's, change them only if the user asks."
            )));
        } else if let Err(why) = &before {
            notes.push(note(
                NoteKind::NotEnforced,
                format!(
                    "not checked: the import-linter contract `{contract}` is broken naming no import ({text}), and the base could not be checked to tell whether the change broke it: {why}"
                ),
            ));
        }
    }
    let mut response = ActionResponse::ran(found, Attribution::SelfAttributed);
    response.notes = notes;
    Ok(response)
}

/// `lint-imports` on the unit or on a tree of the call's own: the tool file's `lint` operation, its report passed
/// through (its sectioned report of contracts and import chains is read here).
fn lint(call: &Call<'_>, dir: RunDir) -> Result<Passed, ExtError> {
    call.pass_tool(&ToolCall::new(TOOL, "lint").dir(dir))
}

/// The report's broken contracts, from standard output, else both outputs.
fn report(out: &Passed) -> Option<Broken> {
    parse(&out.stdout).or_else(|| parse(&format!("{}\n{}", out.stdout, out.stderr)))
}

/// The entries naming no import that the tree as it was at the base reports; `Err`: why the base could not tell.
fn base_entries(call: &Call<'_>, sources: &[String]) -> Result<Result<Vec<(String, String)>, String>, ExtError> {
    let dest = call.req.tmp.join("import-linter-base");
    base_tree(call, &dest, sources, is_input)?;
    let out = lint(call, RunDir::Own(dest))?;
    if out.exited_with(&[EXIT_KEPT]) {
        return Ok(Ok(Vec::new()));
    }
    Ok(report(&out)
        .map(|b| b.other.iter().map(|(c, t)| (c.clone(), dependency(t))).collect())
        .ok_or_else(|| format!("{TOOL} could not run ({})", out.last_line())))
}

/// The candidate of a placed chain: at its importer's line, else nowhere.
fn located(c: &PlacedChain, message: String, call: &Call<'_>) -> Candidate {
    match c.path() {
        "" => candidate(Location::Nowhere(Nowhere::Nowhere), message, call.severity()),
        p => call.at_line(p, c.line(), message),
    }
}

/// A chain with its modules' files; its finding is at the first link whose importer the change touched, else the
/// first placed one.
fn place(call: &Call<'_>, py: &[String], chain: Chain) -> PlacedChain {
    let files: Vec<(Option<String>, Option<String>)> =
        chain.links.iter().map(|l| (module_file(py, &l.importer), module_file(py, &l.imported))).collect();
    let at = files
        .iter()
        .position(|(f, _)| f.as_deref().is_some_and(|f| call.is_changed(f)))
        .or_else(|| files.iter().position(|(f, _)| f.is_some()))
        .unwrap_or(0);
    PlacedChain { chain, files, at }
}

/// Whether the change edited the contracts.
fn contracts_changed(call: &Call<'_>) -> Result<bool, ExtError> {
    for p in PLACES.iter().filter(|p| call.is_changed(p.file)) {
        let now = call.read(p.file)?.unwrap_or_default();
        let before = call.before(p.file)?.unwrap_or_default();
        if p.contracts(&now) != p.contracts(&before) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The file of a module among the unit's Python files: `a/b.py` or `a/b/__init__.py`, at the top or under a
/// directory (`src/`), the shortest path when several match.
fn module_file(files: &[String], module: &str) -> Option<String> {
    let base = module.replace('.', "/");
    let names = [format!("{base}.py"), format!("{base}/__init__.py")];
    files
        .iter()
        .filter(|f| names.iter().any(|n| *f == n || f.ends_with(&format!("/{n}"))))
        .min_by_key(|f| f.len())
        .cloned()
}

/// A package dependency entry without its import count: `.db -> .web (2 imports)` is `.db -> .web`, so a
/// dependency the base had that gains an import is the same one.
fn dependency(entry: &str) -> String {
    match entry.rfind(" (") {
        Some(i) if entry.ends_with(')') => entry[..i].trim().to_owned(),
        _ => entry.trim().to_owned(),
    }
}

/// The line numbers of a link's `(l.3, l.6)`.
fn link_lines(text: &str) -> Vec<u32> {
    regex!(r"l\.(\d+)").captures_iter(text).filter_map(|n| n[1].parse().ok()).collect()
}

/// The report's broken contracts; `None` when it has none to read.
fn parse(text: &str) -> Option<Broken> {
    let link = regex!(r"^-?\s*([A-Za-z_][\w.]*) -> ([A-Za-z_][\w.]*) \(([^)]*)\)\s*$");
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let start = lines.iter().position(|l| l.trim() == "Broken contracts")?;
    let dashes = |l: &str| !l.trim().is_empty() && l.trim().chars().all(|c| c == '-');
    let mut out = Broken::default();
    let (mut contract, mut what) = (String::new(), String::new());
    let mut chain: Option<Chain> = None;
    let mut i = start + 1;
    while i < lines.len() {
        let l = lines[i];
        let t = l.trim();
        if dashes(l) {
            i += 1;
            continue;
        }
        if !t.is_empty() && lines.get(i + 1).is_some_and(|n| dashes(n)) {
            out.chains.extend(chain.take());
            t.clone_into(&mut contract);
            what.clear();
            i += 2;
            continue;
        }
        if t.is_empty() {
            out.chains.extend(chain.take());
        } else if let Some(rest) = t.strip_prefix('-') {
            out.chains.extend(chain.take());
            match link.captures(rest.trim()) {
                Some(c) => {
                    chain = Some(Chain {
                        contract: contract.clone(),
                        what: what.clone(),
                        links: vec![Link {
                            importer: c[1].to_owned(),
                            imported: c[2].to_owned(),
                            lines: link_lines(&c[3]),
                        }],
                    });
                }
                None => out.other.push((contract.clone(), rest.trim().to_owned())),
            }
        } else if let (Some(ch), Some(c)) = (chain.as_mut(), link.captures(t)) {
            ch.links.push(Link { importer: c[1].to_owned(), imported: c[2].to_owned(), lines: link_lines(&c[3]) });
        } else if chain.is_none() && t.ends_with(':') {
            t.trim_end_matches(':').clone_into(&mut what);
        }
        i += 1;
    }
    out.chains.extend(chain);
    Some(out)
}
