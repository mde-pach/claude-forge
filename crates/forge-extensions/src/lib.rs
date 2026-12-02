//! The built-in packs' extensions (§6.4): the builtins whose code belongs to a pack, because they
//! parse a format or speak a protocol no generic target expresses (Alembic's revision graph, a
//! registry's API, Dockerfiles' stage graph, a tool's report…).
//!
//! Each extension is declared in its pack's `pack.yaml` (`extensions:`): its name, the builtin data,
//! roles and tools it reads, the rules that call it. Its code is a function of the module named
//! after the pack (`packs/python/sqlalchemy/alembic` → [`python::sqlalchemy::alembic`]), of type
//! [`RunFn`]. The registry is built from the declarations at build time
//! ([`forge_packs::for_each_extension`]): a declaration without its function does not compile, and a
//! function no pack declares is never called.
//!
//! An extension gets the check's context ([`Ext`]: forge-core's `BuiltinCtx`, the checker's
//! `CheckCtx`, the options), reads only the builtin data its pack declared for it, already typed by
//! the extension's own serde types ([`support::data_of`]), runs only the tools declared for it
//! ([`support::Declared`]), and names no rule: its findings are about the rule that runs it.
//! What it cannot do (a missing tool, a registry that does not answer) is a note for the person;
//! the check then passes.
//!
//! [`support`] holds what several extensions share.

pub mod docker;
pub mod docs;
pub mod kubernetes;
pub mod offer;
pub mod openapi;
pub mod python;
pub mod supply_chain;
pub mod support;
pub mod terraform;
pub mod typescript;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use forge_check::builtins::{BuiltinTools, CheckBuiltin, CheckCtx, NoTools};
use forge_core::Report;
use forge_core::builtin::BuiltinCtx;
use forge_packs::extension::BuiltinExtension;

/// How the extensions that ask package registries behave (`new_deps`).
#[derive(Debug, Clone)]
pub struct Registries {
    /// Where registry answers are cached; None: no cache.
    pub cache_dir: Option<PathBuf>,
    /// The time one registry request may take.
    pub timeout: Duration,
    /// How long a cached registry answer is used.
    pub cache_ttl: Duration,
    /// Each ecosystem's registry base URL, by ecosystem id (a mirror; the tests).
    pub urls: std::collections::BTreeMap<String, String>,
}

impl Registries {
    /// The base URL of an ecosystem's registry (`""`: none).
    pub fn url(&self, ecosystem: &str) -> &str {
        self.urls.get(ecosystem).map_or("", String::as_str)
    }
}

/// A registry as the supply-chain pack's data gives it (`builtins/new_deps.yaml`).
#[derive(serde::Deserialize, Default)]
struct RegistryData {
    url: String,
    env: Option<String>,
}

#[derive(serde::Deserialize, Default)]
struct NewDepsData {
    #[serde(default)]
    registries: std::collections::BTreeMap<String, RegistryData>,
}

impl Default for Registries {
    /// The registries of the builtin data `new_deps`, each replaced by its environment variable
    /// when set.
    fn default() -> Self {
        let data: NewDepsData =
            forge_packs::builtin_data::read("new_deps", None).unwrap_or_default();
        let urls = data
            .registries
            .iter()
            .map(|(eco, r)| {
                let url = r
                    .env
                    .as_deref()
                    .and_then(|k| std::env::var(k).ok())
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| r.url.clone());
                (eco.clone(), url)
            })
            .collect();
        Registries {
            cache_dir: None,
            timeout: Duration::from_secs(5),
            cache_ttl: Duration::from_secs(3600),
            urls,
        }
    }
}

/// What the extensions run with.
#[derive(Clone)]
pub struct Options {
    /// The project's own tools and Forge's pinned ones, through the checker's adapters.
    pub tools: Arc<dyn BuiltinTools>,
    /// The minimum age of a version that a cooldown asks for.
    pub cooldown: Duration,
    /// A cache directory of Forge's (kubeconform's schemas, trivy's checks); None: a temporary one.
    pub cache_dir: Option<PathBuf>,
    /// The package registries.
    pub registries: Registries,
    /// The extension running: set by the registry for each call (what its pack declared).
    pub ext: Option<&'static BuiltinExtension>,
}

impl Options {
    pub fn new(tools: Arc<dyn BuiltinTools>) -> Options {
        Options {
            tools,
            ..Options::default()
        }
    }
}

impl Default for Options {
    /// No tool.
    fn default() -> Self {
        Options {
            tools: Arc::new(NoTools),
            cooldown: Duration::from_secs(259_200),
            cache_dir: None,
            registries: Registries::default(),
            ext: None,
        }
    }
}

/// One call of an extension: its check's context and its options.
pub struct Ext<'a> {
    pub ctx: &'a BuiltinCtx,
    pub check: &'a CheckCtx,
    pub opts: &'a Options,
}

impl Ext<'_> {
    /// The view of the extensions ported from the data builtins.
    pub fn run(&self) -> support::data::Run<'_> {
        support::data::Run {
            ctx: self.ctx,
            check: self.check,
            opts: self.opts,
        }
    }

    /// The view of the extensions ported from the infrastructure builtins.
    pub fn cx(&self) -> support::cx::Cx<'_> {
        support::cx::Cx::new(self.ctx, self.check, self.opts)
    }

    /// The view of the extensions running a project's whole-project tool.
    pub fn project(&self) -> support::project_tools::Run<'_> {
        support::project_tools::Run {
            ctx: self.ctx,
            x: self.check,
            opts: self.opts,
        }
    }
}

/// An extension's code.
pub type RunFn = fn(&Ext<'_>, &[String]) -> Report;

macro_rules! table {
    ($( ($name:ident, $($seg:ident)::+) ),* $(,)?) => {
        /// Every extension the packs declare, with its code.
        const TABLE: &[(&str, RunFn)] = &[
            $( (stringify!($name), crate::$($seg)::+::$name as RunFn) ),*
        ];
    };
}

forge_packs::for_each_extension!(table);

/// The names of every extension.
pub fn names() -> Vec<&'static str> {
    TABLE.iter().map(|(n, _)| *n).collect()
}

struct Extension {
    run: RunFn,
    decl: &'static BuiltinExtension,
    opts: Arc<Options>,
}

impl Extension {
    fn call(&self, ctx: &BuiltinCtx, check: &CheckCtx, args: &[String]) -> Report {
        let opts = Options {
            tools: Arc::new(support::Declared {
                inner: self.opts.tools.clone(),
                ext: self.decl,
            }),
            ext: Some(self.decl),
            ..(*self.opts).clone()
        };
        (self.run)(
            &Ext {
                ctx,
                check,
                opts: &opts,
            },
            args,
        )
    }
}

impl CheckBuiltin for Extension {
    fn name(&self) -> &'static str {
        self.decl.name
    }

    fn run(&self, ctx: &BuiltinCtx, check: &CheckCtx, args: &[String]) -> Report {
        self.call(ctx, check, args)
    }
}

fn extension(name: &str, run: RunFn, opts: &Arc<Options>) -> Extension {
    Extension {
        run,
        decl: forge_packs::extension::find(name).expect("a declared extension"),
        opts: opts.clone(),
    }
}

/// Every extension, for the checker's registry.
pub fn builtins(opts: Options) -> Vec<Box<dyn CheckBuiltin>> {
    let opts = Arc::new(opts);
    TABLE
        .iter()
        .map(|(name, run)| Box::new(extension(name, *run, &opts)) as Box<dyn CheckBuiltin>)
        .collect()
}

/// Runs extension `name` in-process (`forge_` prefix optional); None when no pack declares it.
pub fn run(
    opts: &Options,
    name: &str,
    ctx: &BuiltinCtx,
    check: &CheckCtx,
    args: &[String],
) -> Option<Report> {
    let name = name.strip_prefix("forge_").unwrap_or(name);
    let (_, f) = TABLE.iter().find(|(n, _)| *n == name)?;
    Some(extension(name, *f, &Arc::new(opts.clone())).call(ctx, check, args))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_declaration_has_its_code() {
        let mut declared: Vec<&str> = forge_packs::extension::builtin()
            .iter()
            .map(|e| e.name)
            .collect();
        declared.sort();
        let mut ours = super::names();
        ours.sort();
        assert_eq!(declared, ours);
    }
}
