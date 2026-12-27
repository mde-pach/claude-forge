//! `import-linter` (pack `python/import-linter`, rule `contracts`): the project's own `lint-imports`, with its
//! contracts (`.importlinter`, `setup.cfg` `[importlinter]` or `pyproject.toml` `[tool.importlinter]`), on the
//! whole unit; its report read.
//!
//! A broken contract lists the import chains that break it, each link an import in a module. A chain the change
//! made holds an import it added or rerouted, so it is in or about a module the change touched: a chain counts when
//! a module of one of its links is in a file the change touched. An entry that names no import (an
//! `acyclic_siblings` contract's package dependency, `.orders -> .billing (1 import)`) cannot be placed in a file: it is
//! compared with the base ([`Attribution::ByKey`]). When the change edited the contracts themselves, everything is about
//! it. Every chain that counts fails the check: the contracts are the project's declared architecture.

use forge_sdk::SdkError;
use forge_sdk::action::{
    ActionResponse, Attribution, BaseRun, Candidate, ConfigPlace, Location, Note, NoteKind, Nowhere, SameAs, Within,
};
use forge_sdk::files::find_python_module;
use forge_sdk::tools::{Passed, RunDir, ToolCall};

use crate::support::{Answer, Call, ExtError, candidate, regex};

/// The tool.
const TOOL: &str = "lint-imports";

/// lint-imports' exits: every contract kept, a contract broken.
const EXIT_KEPT: i32 = 0;
const EXIT_BROKEN: i32 = 1;

/// The contracts in `text`, a file of one of lint-imports' config places, as they compare between two versions:
/// an INI section with its `section:…` subsections (forge-core's INI reader), a table, or the whole file.
fn contracts(place: &ConfigPlace, text: &str) -> String {
    let Within::Section(section) = &place.within else {
        return place.read(text).ok().flatten().map(|v| v.to_string()).unwrap_or_default();
    };
    let Ok(ini) = forge_core::ini::Ini::parse(text) else {
        return text.to_owned();
    };
    let sub = format!("{section}:");
    let mut out = String::new();
    for s in ini.sections().filter(|s| s == section || s.starts_with(&sub)) {
        out.push_str(&format!("[{s}]{:?}\n", ini.items(s)));
    }
    out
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

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let out = call.pass_tool(&ToolCall::new(TOOL, "lint").dir(RunDir::Unit(String::new())))?;
    if out.exited_with(&[EXIT_KEPT]) {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByKey(BaseRun::OnTree)));
    }
    let Some(broken) = report(&out).filter(|_| out.exited_with(&[EXIT_BROKEN])) else {
        let why = format!("not checked: {TOOL} could not run ({})", out.reason);
        return Err(SdkError::ToolUnavailable(Note::new(NoteKind::ForgeFailure, why)).into());
    };
    // the files whose contracts the change edited: every finding is about them
    let contracts = contracts_changed(call)?;
    let py = call.listed_where(&[], |f| f.ends_with(".py"));
    let every = call.change().is_none() || !contracts.is_empty();
    let mut found: Vec<Candidate> = Vec::new();
    for chain in &broken.chains {
        let (at, mut about) = placed(call, &py, chain);
        // a chain the change did not touch is not its own, whatever the base had
        if every || about.iter().any(|f| call.is_changed(f)) {
            about.extend(contracts.iter().cloned());
            let same = SameAs { key: format!("{} {}", chain.contract, chain.text()), about };
            found.push(Candidate { same: Some(same), ..candidate(at, chain.message(), call.severity()) });
        }
    }
    for (contract, text) in &broken.other {
        let same = SameAs { key: format!("{contract} {}", dependency(text)), about: contracts.clone() };
        // the entry is where import-linter would cut a cycle, not necessarily the import the change added
        let message = format!(
            "the import-linter contract `{contract}` is broken: {text}. It is a dependency between packages the contract forbids (for a cycle, where import-linter would cut it): remove the import that makes it; the contracts are the project's, change them only if the user asks."
        );
        let nowhere = candidate(Location::Nowhere(Nowhere::Nowhere), message, call.severity());
        found.push(Candidate { same: Some(same), ..nowhere });
    }
    Ok(ActionResponse::ran(found, Attribution::ByKey(BaseRun::OnTree)))
}

/// The report's broken contracts, from standard output, else both outputs.
fn report(out: &Passed) -> Option<Broken> {
    parse(&out.stdout).or_else(|| parse(&format!("{}\n{}", out.stdout, out.stderr)))
}

/// Where a chain's finding is, and the files of its modules: at the first link whose importer the change touched,
/// else the first one with a file, else nowhere.
fn placed(call: &Call<'_>, py: &[String], chain: &Chain) -> (Location, Vec<String>) {
    let file = |module: &str| find_python_module(py, module).cloned();
    let about = chain.links.iter().flat_map(|l| [file(&l.importer), file(&l.imported)]).flatten().collect();
    let importers = || chain.links.iter().filter_map(|l| Some((file(&l.importer)?, l.lines.first().copied())));
    let at = match importers().find(|(f, _)| call.is_changed(f)).or_else(|| importers().next()) {
        Some((file, Some(line))) => Location::Line { file, line, column: None },
        Some((file, None)) => Location::File { file },
        None => Location::Nowhere(Nowhere::Nowhere),
    };
    (at, about)
}

/// The files whose contracts the change edited.
fn contracts_changed(call: &Call<'_>) -> Result<Vec<String>, ExtError> {
    let mut out = Vec::new();
    for p in call.req.config(TOOL)?.iter().filter(|p| call.is_changed(&p.file)) {
        let now = call.read(&p.file)?.unwrap_or_default();
        let before = call.before(&p.file)?.unwrap_or_default();
        if contracts(p, &now) != contracts(p, &before) {
            out.push(p.file.clone());
        }
    }
    Ok(out)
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
