//! The lines a change added, against its base copies as their formatters write them (08.13).

use forge_core::fs::{Content, Held};
use forge_model::ScopePath;
use forge_packs::model::items::{Action, Enforcement};

use super::Check;
use crate::change::{Change, Lines};
use crate::exec::{self, Codes, Exec, Job, Reads, UnitData, Work};
use crate::outcome::Part;
use crate::policy::Step;

impl<'c> Check<'_, '_, 'c> {
    /// 08.13: each changed file with a base copy, where a `run` in its scope has `format_stdin`, counts as added
    /// only the lines added against both its base copy and that copy formatted by the filter(s); a filter that is
    /// missing, fails or prints nothing leaves the plain comparison.
    pub(super) fn formatted_added(&self, exec: &Exec<'_>, change: &Change) -> Vec<(String, Vec<Lines>)> {
        let with_base = change.existing.iter().filter(|p| change.in_base.contains(*p));
        with_base.filter_map(|path| self.formatted_lines(exec, change, path)).collect()
    }

    /// A changed file's added lines against its base copy as the filters of the `run`s in its scope write it; `None`
    /// when it has no filter, or one fails.
    fn formatted_lines(&self, exec: &Exec<'_>, change: &Change, path: &String) -> Option<(String, Vec<Lines>)> {
        let filters = self.format_filters(path);
        if filters.is_empty() {
            return None;
        }
        // a symbolic link holds nothing to format
        let Some(Held::File(mut text)) = Content::read(&change.base_copy(path)?).held() else {
            return None;
        };
        for (job, action) in &filters {
            text = exec::filter::format_copy(exec, job, action, path, &text)?;
        }
        let now = Content::read(&exec.root.join(path)).held()?;
        let against_formatted = crate::change::added_lines(Some(&text), now.bytes());
        let plain = change.added.get(path).cloned().unwrap_or_default();
        Some((path.clone(), crate::change::intersect(&plain, &against_formatted)))
    }

    /// The `format_stdin` filters of the `run`s whose scope holds `path`, each with the job it runs as.
    fn format_filters(&self, path: &str) -> Vec<(Job<'c>, &'c Action)> {
        let facts = self.facts();
        let mut filters = Vec::new();
        for pr in self.plan.rules() {
            let runs = pr.rule.enforce.iter().filter_map(Enforcement::run);
            let filtering: Vec<_> = runs.filter_map(|r| Some((r, r.format_stdin.as_ref()?))).collect();
            for ru in pr.units.iter().filter(|u| u.scope.contains(facts, ScopePath::Repository(path))) {
                for (r, action) in &filtering {
                    let job = Job {
                        rule: pr.rule,
                        unit: UnitData { dir: facts.units().get(ru.unit).dir().to_owned(), ..UnitData::default() },
                        part: Part::Fix,
                        step: Step::Phase(r.phase),
                        work: Work::Decided,
                        files: vec![path.to_owned()],
                        codes: Codes::Every,
                        reads: Reads::First,
                        shared: None,
                    };
                    filters.push((job, *action));
                }
            }
        }
        filters
    }
}
