//! Audits (06.104–06.113), run by `forge status` and `forge explain` at project level: whether each active rule's
//! tool, as the project configures it, reports what the rule expects. The tests are written inside the unit, each in the
//! directory its pack writes it in, under names unique to this audit, and removed once all ran, or when a signal stops
//! the command; forge-tools' `audit::judge` decides.
//!
//! Processes, for a tool in a unit: one that prints its config per place a rule's test is written at (rules whose tests
//! are written at one place share it), none where the config is read through the dialect; then one per test of each
//! rule whose codes that config does not switch off.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use forge_core::ids::{RuleId, ToolId};
use forge_core::relpath::{ancestors, dir_of, join, under, within};
use forge_core::world::World;
use forge_core::world::interrupt::{Finish, requested};
use forge_project::model::{Plan, ProjectFacts, RuleInUnit, UnitId};
use forge_project::packs::ids::OpName;
use forge_project::packs::model::items::{Rule, RuleCase, ToolCheck};
use forge_project::packs::model::support::{Operation, Tool};
use forge_project::packs::model::tool_audit::{ExampleConfig, ExampleFileHole, ExampleTextHole};
use forge_tools::audit::{Audit, AuditStatus, Expect, Expected, RunsWith, TestRun, judge};
use forge_tools::config::{
    self,
    says::{LayerSays, unstated_text},
};
use forge_tools::ops::{BoundOp, OpCall, OpInputs, OpOutcome, bind, code_on_release};
use forge_tools::read::{Hit, ReadContext, ReadOutcome};
use forge_tools::{ToolTable, UnitView};
use rayon::iter::{IntoParallelIterator as _, IntoParallelRefIterator as _, ParallelIterator as _};

use crate::analysis::Analysis;
use crate::wiring::FactsUnits;

/// The audit of each active rule's tool enforcement, over every unit where the tool applies (06.105, 06.113): the
/// first unit's that is not `satisfied`, else `satisfied`.
pub(crate) type Audits = BTreeMap<(RuleId, ToolId), AuditStatus>;

/// Runs the audits of `a`'s plan (project level only, 06.104).
pub(crate) fn run(a: &Analysis<'_, '_>) -> Audits {
    let mut out = Audits::new();
    if a.opened.root().is_none() {
        return out;
    }
    // held until the auditor removed its files: a signal ends the process after that
    let _signals = Finish::start(a.level.ctx.world);
    let facts = a.level.plan.facts();
    let auditor = Auditor {
        plan: a.level.plan,
        facts,
        root: a.opened.base(),
        tools: a.level.tools,
        units: a.level.units,
        world: a.level.ctx.world,
        written: Mutex::default(),
    };
    let mut audited = Vec::new();
    for r in a.level.plan.rules().filter(|r| r.is_active()) {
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
    plan: &'a Plan<'a, 'c>,
    facts: &'a ProjectFacts<'c>,
    root: &'a Path,
    tools: &'a ToolTable<'a>,
    units: &'a FactsUnits<'a>,
    /// This machine, which names the files audits write (audits run at once, in the same directories).
    world: &'a World,
    /// The files written for the tests: they go with the auditor, as a tool that walks the project while another
    /// audit removes its files fails on them.
    written: Mutex<Written>,
}

/// A unit where a rule's tool enforcement is in effect, and the codes it switches on there.
type Here<'a, 'c> = (&'a RuleInUnit<'c>, Vec<String>);

/// A tool in a unit, and the place there of the file its config is asked for.
type Asked = (ToolId, UnitId, String);

/// The config each tool runs with in a unit, for a place of it; one that says nothing is not there.
type Configs = BTreeMap<Asked, RunsWith>;

/// One rule's tool enforcement under audit in a unit.
struct Subject<'a, 'c> {
    rule: &'a Rule,
    t: &'a ToolCheck,
    tool: &'a Tool,
    audit: &'a Audit,
    here: &'a RuleInUnit<'c>,
    /// The codes on there.
    codes: &'a [String],
    /// What the tool runs with, where the rule's test is written.
    config: Option<&'a RunsWith>,
}

impl<'c> Auditor<'_, 'c> {
    /// The rule's audit of `t`; `None` when the tool applies in none of its units (06.105: not audited).
    fn rule(&self, rule: &Rule, t: &ToolCheck, units: &[Here<'_, 'c>], configs: &Configs) -> Option<AuditStatus> {
        let Some((tool, audit)) = self.audited(&t.tool) else {
            return Some(AuditStatus::Unavailable(format!("{} cannot be audited", t.tool)));
        };
        let applies = units.iter().filter(|(u, _)| self.plan.applies(tool, u.unit));
        let status = |&(here, ref codes): &Here<'_, 'c>| {
            let place = self.place(rule, (tool, audit), here);
            let config = place.and_then(|(at, _)| configs.get(&(t.tool.clone(), here.unit, at)));
            self.unit(&Subject { rule, t, tool, audit, here, codes, config })
        };
        applies.map(status).max()
    }

    /// The tool's file, and its audit.
    fn audited(&self, tool: &ToolId) -> Option<(&Tool, &Audit)> {
        let spec: &Tool = self.tools.catalog().tool(tool)?;
        Some((spec, spec.audit.as_ref()?))
    }

    /// What the tools run with, where each rule's test is written in each unit (06.108).
    fn configs(&self, audited: &[(&Rule, &ToolCheck, Vec<Here<'_, 'c>>)]) -> Configs {
        let mut asked: BTreeMap<Asked, &str> = BTreeMap::new();
        for (rule, t, units) in audited {
            let Some(audited) = self.audited(&t.tool) else { continue };
            if audited.0.config.as_ref().is_none_or(|c| c.codes.is_empty()) {
                continue;
            }
            for (u, _) in units.iter().filter(|(u, _)| self.plan.applies(audited.0, u.unit)) {
                asked.extend(self.place(rule, audited, u).map(|(at, text)| ((t.tool.clone(), u.unit, at), text)));
            }
        }
        let read = asked.into_par_iter().filter_map(|(at, text)| {
            let config = self.config(&at, text)?;
            Some((at, config))
        });
        read.collect()
    }

    /// The place in the unit of the file a rule is audited on, and its text: of its first `match` test (else its first
    /// `no_match` one), the first file it judges there. A place has [`UNIQUE`] where a written file has its own name.
    fn place<'r>(&self, rule: &'r Rule, audited: (&Tool, &Audit), u: &RuleInUnit<'c>) -> Option<(String, &'r str)> {
        let case = rule.tests.matching.iter().chain(&rule.tests.not_matching).next()?;
        let files = self.placed(rule, audited, case, UNIQUE);
        files.iter().find(|(at, _)| self.judges(u, at)).or(files.first()).cloned()
    }

    /// Whether the rule judges the file at `place` in the unit.
    fn judges(&self, u: &RuleInUnit<'c>, place: &str) -> bool {
        join(self.facts.units().get(u.unit).dir(), place).is_some_and(|path| u.judges(self.facts, &path))
    }

    /// Where a test's files are written in the unit, and their texts (06.109): in the directory its pack writes them
    /// in, so that what a config says of that directory holds for them. A fixture's files are in a directory `unique` of
    /// their own there, under their own names; a text, or what an operation reads on standard input, is one file, named
    /// `unique`.
    fn placed<'r>(
        &self,
        rule: &Rule,
        (tool, audit): (&Tool, &Audit),
        case: &'r RuleCase,
        unique: &str,
    ) -> Vec<(String, &'r str)> {
        let files: Vec<(&str, &str)> = match case {
            RuleCase::Text { path, text } => vec![(path, text)],
            RuleCase::Fixture { files, .. } => files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect(),
        };
        let below = |dir: &str, name: &str| if dir.is_empty() { name.to_owned() } else { format!("{dir}/{name}") };
        if let (false, RuleCase::Fixture { .. }) = (reads_stdin(tool, audit), case) {
            let dir = common_dir(files.iter().map(|(p, _)| *p));
            let own = below(dir, unique);
            return files.into_iter().map(|(p, t)| (below(&own, within(dir, p).unwrap_or(p)), t)).collect();
        }
        // named with the extension of the test's file, else its language's usual one
        let language = rule.scope.language.as_ref().and_then(|l| self.facts.catalog().ecosystems().languages.get(l));
        let usual = || language.and_then(|l| l.usual_extension().map(str::to_owned));
        let file = files.into_iter().next().map(|(path, text)| {
            let ext = Path::new(path).extension().map(|e| e.to_string_lossy().into_owned()).or_else(usual);
            (below(dir_of(path), &format!("{unique}{}", ext.map(|e| format!(".{e}")).unwrap_or_default())), text)
        });
        file.into_iter().collect()
    }

    /// The config `tool` runs with in `unit` for the file at `place`: printed by the operation of `config.shown_by`, a
    /// file of `text` being there, else, for a release that prints none, read through the dialect.
    fn config(&self, (tool, unit, place): &Asked, text: &str) -> Option<RunsWith> {
        let (spec, audit) = self.audited(tool)?;
        let (dir, cwd) = self.dir(*unit);
        let view: &dyn UnitView = self.units.at(&dir);
        if let Some(shown_by) = &spec.config.as_ref()?.shown_by
            && let Ok(bound) = self.bind(view, tool, shown_by.clone())
        {
            let file = self.write(&cwd, &place.replacen(UNIQUE, &self.unique(), 1), text);
            let inputs = OpInputs { files: vec![file], cwd: Some(cwd), unit: Some(dir), ..OpInputs::default() };
            if requested() {
                return None;
            }
            // an operation that gave no output says nothing of the config (the one mapping outside a rule run)
            let out = bound.run(&self.tools.runner(), &inputs).output().ok()?;
            return RunsWith::printed(&bound, &out, self.root);
        }
        let bound = self.bind(view, tool, audit.op.clone()).ok()?;
        config::stated(bound.spec(), self.root, &dir).map(RunsWith::Stated)
    }

    /// The name of one test's file, or of its directory: no other audit's.
    fn unique(&self) -> String {
        format!("{UNIQUE}_{}", self.world.unique_name())
    }

    /// Writes `text` at `place` in the unit at `cwd`; its absolute path, which goes with the auditor.
    fn write(&self, cwd: &Path, place: &str, text: &str) -> String {
        let at = cwd.join(place);
        self.written.lock().unwrap_or_else(PoisonError::into_inner).write(&at, text);
        at.to_string_lossy().into_owned()
    }

    /// A unit's directory, repository-relative and on disk.
    fn dir(&self, unit: UnitId) -> (String, PathBuf) {
        let dir = self.facts.units().get(unit).dir().to_owned();
        let on_disk = if dir.is_empty() { self.root.to_path_buf() } else { self.root.join(&dir) };
        (dir, on_disk)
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

    fn unit(&self, s: &Subject<'_, 'c>) -> AuditStatus {
        self.audit(s).unwrap_or_else(|status| status)
    }

    /// The audit of `s`; `Err`: its status when it cannot get as far as its tests.
    fn audit(&self, s: &Subject<'_, 'c>) -> Result<AuditStatus, AuditStatus> {
        let (dir, cwd) = self.dir(s.here.unit);
        let bound = self.bind(self.units.at(&dir), &s.t.tool, s.audit.op.clone())?;
        // Each code as this release names it (06.54); one it does not have yet makes the audit unavailable (06.52,
        // 06.107).
        let names = s.codes.iter().map(|c| code_on_release(bound.spec(), c, bound.version()));
        let codes: Vec<String> = names.collect::<Result<_, _>>().map_err(|r| AuditStatus::of_refusal(&r))?;
        let effective = s.tool.config.as_ref().zip(s.config);
        let effective = effective.and_then(|(cfg, config)| config.judge(cfg, &codes, &s.t.tool));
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
        s: &Subject<'_, 'c>,
        bound: &BoundOp,
        codes: &[String],
        (dir, cwd): (&str, &Path),
    ) -> Result<Vec<TestRun>, AuditStatus> {
        let Subject { rule, t, tool, audit, .. } = *s;
        let view: &dyn UnitView = self.units.at(dir);
        let tests = &rule.tests;
        let cases = tests.matching.iter().map(|c| (Expect::Match, c));
        let cases = cases.chain(tests.not_matching.iter().map(|c| (Expect::NoMatch, c)));
        // Each case gets its own files and its own binding (an `example_config` is the operation's argument,
        // 06.109); the tool then runs on every case at once, and each run is read
        // in the cases' order.
        let mut prepared = Vec::new();
        for (expect, case) in cases {
            let given = self.given(s, cwd, case, &self.placed(rule, (tool, audit), case, &self.unique()));
            let (args, files) = if bound.decl().takes_files() {
                (given.args, given.files)
            } else {
                ([given.args, given.files].concat(), Vec::new())
            };
            let case_bound =
                if args.is_empty() { None } else { Some(self.bind_with(view, &t.tool, bound.op().clone(), args)?) };
            let inputs = OpInputs {
                files,
                stdin: given.stdin,
                cwd: Some(cwd.to_path_buf()),
                // a server is asked of a text it is shown, never of a file written for the audit
                unit: bound.decl().reads_stdin().then(|| dir.to_owned()),
                ..OpInputs::default()
            };
            prepared.push((expect, case, case_bound, inputs));
        }
        let runner = self.tools.runner();
        let outcomes: Option<Vec<_>> = prepared
            .par_iter()
            .map(|(_, _, case_bound, inputs)| {
                (!requested()).then(|| case_bound.as_ref().unwrap_or(bound).run(&runner, inputs))
            })
            .collect();
        let outcomes = outcomes.ok_or_else(|| AuditStatus::Skipped("stopped".to_owned()))?;
        let mut runs = Vec::new();
        for ((expect, case, case_bound, _), outcome) in prepared.into_iter().zip(outcomes) {
            runs.push(TestRun {
                text: case_text(case),
                expect,
                hits: self.hits(s, case_bound.as_ref().unwrap_or(bound), (codes, dir), outcome)?,
            });
        }
        Ok(runs)
    }

    /// Hands the test `case`, its files `placed` in the unit, to the audit's operation: on standard input, as the files
    /// the rule judges (all of them when it judges none), or as the config file that names them.
    fn given(&self, s: &Subject<'_, 'c>, cwd: &Path, case: &RuleCase, placed: &[(String, &str)]) -> Given {
        if reads_stdin(s.tool, s.audit) {
            let files = placed.iter().map(|(place, _)| cwd.join(place).to_string_lossy().into_owned()).collect();
            return Given { files, args: Vec::new(), stdin: Some(case_text(case).into_bytes()) };
        }
        let written = placed.iter().map(|(place, text)| (self.judges(s.here, place), self.write(cwd, place, text)));
        let (judged, others): (Vec<_>, Vec<_>) = written.partition(|(judged, _)| *judged);
        let files = if judged.is_empty() { others } else { judged };
        let files: Vec<String> = files.into_iter().map(|(_, file)| file).collect();
        let Some(ExampleConfig { file, text }) = &s.audit.example_config else {
            return Given { files, args: Vec::new(), stdin: None };
        };
        let shown = files.first().map(String::as_str).unwrap_or_default();
        let unique = self.unique();
        let name = file.fill(|ExampleFileHole::Unique| unique.as_str().into());
        let config = self.write(cwd, &name, &text.fill(|ExampleTextHole::File| shown.into()));
        Given { files: Vec::new(), args: vec![config], stdin: None }
    }

    /// The hits of one case's run, read by the audited operation's findings (06.110). `Err`: the audit's status when
    /// the run failed, its output cannot be read, or the tool cannot read the test itself.
    fn hits(
        &self,
        s: &Subject<'_, 'c>,
        bound: &BoundOp,
        (codes, dir): (&[String], &str),
        outcome: OpOutcome,
    ) -> Result<Vec<Hit>, AuditStatus> {
        let tool = &s.t.tool;
        let out = AuditStatus::of_outcome(outcome)?;
        let Some(findings) = &bound.decl().findings else { return Err(AuditStatus::unreadable(tool, &out.both())) };
        let ctx = ReadContext {
            tool,
            root: self.root,
            copies: &[],
            scratch: None,
            dir: (!dir.is_empty()).then_some(dir),
            file: None,
            errors: bound.spec().errors.as_ref(),
        };
        let mut hits = match forge_tools::read::read(bound.decl(), findings, &out, &ctx) {
            ReadOutcome::Hits(hits) => hits,
            ReadOutcome::Skipped(note) => return Err(AuditStatus::Skipped(note.text)),
            ReadOutcome::Unread if findings.in_json() => return Err(AuditStatus::unreadable(tool, &out.both())),
            ReadOutcome::Unread => Vec::new(),
        };
        let layer = LayerSays::take(&mut hits);
        if let Some((lack, codes)) = layer.unstated(|code| codes.iter().any(|c| c == code)).pop_first() {
            return Err(AuditStatus::Unsatisfied(unstated_text(tool.as_str(), lack, &codes)));
        }
        match hits.iter().find(|h| h.unread) {
            Some(h) => Err(AuditStatus::Skipped(format!("{tool} could not parse the example: {}", h.message))),
            None => Ok(hits),
        }
    }
}

/// Whether the audit's operation reads a test on standard input.
fn reads_stdin(tool: &Tool, audit: &Audit) -> bool {
    tool.operations.get(&audit.op).is_some_and(Operation::reads_stdin)
}

/// A test's text as the audit line shows it.
fn case_text(case: &RuleCase) -> String {
    match case {
        RuleCase::Text { text, .. } => text.clone(),
        RuleCase::Fixture { files, .. } => files.values().next().cloned().unwrap_or_default(),
    }
}

/// What stands in a place for the name of its own each written file gets.
const UNIQUE: &str = "forge_audit";

/// The deepest directory holding every one of `paths` (`""`: only the unit does).
fn common_dir<'p>(mut paths: impl Iterator<Item = &'p str>) -> &'p str {
    let first = paths.next().map(dir_of).unwrap_or_default();
    paths.fold(first, |dir, path| ancestors(dir).find(|d| under(d, path)).unwrap_or_default())
}

/// A test as the tool's operation is given it (06.109).
struct Given {
    files: Vec<String>,
    /// The operation's arguments: the `example_config`.
    args: Vec<String>,
    stdin: Option<Vec<u8>>,
}

/// What the audits wrote in the project, removed when dropped.
#[derive(Default)]
struct Written {
    files: Vec<PathBuf>,
    /// The directories made for them, each after those above it.
    dirs: Vec<PathBuf>,
}

impl Written {
    fn write(&mut self, at: &Path, content: &str) {
        let missing: Vec<&Path> = at.ancestors().skip(1).take_while(|d| !d.exists()).collect();
        for dir in missing.into_iter().rev() {
            if std::fs::create_dir(dir).is_ok() {
                self.dirs.push(dir.to_path_buf());
            }
        }
        if std::fs::write(at, content).is_ok() {
            self.files.push(at.to_path_buf());
        }
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        // best effort: a test's own directory goes with what its tool left there; another one something else wrote in
        // meanwhile stays
        self.files.iter().for_each(|f| _ = std::fs::remove_file(f));
        let own = |d: &Path| d.file_name().is_some_and(|name| name.to_string_lossy().starts_with(UNIQUE));
        for dir in self.dirs.iter().rev() {
            let _ = if own(dir) { std::fs::remove_dir_all(dir) } else { std::fs::remove_dir(dir) };
        }
    }
}
