//! The lines a change added, against its base copies as their formatters write them (08.13).

use std::collections::BTreeSet;

use forge_core::fs::{Content, Held};
use forge_core::ids::ToolId;
use forge_model::{ScopePath, UnitId};
use forge_packs::model::support::Formats;
use forge_tools::format::{Covering, Format as _, Formatters};

use super::Check;
use crate::change::{Change, Lines};
use crate::exec::Exec;

impl<'c> Check<'_, '_, 'c> {
    /// 08.13: each changed file with a base copy, where a `format` entry in effect has it, counts as added only the
    /// lines added against both its base copy and that copy formatted; a formatter that is missing, fails or prints
    /// nothing leaves the plain comparison.
    pub(super) fn formatted_added(&self, exec: &Exec<'_>, change: &Change) -> Vec<(String, Vec<Lines>)> {
        let with_base = change.existing.iter().filter(|p| change.in_base.contains(*p));
        with_base.filter_map(|path| self.formatted_lines(exec, change, path)).collect()
    }

    /// A changed file's added lines against its base copy as its formatters write it; `None` when they leave it as it is.
    fn formatted_lines(&self, exec: &Exec<'_>, change: &Change, path: &String) -> Option<(String, Vec<Lines>)> {
        let formatters = self.formatters_of(path);
        if formatters.is_empty() {
            return None;
        }
        // a symbolic link holds nothing to format
        let Some(Held::File(base)) = Content::read(&change.base_copy(path)?).held() else {
            return None;
        };
        let text = formatters.into_iter().fold(base.clone(), |text, (tool, unit)| {
            let unit = self.facts().units().get(unit).dir();
            let Ok(tool) = exec.tools.resolve(unit, tool) else { return text };
            let covers = Box::new(|_: &str| true);
            let covering = Covering { tool, dir: exec.unit_dir(unit), unit: unit.to_owned(), covers };
            Formatters::new(exec.catalog, exec.tools.runner(), vec![covering]).format(&text, path)
        });
        if text == base {
            return None;
        }
        let now = Content::read(&exec.root.join(path)).held()?;
        let against_formatted = crate::change::added_lines(Some(&text), now.bytes());
        let plain = change.added.get(path).cloned().unwrap_or_default();
        Some((path.clone(), crate::change::intersect(&plain, &against_formatted)))
    }

    /// The formatters that write `path` and can print it formatted, each with its unit.
    fn formatters_of(&self, path: &str) -> BTreeSet<(&'c ToolId, UnitId)> {
        let (facts, catalog) = (self.facts(), self.catalog());
        let prints = |tool: &ToolId| catalog.tool(tool).is_some_and(|t| t.formats(Formats::Stdin).is_some());
        let units = self.plan.rules().flat_map(|rule| &rule.units);
        let formatted = units.flat_map(|ru| ru.formatted(catalog).map(|(tool, scope)| (tool, scope, ru.unit)));
        let of_path =
            formatted.filter(|(tool, scope, _)| prints(tool) && scope.contains(facts, ScopePath::Repository(path)));
        of_path.map(|(tool, _, unit)| (tool, unit)).collect()
    }
}
