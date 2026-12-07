//! Command models (spec 06 Formats, `commands/<cmd>.yaml`), as forge-packs reads them, found by command name.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use forge_core::ids::CommandId;
use forge_packs::Catalog;
pub use forge_packs::model::command::{
    Alone, Command, Declared, Does, Exec, Initializer, Installed, Manager, OptionClass, Options, Runs, Stdin,
    Subcommand, Wrapper,
};

use crate::error::GuardError;

/// Every command model, by command name and alias.
#[derive(Debug, Clone, Default)]
pub struct CommandModels {
    models: BTreeMap<CommandId, Arc<Command>>,
    names: HashMap<String, CommandId>,
}

impl CommandModels {
    /// No model: every command is read by the shell grammar alone.
    pub fn none() -> CommandModels {
        CommandModels::default()
    }

    /// The command models of a catalog.
    pub fn from_catalog(catalog: &Catalog) -> Result<CommandModels, GuardError> {
        CommandModels::new(catalog.commands().map(|m| (m.id.clone(), m.model.clone())))
    }

    /// The command models, each with its command name (spec 06 Formats).
    pub fn new(models: impl IntoIterator<Item = (CommandId, Command)>) -> Result<CommandModels, GuardError> {
        let mut out = CommandModels::default();
        for (id, model) in models {
            out.models.insert(id, Arc::new(model));
        }
        // A model's own name wins over another's alias.
        for id in out.models.keys() {
            out.names.insert(id.as_str().to_owned(), id.clone());
        }
        for (id, m) in &out.models {
            for a in &m.aliases {
                match out.names.get(a) {
                    Some(prev) if prev.as_str() == a => {}
                    Some(prev) => {
                        return Err(GuardError::Alias { name: a.clone(), first: prev.clone(), second: id.clone() });
                    }
                    None => {
                        out.names.insert(a.clone(), id.clone());
                    }
                }
            }
        }
        Ok(out)
    }

    /// The model of the command `name` (a basename): by name or alias, else, for a versioned model, by the name
    /// without its version (`python3.12`, `pip3`; 04.103).
    pub fn get(&self, name: &str) -> Option<&Command> {
        self.exact(name).or_else(|| self.versioned_base(name).and_then(|b| self.exact(b)))
    }

    /// The name of the versioned command `name` is a versioned name of (`python` for `python3.12`, 04.103); `None`
    /// when `name` is itself a model's name or no versioned model has it.
    pub fn versioned_base<'n>(&self, name: &'n str) -> Option<&'n str> {
        if self.exact(name).is_some() {
            return None;
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        (!base.is_empty() && base != name).then_some(base).filter(|b| self.exact(b).is_some_and(|m| m.versioned))
    }

    fn exact(&self, name: &str) -> Option<&Command> {
        self.names.get(name).and_then(|id| self.models.get(id)).map(Arc::as_ref)
    }

    /// Every model with its command name, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&CommandId, &Command)> {
        self.models.iter().map(|(id, m)| (id, m.as_ref()))
    }

    /// The models that are a manager of `fact` or declare dependencies for it, in name order.
    pub fn managing<'a>(
        &'a self,
        fact: &'a forge_packs::ids::FactName,
    ) -> impl Iterator<Item = (&'a CommandId, &'a Command)> + 'a {
        self.iter().filter(move |(_, m)| {
            m.manager.as_ref().is_some_and(|x| &x.fact == fact) || m.declared.iter().any(|d| &d.fact == fact)
        })
    }
}
