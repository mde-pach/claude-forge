//! The program and the files a tool's language server runs with in a unit (06.120, 06.123): of the servers its
//! `language_server` gives, the first whose program is of a version the project has. Supervision, fingerprints and logs
//! are forge-services'.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use forge_core::glob::expand;
use forge_core::ids::{EcosystemId, ToolId};
use forge_core::version::Version;
use forge_packs::model::ecosystem::Ecosystem;
use forge_packs::model::package::PackageOf;
use forge_packs::model::tool_pin::PinSource;
use forge_packs::model::tool_serve::{LanguageServer, PackageFile, Run, Server};

use crate::resolve::{ResolvedTool, ToolTable, Unavailable};
use crate::unit::{UnitView, installed_version, package_dir};

/// Where a server's program is looked for: a unit's tools and packages.
#[derive(Clone, Copy)]
pub struct Places<'a, 'w> {
    /// The Project's tool table.
    pub table: &'a ToolTable<'w>,
    /// The unit.
    pub unit: &'a dyn UnitView,
    /// The ecosystems, which say where a package is.
    pub ecosystems: &'a BTreeMap<EcosystemId, Ecosystem>,
}

/// What a server runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// A tool.
    Tool(ResolvedTool),
    /// A file of a package.
    File(PackagedFile),
}

/// A file of a package, as found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagedFile {
    /// The file.
    pub path: PathBuf,
    /// The package's version.
    pub version: Version,
    /// What runs it; `None`: it runs by itself.
    pub runs_on: Option<ResolvedTool>,
}

impl Program {
    /// Its command line.
    pub fn command(&self) -> Vec<String> {
        match self {
            Program::Tool(tool) => tool.argv.clone(),
            Program::File(file) => {
                let runtime = file.runs_on.iter().flat_map(|r| r.argv.iter().cloned());
                runtime.chain([file.path.to_string_lossy().into_owned()]).collect()
            }
        }
    }

    /// The versions it is of: its own, then its runtime's.
    pub fn versions(&self) -> Vec<&Version> {
        match self {
            Program::Tool(tool) => tool.version.iter().collect(),
            Program::File(file) => {
                std::iter::once(&file.version).chain(file.runs_on.iter().filter_map(|r| r.version.as_ref())).collect()
            }
        }
    }
}

/// The server a unit runs, found.
#[derive(Debug)]
pub struct Chosen<'s> {
    /// Its name.
    pub name: &'s str,
    /// Its entry.
    pub server: &'s Server,
    /// Its program.
    pub program: Program,
    /// The files its texts name.
    pub files: BTreeMap<String, PathBuf>,
    /// The values its texts name (06.150): its tool's in the unit, whatever its program is.
    pub values: BTreeMap<String, Vec<String>>,
}

/// Why a program or a file is not found. The later ones say more: of several candidates, theirs is said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotFound {
    /// The package is not installed in the project.
    NoPackage {
        /// Its name.
        package: String,
        /// Where it would be.
        place: Option<String>,
    },
    /// It is, at another version.
    OtherVersion {
        /// Its name.
        package: String,
        /// The version installed.
        version: Version,
    },
    /// The package has no such file, or several.
    NoFile {
        /// Its name.
        package: String,
        /// Its version.
        version: Version,
        /// The file, as the tool file writes it.
        file: String,
    },
    /// None of the tools that run it is available.
    NoRuntime {
        /// The package's name.
        package: String,
        /// Its version.
        version: Version,
        /// The tools.
        runs_on: Vec<ToolId>,
    },
    /// A tool is unavailable.
    Unavailable(Unavailable),
}

impl NotFound {
    /// Whether the project's version says to look at the next server.
    fn is_version(&self) -> bool {
        self.rank() <= 1
    }

    fn rank(&self) -> u8 {
        match self {
            NotFound::NoPackage { .. } => 0,
            NotFound::OtherVersion { .. } => 1,
            NotFound::NoFile { .. } => 2,
            NotFound::NoRuntime { .. } | NotFound::Unavailable(_) => 3,
        }
    }

    /// The one that says more, the first of two alike.
    fn or(self, next: NotFound) -> NotFound {
        if next.rank() > self.rank() { next } else { self }
    }
}

impl fmt::Display for NotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotFound::NoPackage { package, place } => {
                let place = place.iter().map(|p| format!(" ({p}/{package})")).collect::<String>();
                write!(f, "the project has no {package} package{place}: install the project's dependencies")
            }
            NotFound::OtherVersion { package, version } => {
                write!(f, "Forge has no server for the project's {package} {version}")
            }
            NotFound::NoFile { package, version, file } => {
                write!(f, "{package} {version} is installed without the program for this machine ({file})")
            }
            NotFound::NoRuntime { package, version, runs_on } => {
                let runtimes = runs_on.iter().map(ToString::to_string).collect::<Vec<_>>().join(" or ");
                write!(f, "{package} {version} runs on {runtimes}, which is not available here")
            }
            NotFound::Unavailable(why) => why.fmt(f),
        }
    }
}

impl Places<'_, '_> {
    /// The server `tool` runs in the unit, with its files: the servers in order, one whose program is of no version the
    /// project has left out (06.123).
    pub fn server<'s>(&self, tool: &ToolId, serves: &'s LanguageServer) -> Result<Chosen<'s>, NotFound> {
        let mut why: Option<NotFound> = None;
        for (name, server) in &serves.servers {
            match self.program(tool, server) {
                Ok(program) => {
                    let file = |(name, c): (&String, &_)| Ok((name.clone(), self.first(c)?.path));
                    let files =
                        server.files.iter().map(|(n, c)| (n, c.as_slice())).map(file).collect::<Result<_, _>>()?;
                    let values = self.values(tool, &program);
                    return Ok(Chosen { name, server, program, files, values });
                }
                Err(no) if no.is_version() => why = Some(why.map_or_else(|| no.clone(), |w| w.or(no.clone()))),
                Err(no) => return Err(no),
            }
        }
        // a tool file has a server (checked at load)
        Err(why.unwrap_or(NotFound::Unavailable(Unavailable::NoTool { tool: tool.clone() })))
    }

    /// The values `tool`'s templates may name in the unit: those it was resolved with, where it is the program.
    fn values(&self, tool: &ToolId, program: &Program) -> BTreeMap<String, Vec<String>> {
        match program {
            Program::Tool(resolved) if resolved.tool == *tool => resolved.values.clone(),
            // what a value's provider could not give is said where the tool itself is resolved
            _ => (self.table.catalog().tool(tool))
                .map(|spec| self.table.values(self.unit, spec, &mut Vec::new()))
                .unwrap_or_default(),
        }
    }

    fn program(&self, tool: &ToolId, server: &Server) -> Result<Program, NotFound> {
        let tool = match &server.run {
            Some(Run::Program(candidates)) => return self.first(candidates.as_slice()).map(Program::File),
            Some(Run::Tool(other)) => other,
            None => tool,
        };
        self.table.resolve(self.unit, tool).map(Program::Tool).map_err(NotFound::Unavailable)
    }

    /// The first candidate the project has, else the first Forge has a copy of, else the reason that says the most.
    fn first(&self, candidates: &[PackageFile]) -> Result<PackagedFile, NotFound> {
        let mut why: Option<NotFound> = None;
        let copies = candidates.iter().filter_map(|c| Some(self.in_pin(c, c.pinned_by.as_ref()?)));
        for found in candidates.iter().map(|c| self.in_project(c)).chain(copies) {
            match found {
                Ok(file) => return Ok(file),
                Err(no) => {
                    why = Some(match why {
                        None => no,
                        Some(w) => w.or(no),
                    });
                }
            }
        }
        Err(why.expect("a candidate list is not empty (checked at load)"))
    }

    fn in_project(&self, c: &PackageFile) -> Result<PackagedFile, NotFound> {
        let PackageOf { ecosystem, name, range } = &c.package;
        let absent = || NotFound::NoPackage {
            package: name.clone(),
            place: self.ecosystems.get(ecosystem).and_then(folder).map(str::to_owned),
        };
        let eco = self.ecosystems.get(ecosystem).ok_or_else(absent)?;
        let dir = package_dir(self.unit, eco, name).ok_or_else(absent)?;
        let version = installed_version(self.unit, eco, name).ok_or_else(absent)?;
        if range.as_ref().is_some_and(|r| !r.contains(&version)) {
            return Err(NotFound::OtherVersion { package: name.clone(), version });
        }
        self.in_package(name, version, &dir, c)
    }

    fn in_pin(&self, c: &PackageFile, tool: &ToolId) -> Result<PackagedFile, NotFound> {
        let none = || NotFound::Unavailable(Unavailable::NoTool { tool: tool.clone() });
        let pin = self.table.catalog().tool(tool).and_then(|t| t.pin.as_ref()).ok_or_else(none)?;
        // its pin is a package's (checked at load)
        let PinSource::Package(package) = &pin.source else { return Err(none()) };
        let install = self.table.pin_dir(pin).map_err(NotFound::Unavailable)?;
        let packages = self.ecosystems.get(&package.ecosystem).and_then(folder).unwrap_or_default();
        let dir = install.join(packages).join(&package.name);
        self.in_package(&package.name, pin.version.version().clone(), &dir, c)
    }

    /// The file `c` names of the package in `dir`, whose links are followed: a package manager's store has beside it what it
    /// depends on. A glob of several matches is none: which one is this machine's is not known.
    fn in_package(
        &self,
        package: &str,
        version: Version,
        dir: &Path,
        c: &PackageFile,
    ) -> Result<PackagedFile, NotFound> {
        let (package, file, runs_on) = (package.to_owned(), c.file.as_str(), &c.runs_on);
        let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let [path] = <[PathBuf; 1]>::try_from(expand(&real, file)).map_err(|_| NotFound::NoFile {
            package: package.clone(),
            version: version.clone(),
            file: file.to_owned(),
        })?;
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if runs_on.is_empty() {
            return Ok(PackagedFile { path, version, runs_on: None });
        }
        match runs_on.iter().find_map(|tool| self.table.resolve(self.unit, tool).ok()) {
            Some(runtime) => Ok(PackagedFile { path, version, runs_on: Some(runtime) }),
            None => Err(NotFound::NoRuntime { package, version, runs_on: runs_on.clone() }),
        }
    }

    /// The variables the program of `tool`'s server is launched with (06.44): its own tool's.
    pub fn env(&self, program: &Program) -> BTreeMap<String, Option<String>> {
        let tool = |t: &ResolvedTool| self.table.catalog().tool(&t.tool).map(|spec| self.table.variables(spec));
        match program {
            Program::Tool(t) => tool(t).unwrap_or_default(),
            Program::File(_) => BTreeMap::new(),
        }
    }
}

/// The folder an ecosystem's packages are installed in (`node_modules`).
fn folder(ecosystem: &Ecosystem) -> Option<&str> {
    ecosystem.environment.as_ref()?.folder.as_deref()
}
