//! Audits (06.104–06.113), run by `forge status` and `forge explain` at project level: whether each active rule's
//! tool, as the project configures it, reports what the rule expects. The tests are written inside the unit, next
//! to its config, under names unique to this audit, and removed once all ran; forge-tools' `audit::judge` decides.
//!
//! Processes, for a tool in a unit: one that prints its config per file asked about (rules share it: a rule asks about
//! a file another asked about, when it judges that file), none where the config is read through the dialect; then one
//! per test of each rule whose codes that config does not switch off.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use forge_core::ids::{RuleId, ToolId};
use forge_core::world::World;
use forge_project::model::{ProjectFacts, RuleInUnit, UnitId};
use forge_project::packs::ids::OpName;
use forge_project::packs::model::items::{Rule, RuleCase, ToolCheck};
use forge_project::packs::model::tool_audit::{ExampleFileHole, ExampleTextHole};
use forge_tools::audit::{Audit, AuditStatus, Example, Expect, Expected, RunsWith, TestRun, judge};
use forge_tools::config::{
    self,
    says::{LayerSays, unstated_text},
};
use forge_tools::ops::{BoundOp, OpCall, OpInputs, OpOutcome, bind, code_on_release};
use forge_tools::read::{Hit, Locating, ReadContext, read_items};
use forge_tools::{ToolTable, UnitView};
use rayon::iter::{IntoParallelIterator as _, IntoParallelRefIterator as _, ParallelIterator as _};

use crate::analysis::Analysis;
use crate::wiring::FactsUnits;

/// The audit of each active rule's tool enforcement, over every unit where the tool applies (06.105, 06.113): the
/// first unit's that is not `satisfied`, else `satisfied`.
pub(crate) type Audits = BTreeMap<(RuleId, ToolId), AuditStatus>;

/// Runs the audits of `a`'s plan (project level only, 06.104).
pub(crate) fn run(a: &Analysis<'_, '_, '_>) -> Audits {
    let mut out = Audits::new();
    if a.opened.root().is_none() {
        return out;
    }
    let facts = a.plan.facts();
    let auditor = Auditor {
        facts,
        root: a.opened.base(),
        tools: a.tools,
        units: a.runner.units,
        world: a.ctx.world,
        written: Mutex::default(),
    };
    let mut audited = Vec::new();
    for r in a.plan.rules().filter(|r| r.is_active()) {
        for (i, e) in r.rule.enforce.iter().enumerate() {
            let Some(t) = e.tool_check() else { continue };
            let here = r.units.iter().filter_map(|u| Some((u, u.enforcements.get(i)?.codes_on()?)));
            audited.push((r.rule, t, here.collect::<Vec<_>>()));
        }
    }
    let configs = auditor.configs(&audited);
    // Each audit runs its tool on its own files: they all run at once.
    let statuses: Vec<_> = audited.par_iter().map(|(rule, t, units)| auditor.rule(rule, t, units, &configs)).collect();
    for ((rule, t, _), status) in audited.iter().zip(statuses) {
        if let Some(status) = status {
            out.insert((rule.id.clone(), t.tool.clone()), status);
        }
    }
    out
}

struct Auditor<'a, 'c> {
    facts: &'a ProjectFacts<'c>,
    root: &'a Path,
    tools: &'a ToolTable<'a>,
    units: &'a FactsUnits,
    /// This machine, which names the files audits write (audits run at once, in the same directories).
    world: &'a World,
    /// The files written for the tests: they go with the auditor, as a tool that walks the project while another
    /// audit removes its files fails on them.
    written: Mutex<Vec<Written>>,
}

/// A unit where a rule's tool enforcement is in effect, and the codes it switches on there.
type Here<'a, 'c> = (&'a RuleInUnit<'c>, Vec<String>);

/// The config each tool runs with in a unit, for a file of it; one that says nothing is not there.
type Configs = BTreeMap<(ToolId, UnitId, String), RunsWith>;

/// One rule's tool enforcement under audit in a unit.
struct Subject<'a> {
    rule: &'a Rule,
    t: &'a ToolCheck,
    audit: &'a Audit,
    unit: UnitId,
    /// The codes on there.
    codes: &'a [String],
    /// What the tool runs with, for the rule's files.
    config: Option<&'a RunsWith>,
}

impl<'c> Auditor<'_, 'c> {
    /// The rule's audit of `t`; `None` when the tool applies in none of its units (06.105: not audited).
    fn rule(&self, rule: &Rule, t: &ToolCheck, units: &[Here<'_, 'c>], configs: &Configs) -> Option<AuditStatus> {
        let Some(audit) = self.tools.specs().get(&t.tool).and_then(|spec| spec.audit.as_ref()) else {
            return Some(AuditStatus::Unavailable(format!("{} cannot be audited", t.tool)));
        };
        let applies = units.iter().filter(|(u, _)| self.applies(audit, u.unit));
        let status = |(u, codes): &Here<'_, 'c>| {
            let mut asked = configs.range((t.tool.clone(), u.unit, String::new())..);
            let of_unit = asked.by_ref().take_while(|((tool, unit, _), _)| *tool == t.tool && *unit == u.unit);
            let config = of_unit.into_iter().find(|((_, _, file), _)| u.judges(self.facts, file)).map(|(_, c)| c);
            self.unit(&Subject { rule, t, audit, unit: u.unit, codes, config })
        };
        applies.map(status).max()
    }

    /// What the tools run with, for a file of each rule in each unit (06.108).
    fn configs(&self, audited: &[(&Rule, &ToolCheck, Vec<Here<'_, 'c>>)]) -> Configs {
        let mut asked: Vec<(ToolId, UnitId, String)> = Vec::new();
        for (_, t, units) in audited {
            let Some(audit) = self.tools.specs().get(&t.tool).and_then(|spec| spec.audit.as_ref()) else { continue };
            for (u, _) in units.iter().filter(|(u, _)| audit.effective.is_some() && self.applies(audit, u.unit)) {
                let shared = |(tool, unit, file): &(ToolId, UnitId, String)| {
                    *tool == t.tool && *unit == u.unit && u.judges(self.facts, file)
                };
                if asked.iter().any(shared) {
                    continue;
                }
                asked.extend(u.scope.first_file(self.facts).map(|file| (t.tool.clone(), u.unit, file)));
            }
        }
        let read = asked.into_par_iter().filter_map(|at| self.config(&at.0, at.1, &at.2).map(|config| (at, config)));
        read.collect()
    }

    /// The config `tool` runs with in `unit` for `file`: printed by `effective.op`, else, for a release that prints
    /// none, read through the dialect.
    fn config(&self, tool: &ToolId, unit: UnitId, file: &str) -> Option<RunsWith> {
        let eff = self.tools.specs().get(tool)?.audit.as_ref()?.effective.clone()?;
        let (dir, cwd) = self.dir(unit);
        let view: &dyn UnitView = self.units.at(&dir);
        if let Some(op) = &eff.op
            && let Ok(bound) = self.bind(view, tool, op.clone())
        {
            let inputs = OpInputs {
                files: vec![self.root.join(file).to_string_lossy().into_owned()],
                cwd: Some(cwd),
                unit: Some(dir),
                ..OpInputs::default()
            };
            // an operation that gave no output says nothing of the config (the one mapping outside a rule run)
            return RunsWith::printed(&eff, &bound.run(&self.tools.runner(), &inputs).output().ok()?);
        }
        let bound = self.bind(view, tool, self.tools.specs().get(tool)?.audit.as_ref()?.op.clone()).ok()?;
        config::stated(bound.spec(), self.root, &dir).map(RunsWith::Stated)
    }

    /// A unit's directory, repository-relative and on disk.
    fn dir(&self, unit: UnitId) -> (String, PathBuf) {
        let dir = self.facts.units().get(unit).dir().to_owned();
        let on_disk = if dir.is_empty() { self.root.to_path_buf() } else { self.root.join(&dir) };
        (dir, on_disk)
    }

    /// Whether the tool applies in the unit (06.105): it configures the tool, or is a plain-sources unit, or
    /// depends on the tool's package.
    fn applies(&self, audit: &Audit, unit: UnitId) -> bool {
        audit.applies.applies(self.facts.units().get(unit).files(), |eco, pkg| self.facts.depends_on(unit, eco, pkg))
    }

    fn bind(&self, view: &dyn UnitView, tool: &ToolId, op: OpName) -> Result<BoundOp, AuditStatus> {
        self.bind_with(view, tool, op, Vec::new())
    }

    fn bind_with(
        &self,
        view: &dyn UnitView,
        tool: &ToolId,
        op: OpName,
        args: Vec<String>,
    ) -> Result<BoundOp, AuditStatus> {
        bind(self.tools, view, &OpCall { tool: tool.clone(), op, args }).map_err(|r| AuditStatus::of_refusal(&r))
    }

    fn unit(&self, s: &Subject<'_>) -> AuditStatus {
        self.audit(s).unwrap_or_else(|status| status)
    }

    /// The audit of `s`; `Err`: its status when it cannot get as far as its tests.
    fn audit(&self, s: &Subject<'_>) -> Result<AuditStatus, AuditStatus> {
        let (dir, cwd) = self.dir(s.unit);
        let bound = self.bind(self.units.at(&dir), &s.t.tool, s.audit.op.clone())?;
        // Each code as this release names it (06.54); one it does not have yet makes the audit unavailable (06.52,
        // 06.107).
        let names = s.codes.iter().map(|c| code_on_release(bound.spec(), c, bound.version()));
        let codes: Vec<String> = names.collect::<Result<_, _>>().map_err(|r| AuditStatus::of_refusal(&r))?;
        let effective = s.audit.effective.as_ref().zip(s.config);
        let effective = effective.and_then(|(eff, config)| config.judge(eff, &codes, &s.t.tool));
        if let Some(status @ AuditStatus::Unsatisfied(_)) = effective {
            return Ok(status);
        }
        let runs = self.runs(s, &bound, &codes, (&dir, &cwd))?;
        Ok(judge(&Expected { tool: &s.t.tool, text: &codes.join(", "), codes: &codes }, effective, &runs))
    }

    /// The rule's tests handed to the tool in the unit (06.109), each one's hits read (06.110). `Err`: the audit's
    /// status when it cannot get that far.
    fn runs(
        &self,
        s: &Subject<'_>,
        bound: &BoundOp,
        codes: &[String],
        (dir, cwd): (&str, &Path),
    ) -> Result<Vec<TestRun>, AuditStatus> {
        let Subject { rule, t, audit, .. } = *s;
        let view: &dyn UnitView = self.units.at(dir);
        let tests = &rule.tests;
        let cases = tests.matching.iter().map(|c| (Expect::Match, c));
        let cases = cases.chain(tests.not_matching.iter().map(|c| (Expect::NoMatch, c)));
        // A test's file has the extension of the case's file, else of its language's example.
        let language = rule.scope.language.as_ref().and_then(|l| self.facts.catalog().ecosystems().languages.get(l));
        let example = language.and_then(|l| l.example.clone()).map(|e| format!(".{e}")).unwrap_or_default();
        let ext = |case: &RuleCase| {
            let file = match case {
                RuleCase::Text { path, .. } => Some(path),
                RuleCase::Fixture { files, .. } => files.keys().next(),
            };
            file.and_then(|f| Path::new(f).extension()).map_or_else(|| example.clone(), |e| format!(".{}", e.display()))
        };
        // Each case gets its own files and its own binding (a `config` example is named by the config file Forge
        // wrote, the operation's argument, 06.109); the tool then runs on every case at once, and each run is read
        // in the cases' order.
        let mut prepared = Vec::new();
        for (expect, case) in cases {
            let mut written = Written::of(cwd, audit, case, &self.file_name(&ext(case)));
            if !bound.decl().takes_files() {
                written.args.append(&mut written.files);
            }
            let (args, files, stdin) =
                (std::mem::take(&mut written.args), std::mem::take(&mut written.files), written.stdin.take());
            self.written.lock().unwrap_or_else(PoisonError::into_inner).push(written);
            let case_bound =
                if args.is_empty() { None } else { Some(self.bind_with(view, &t.tool, bound.op().clone(), args)?) };
            let inputs = OpInputs {
                files,
                stdin,
                cwd: Some(cwd.to_path_buf()),
                unit: Some(dir.to_owned()),
                ..OpInputs::default()
            };
            prepared.push((expect, case, case_bound, inputs));
        }
        let runner = self.tools.runner();
        let outcomes: Vec<_> = prepared
            .par_iter()
            .map(|(_, _, case_bound, inputs)| case_bound.as_ref().unwrap_or(bound).run(&runner, inputs))
            .collect();
        let mut runs = Vec::new();
        for ((expect, case, ..), outcome) in prepared.into_iter().zip(outcomes) {
            runs.push(TestRun { text: case_text(case), expect, hits: self.hits(s, codes, dir, outcome)? });
        }
        Ok(runs)
    }

    /// The name of a file of an audit, ending as `ext`.
    fn file_name(&self, ext: &str) -> String {
        format!("forge_audit_{}{ext}", self.world.unique_name())
    }

    /// The hits of one case's run, read as the audit's report says (06.110). `Err`: the audit's status when the run
    /// failed, its output cannot be read, or a hit says to skip the audit.
    fn hits(&self, s: &Subject<'_>, codes: &[String], dir: &str, outcome: OpOutcome) -> Result<Vec<Hit>, AuditStatus> {
        let (t, audit) = (s.t, s.audit);
        let out = AuditStatus::of_outcome(outcome)?;
        let ctx = ReadContext {
            tool: &t.tool,
            root: self.root,
            copies: &[],
            scratch: None,
            dir: (!dir.is_empty()).then_some(dir),
            file: None,
            report: None,
            diagnostics: None,
            errors: None,
        };
        let status = out.code().unwrap_or(-1);
        let mut hits = read_items(&audit.report.read, Locating::default(), &out.stdout, status, &ctx)
            .map_err(|_| AuditStatus::unreadable(&t.tool, &out.both()))?;
        let layer = LayerSays::take(&mut hits);
        if let Some((lack, codes)) = layer.unstated(|code| codes.iter().any(|c| c == code)).pop_first() {
            return Err(AuditStatus::Unsatisfied(unstated_text(t.tool.as_str(), lack, &codes)));
        }
        match hits.iter().find_map(|h| forge_tools::audit::skip_for(&audit.report, h)) {
            Some(says) => Err(AuditStatus::Skipped(says)),
            None => Ok(hits),
        }
    }
}

/// A test's text as the audit line shows it.
fn case_text(case: &RuleCase) -> String {
    match case {
        RuleCase::Text { text, .. } => text.clone(),
        RuleCase::Fixture { files, .. } => files.values().next().cloned().unwrap_or_default(),
    }
}

/// A test handed to the tool (06.109): the files written for it, removed when dropped.
struct Written {
    files: Vec<String>,
    /// The operation's arguments: a `config` example's config file.
    args: Vec<String>,
    stdin: Option<Vec<u8>>,
    written: Vec<PathBuf>,
}

impl Written {
    fn of(cwd: &Path, audit: &Audit, case: &RuleCase, name: &str) -> Written {
        let mut w = Written { files: Vec::new(), args: Vec::new(), stdin: None, written: Vec::new() };
        let text = case_text(case);
        match (&audit.example, case) {
            (Example::Stdin, _) => {
                w.files.push(cwd.join(name).to_string_lossy().into_owned());
                w.stdin = Some(text.into_bytes());
            }
            (Example::Files, RuleCase::Fixture { files, .. }) => {
                let dir = cwd.join(Path::new(name).with_extension(""));
                for (path, content) in files {
                    let at = dir.join(path);
                    w.write(&at, content);
                    w.files.push(at.to_string_lossy().into_owned());
                }
                w.written.push(dir);
            }
            (Example::Config { file, text: config }, _) => {
                let at = cwd.join(name);
                w.write(&at, &text);
                let shown = at.to_string_lossy().into_owned();
                let stem = Path::new(name).file_stem().unwrap_or_default();
                let config_at = cwd.join(file.fill(|ExampleFileHole::Stem| stem.to_string_lossy()));
                // The project's own file of that name is never overwritten.
                if !config_at.exists() {
                    w.write(&config_at, &config.fill(|ExampleTextHole::File| shown.as_str().into()));
                }
                w.args.push(config_at.to_string_lossy().into_owned());
            }
            (Example::File | Example::Files, _) => {
                let at = cwd.join(name);
                w.write(&at, &text);
                w.files.push(at.to_string_lossy().into_owned());
            }
        }
        w
    }

    fn write(&mut self, at: &Path, content: &str) {
        if let Some(dir) = at.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::write(at, content).is_ok() {
            self.written.push(at.to_path_buf());
        }
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        for p in self.written.iter().rev() {
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(p);
            } else {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}
