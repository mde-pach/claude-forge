//! What one action of a setup does in a unit: its edits of the overlay, its commands, the packages it waits for.

use forge_core::relpath::{dir_of, join};
use forge_core::template::Template;
use forge_packs::model::data::EngineData;
use forge_packs::model::items::{Setup, SetupAction, SetupStep};
use forge_packs::model::setup::{ActionHole, AddLines, Line, LinesHole};
use forge_packs::model::values::FilePatterns;
use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};

use super::edit::with_values;
use super::overlay::Overlay;
use super::{Command, Deletion, Run, SetupRunner};
use crate::place::ArtifactPath;

/// `text` with the `missing` lines added at its end, an empty line before a comment.
fn with_lines(text: &str, missing: &[&Line]) -> String {
    let mut new = text.to_owned();
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    for line in missing {
        if line.is_comment() && !new.is_empty() {
            new.push('\n');
        }
        new.push_str(line.as_str());
        new.push('\n');
    }
    new
}

/// One action's edit of the overlay in a unit; the files it changed, or why it cannot be judged.
pub(super) struct Doing<'a, 'o> {
    pub(super) overlay: &'o mut Overlay<'a>,
    pub(super) unit: &'o str,
    pub(super) runner: &'o dyn SetupRunner,
    pub(super) unit_files: &'o dyn Fn(&FilePatterns) -> Vec<String>,
    pub(super) formats: &'o EngineData,
    /// What to say when what it does fails: its `failed` text, else what it does.
    pub(super) failed: &'o str,
    pub(super) changed: Vec<String>,
    pub(super) runs: Vec<Run>,
    /// The packages the setup needs that its units do not declare (05.82), each once.
    pub(super) waiting: &'o mut Vec<DevPackage>,
    /// Why, as an extension says it of each thing it adds (05.70).
    pub(super) whys: Vec<String>,
}

impl Doing<'_, '_> {
    fn put(&mut self, rel: String, text: String) -> Result<(), String> {
        if self.overlay.set(&rel, text, self.failed)? {
            self.changed.push(rel);
        }
        Ok(())
    }

    /// Deletes a file that is there, whatever it holds, after what the actions before it do (05.74).
    fn delete(&mut self, rel: String) -> Result<(), String> {
        if !self.overlay.exists(&rel) {
            return Ok(());
        }
        let path = ArtifactPath::base(&rel).map_err(|e| e.to_string())?;
        if let Some(was) = self.overlay.delete(&rel, &path)? {
            self.runs.push(Run::Delete(Deletion { path, was, failed: self.failed.to_owned() }));
        }
        self.changed.push(rel);
        Ok(())
    }

    /// Waits for the `packages` the unit does not declare, if any (05.82).
    fn need(&mut self, packages: &[DevPackage]) {
        for p in self.runner.missing_packages(self.unit, packages) {
            if !self.waiting.contains(&p) {
                self.waiting.push(p);
            }
        }
    }

    /// The file `lines` adds to, for each file of `each`, else the unit's one: the first of the names that exists,
    /// else the last (05.93).
    fn lines_files(&self, e: &AddLines) -> Vec<String> {
        let first = |names: Vec<String>| names.iter().find(|n| self.overlay.exists(n)).or(names.last()).cloned();
        let Some(each) = &e.each else {
            return first(e.file.iter().filter_map(|f| join(self.unit, f.as_str())).collect()).into_iter().collect();
        };
        let name = |path: &String| {
            let dir = match dir_of(path) {
                "" => String::new(),
                d => format!("{d}/"),
            };
            let filled = |t: &Template<LinesHole>| {
                t.fill(|hole| match hole {
                    LinesHole::Path => path.as_str().into(),
                    LinesHole::Dir => dir.as_str().into(),
                })
            };
            first(e.file.iter().map(filled).collect())
        };
        (self.unit_files)(each).iter().filter_map(name).collect()
    }

    /// The lines each file lacks, added, but to a file that holds what `not` says.
    fn lines(&mut self, e: &AddLines) -> Result<(), String> {
        for file in self.lines_files(e) {
            let text = self.overlay.get(&file)?.unwrap_or_default();
            let missing = e.missing(&text);
            let document = || self.formats.format_of(&file).ok()?.parse(&text).ok();
            if !missing.is_empty() && !e.not.iter().any(|test| test.holds(&text, &document)) {
                self.put(file, with_lines(&text, &missing))?;
            }
        }
        Ok(())
    }

    /// Does what the action's `step` says.
    pub(super) fn step(&mut self, setup: &Setup, step: &SetupStep) -> Result<(), String> {
        let unit = self.unit;
        let at = |rel: &str| join(unit, rel).ok_or_else(|| format!("{rel} is not a path in the repository"));
        match step {
            SetupStep::Set(set) => {
                let file = at(&set.file)?;
                let before = self.overlay.get(&file)?;
                if let Some(edit) = with_values(set, before.as_deref()).map_err(|e| format!("{file}: {e}"))? {
                    self.put(file, edit.text)?;
                }
            }
            SetupStep::Lines(e) => self.lines(e)?,
            SetupStep::AddTool(tool) => {
                let package = setup.adds_to.as_ref().and_then(|to| self.runner.tool_package(&to.ecosystem, tool));
                self.need(&package.into_iter().collect::<Vec<_>>());
            }
            SetupStep::AddPackage(package) => {
                self.need(&[package.into()]);
            }
            SetupStep::Create(path) => {
                let file = at(path)?;
                if !self.overlay.exists(&file) {
                    let text = setup.templates.get(path).ok_or_else(|| format!("no {path} beside setup.yaml"))?;
                    self.put(file, text.clone())?;
                }
            }
            SetupStep::Operation { tool, op } => {
                let (unit, failed) = (unit.to_owned(), self.failed.to_owned());
                self.runs.push(Run::Command(Command { unit, tool: tool.clone(), op: op.clone(), failed }));
            }
            SetupStep::Delete(path) => self.delete(at(path)?)?,
            SetupStep::Extension { code, value } => match self.runner.extension(setup, code, unit, value) {
                SetupResponse::NothingToDo => {}
                SetupResponse::Failed(why) => return Err(why),
                SetupResponse::Proposed { edits, packages, whys } => {
                    for e in edits {
                        match e {
                            FileEdit::Write { path, content } => self.put(at(&path)?, content)?,
                            FileEdit::Delete { path } => self.delete(at(&path)?)?,
                        }
                    }
                    self.need(&packages);
                    self.whys.extend(whys);
                }
            },
        }
        Ok(())
    }
}

/// What to say when `action` fails (05.75): its `failed` text, else what it does; the files it changes are not known
/// then, but for the one it names.
pub(super) fn failed_text(action: &SetupAction) -> String {
    let file = action.step.set().map_or("the files it changes", |set| set.file.as_str());
    action.failed.as_ref().unwrap_or(&action.what).fill(|ActionHole::Files| file.into())
}
