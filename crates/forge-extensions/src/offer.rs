//! The offers' code (§3.5): what a built-in pack's code makes of an offer where the generic
//! forms cannot say it, because the config is spread over several files with their own precedence
//! (pytest's settings) or is code (Vitest's, Jest's), and what it knows of the services the
//! project's code depends on (the Compose services).
//!
//! A pack declares its code in its `pack.yaml` (`offer_code: {actions, services}`). An action is
//! named by an offer step's key (`settings: {…}`): its code is the function of that name in the
//! pack's module ([`ActionFn`]), which reads the step's value with its own serde types and the
//! repository through [`Env`], and returns what it makes ([`Part`]: the files it writes, the
//! dependencies it adds, and their texts). A services code ([`ServicesFn`]) lists the services
//! the code depends on, for the offers' `when.services`, `{services}` and `add.services`. The
//! registries are built from the declarations at build time
//! ([`forge_packs::for_each_offer_action`], [`forge_packs::for_each_offer_services`]): a
//! declaration without its function does not compile.

use std::path::Path;

use forge_packs::model::ProjectConfig;
use forge_packs::offer::OfferStep;
use indexmap::IndexMap;

/// The repository as an offer reads it.
pub trait Env {
    /// The repository's root.
    fn base(&self) -> &Path;
    /// A file's text (relative to the root).
    fn read(&self, file: &str) -> Option<String>;
    /// Whether the rule is active.
    fn rule_active(&self, id: &str) -> bool;
    /// The dependencies the root declares in an ecosystem: name → version.
    fn declared(&self, ecosystem: &str) -> forge_detect::deps::Deps;
    /// The services the code depends on.
    fn services(&self) -> &[Service];
    /// The command of the first active pack of `with`.
    fn command(&self, with: &IndexMap<String, Vec<String>>) -> Option<Vec<String>>;
    /// A template beside the offer file.
    fn template(&self, name: &str) -> Option<Vec<u8>>;
}

/// A service the code depends on, and its kind (what its module is called: `postgres`; None: a
/// generic container).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub kind: Option<String>,
}

/// What an action does, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// A file written: `added` says what for the person (none: the file is created).
    Write {
        file: String,
        before: Option<String>,
        after: String,
        added: Option<String>,
        /// The edit made again on the file as it is when it runs, if an earlier step or offer
        /// changed it since `after` was made from it (a package manager's command adding
        /// dependencies to the same manifest); None: the file is only written as planned.
        redo: Option<Redo>,
    },
    /// Dependencies added with the package manager's command (`packages`: name, what the
    /// command is given); `failed`: what to do when it failed.
    Add {
        command: Vec<String>,
        packages: Vec<(String, String)>,
        failed: Option<String>,
    },
}

/// A write made again on the file's text when it runs (None: there is none); its new text, None:
/// nothing to add there any more, or a shape it no longer edits.
#[derive(Clone)]
pub struct Redo(pub std::rc::Rc<RedoFn>);

/// The edit itself: the file's text now (None: there is none) → its new text.
pub type RedoFn = dyn Fn(Option<&str>) -> Option<String>;

impl Redo {
    pub fn new(f: impl Fn(Option<&str>) -> Option<String> + 'static) -> Redo {
        Redo(std::rc::Rc::new(f))
    }
}

impl std::fmt::Debug for Redo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Redo")
    }
}

/// Two writes are the same whatever their redo: it is how the same edit is made again.
impl PartialEq for Redo {
    fn eq(&self, _: &Redo) -> bool {
        true
    }
}

impl Eq for Redo {}

/// What an action makes: the texts of what it does (one per edit, in order) and why, and its
/// edits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    pub what: Vec<String>,
    pub why: Vec<String>,
    pub edits: Vec<Edit>,
}

impl Part {
    /// Dependencies added: its edit and its `what`.
    pub fn add(&mut self, command: &[String], packages: &[(String, String)], failed: Option<&str>) {
        let names: Vec<String> = packages.iter().map(|(n, _)| n.clone()).collect();
        self.what.push(add_what(&names, command));
        self.edits.push(Edit::Add {
            command: command.to_vec(),
            packages: packages.to_vec(),
            failed: failed.map(str::to_owned),
        });
    }
}

/// What adding dependencies does, as the person reads it.
pub fn add_what(names: &[String], command: &[String]) -> String {
    format!("add {} with `{}`", and(names), command.join(" "))
}

/// A list for the person: `a`, `a and b`, `a, b and c`.
pub fn and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// An action's code: the repository, its step (the step's texts), and its value; None: nothing
/// to do here; Err: a value the action does not read.
pub type ActionFn = fn(&dyn Env, &OfferStep, &serde_json::Value) -> Result<Option<Part>, String>;

/// A services code: the repository and its forge.yaml → the services its code depends on.
pub type ServicesFn = fn(&Path, Option<&ProjectConfig>) -> Vec<Service>;

macro_rules! actions {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const ACTIONS: &[(&str, ActionFn)] = &[ $( ($name, crate::$($seg)::+::$f as ActionFn) ),* ];
    };
}

macro_rules! services_codes {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const SERVICES: &[(&str, ServicesFn)] = &[ $( ($name, crate::$($seg)::+::$f as ServicesFn) ),* ];
    };
}

forge_packs::for_each_offer_action!(actions);
forge_packs::for_each_offer_services!(services_codes);

/// The action called `name`.
pub fn action(name: &str) -> Option<ActionFn> {
    ACTIONS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// The services the code of the repository at `base` depends on: every services code's, in
/// order.
pub fn services(base: &Path, config: Option<&ProjectConfig>) -> Vec<Service> {
    SERVICES.iter().flat_map(|(_, f)| f(base, config)).collect()
}

/// An action's value, read with its serde type.
pub fn value<T: serde::de::DeserializeOwned>(v: &serde_json::Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}

/// The built-in offers' steps naming the action `name`: (offer, its value), for the actions'
/// tests.
#[cfg(test)]
pub(crate) fn builtin_steps(name: &str) -> Vec<(forge_packs::offer::Offer, serde_json::Value)> {
    let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
    set.packs
        .values()
        .flat_map(|p| &p.offers)
        .flat_map(|o| {
            o.steps
                .iter()
                .filter_map(move |s| s.action.get(name).map(|v| (o.clone(), v.clone())))
        })
        .collect()
}

/// Whether a built-in rule has this id.
#[cfg(test)]
pub(crate) fn builtin_rule(id: &str) -> bool {
    let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
    set.packs
        .values()
        .any(|p| p.rules.iter().any(|r| r.id == id))
}

#[cfg(test)]
mod tests {
    /// Each declared action and services code has its function, and no function is left
    /// undeclared.
    #[test]
    fn every_declaration_has_its_code() {
        for c in forge_packs::offer::builtin_code() {
            let found = match c.kind {
                "actions" => super::action(c.name).is_some(),
                _ => super::SERVICES.iter().any(|(n, _)| *n == c.name),
            };
            assert!(found, "{} {}", c.kind, c.name);
        }
        assert_eq!(
            super::ACTIONS.len() + super::SERVICES.len(),
            forge_packs::offer::builtin_code().len()
        );
    }
}
