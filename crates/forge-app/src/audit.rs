//! Audits (06.104–06.113), run by `forge status` and `forge explain` at project level: whether each active rule's
//! tool, as the project configures it, reports what the rule expects. The tests are written inside the unit, next
//! to its config, under names unique to this audit, and removed afterwards; forge-tools' `audit::judge` decides.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use forge_core::ids::{RuleId, ToolId};
use forge_model::{ProjectFacts, UnitId};
use forge_packs::ids::OpName;
use forge_packs::model::items::{Rule, RuleCase, ToolCheck};
use forge_tools::audit::{Audit, AuditStatus, Example, Expect, Expected, TestRun, codes_in_text, judge, not_on};
use forge_tools::ops::{BoundOp, OpCall, OpInputs, OpOutcome, bind, code_on_release};
use forge_tools::read::{Locating, ReadContext, read_items};
use forge_tools::{ToolResolver, ToolTable, UnitView};
use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};

use crate::analysis::Analysis;
use crate::wiring::FactsUnits;

/// The audit of each active rule's tool enforcement, over every unit where the tool applies (06.105, 06.113): the
/// first unit's that is not `satisfied`, else `satisfied`.
pub(crate) type Audits = BTreeMap<(RuleId, ToolId), AuditStatus>;

/// Runs the audits of `a`'s plan (project level only, 06.104).
pub(crate) fn run(a: &Analysis<'_, '_, '_>) -> Audits {
    let mut out = Audits::new();
    if a.loaded.root.is_none() {
        return out;
    }
    let facts = a.plan.facts();
    let auditor = Auditor {
        facts,
        root: a.loaded.base(),
        resolver: a.resolver,
        units: a.runner.units,
        table: Mutex::new(ToolTable::new()),
        names: AtomicUsize::new(0),
    };
    let mut audited = Vec::new();
    for r in a.plan.rules().filter(|r| r.is_active()) {
        for (i, e) in r.rule.enforce.iter().enumerate() {
            let Some(t) = e.tool_check() else { continue };
            let units: Vec<UnitId> = r
                .units
                .iter()
                .filter(|u| u.enforcements.get(i).is_some_and(forge_model::EnforcementHere::in_effect))
                .map(|u| u.unit)
                .collect();
            audited.push((r.rule, t, units));
        }
    }
    // Each audit runs its tool on its own files: they all run at once.
    let statuses: Vec<_> = audited.par_iter().map(|(rule, t, units)| auditor.rule(rule, t, units)).collect();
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
    resolver: &'a ToolResolver<'a>,
    units: &'a FactsUnits,
    table: Mutex<ToolTable>,
    /// The next free number of the files audits write (audits run at once, in the same directories).
    names: AtomicUsize,
}

/// One rule's tool enforcement under audit.
struct Subject<'a> {
    rule: &'a Rule,
    t: &'a ToolCheck,
    audit: &'a Audit,
}

/// How bad a status is, to pick the one a rule shows.
fn weight(s: &AuditStatus) -> u8 {
    match s {
        AuditStatus::Satisfied => 0,
        AuditStatus::Skipped(_) => 1,
        AuditStatus::Unavailable(_) => 2,
        AuditStatus::Unsatisfied(_) => 3,
    }
}

impl Auditor<'_, '_> {
    /// The rule's audit of `t`; `None` when the tool applies in none of its units (06.105: not audited).
    fn rule(&self, rule: &Rule, t: &ToolCheck, units: &[UnitId]) -> Option<AuditStatus> {
        let Some(spec) = self.resolver.specs().get(&t.tool).cloned() else {
            return Some(AuditStatus::Unavailable(format!("{} cannot be audited", t.tool)));
        };
        let Some(audit) = spec.audit.as_ref() else {
            return Some(AuditStatus::Unavailable(format!("{} cannot be audited", t.tool)));
        };
        units
            .iter()
            .filter(|u| self.applies(audit, **u))
            .map(|u| self.unit(&Subject { rule, t, audit }, *u))
            .max_by_key(weight)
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
        let mut table = self.table.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        bind(&mut table, self.resolver, view, &OpCall { tool: tool.clone(), op, args })
            .map_err(|r| AuditStatus::of_refusal(&r))
    }

    fn unit(&self, s: &Subject<'_>, unit: UnitId) -> AuditStatus {
        let cases: Vec<(Expect, &RuleCase)> = s
            .rule
            .tests
            .matching
            .iter()
            .map(|c| (Expect::Match, c))
            .chain(s.rule.tests.not_matching.iter().map(|c| (Expect::NoMatch, c)))
            .collect();
        let runs = match self.runs(s, unit, &cases) {
            Ok(runs) => runs,
            Err(status) => return status,
        };
        let effective = self.effective(s, unit);
        let expects = s.t.codes.join(", ");
        judge(&Expected { tool: &s.t.tool, text: &expects, codes: &s.t.codes }, effective, &runs)
    }

    /// `cases` handed to the tool in `unit` (06.109), each one's hits read (06.110). `Err`: the audit's status when
    /// it cannot get that far.
    fn runs(&self, s: &Subject<'_>, unit: UnitId, cases: &[(Expect, &RuleCase)]) -> Result<Vec<TestRun>, AuditStatus> {
        let Subject { rule, t, audit } = *s;
        let dir = self.facts.units().get(unit).dir().to_owned();
        let view: &dyn UnitView = self.units.at(&dir);
        let Ok(op) = OpName::parse(&audit.op) else {
            return Err(AuditStatus::Unavailable(format!("{} has no operation {}", t.tool, audit.op)));
        };
        let bound = self.bind(view, &t.tool, op)?;
        // 06.107: a code this release does not have yet makes the audit unavailable (06.52).
        if let Some(r) = t.codes.iter().find_map(|c| code_on_release(bound.spec(), c, bound.version()).err()) {
            return Err(AuditStatus::of_refusal(&r));
        }
        let cwd = if dir.is_empty() { self.root.to_path_buf() } else { self.root.join(&dir) };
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
        let first = self.names.fetch_add(cases.len(), Ordering::Relaxed);
        let name = |i: usize, case: &RuleCase| format!("forge_audit_{}_{}{}", std::process::id(), first + i, ext(case));
        // Each case gets its own files and its own binding (a `config` example is named by the config file Forge
        // wrote, the operation's argument, 06.109); the tool then runs on every case at once, and each run is read
        // in the cases' order.
        let mut prepared = Vec::new();
        for (i, &(expect, case)) in cases.iter().enumerate() {
            let written = Written::of(&cwd, audit, case, &name(i, case));
            let case_bound = if written.args.is_empty() {
                None
            } else {
                Some(self.bind_with(view, &t.tool, bound.op().clone(), written.args.clone())?)
            };
            let inputs = OpInputs {
                files: written.files.clone(),
                stdin: written.stdin.clone(),
                cwd: Some(cwd.clone()),
                ..OpInputs::default()
            };
            prepared.push((expect, case, written, case_bound, inputs));
        }
        let runner = self.resolver.runner();
        let outcomes: Vec<_> = prepared
            .par_iter()
            .map(|(_, _, _, case_bound, inputs)| case_bound.as_ref().unwrap_or(&bound).run(&runner, inputs))
            .collect();
        let mut runs = Vec::new();
        for ((expect, case, written, _, _), outcome) in prepared.into_iter().zip(outcomes) {
            drop(written);
            let out = match outcome {
                OpOutcome::Ran(out) => out,
                OpOutcome::Usage(u) => return Err(AuditStatus::Unavailable(u.to_string())),
                OpOutcome::Failed(f) => return Err(AuditStatus::Skipped(f.to_string())),
            };
            let both = out.both();
            let status = out.code().unwrap_or(-1);
            let ctx = ReadContext {
                tool: &t.tool,
                root: self.root,
                copies: &[],
                scratch: None,
                dir: (!dir.is_empty()).then_some(dir.as_str()),
                file: None,
                report: None,
                diagnostics: None,
            };
            let hits = match read_items(&audit.report.read, Locating::default(), &out.stdout, status, &ctx) {
                Ok(h) => h,
                Err(_) => return Err(AuditStatus::unreadable(&t.tool, &both)),
            };
            if let Some(skip) = hits.iter().find_map(|h| forge_tools::audit::skip_for(&audit.report, h)) {
                return Err(AuditStatus::Skipped(skip.says.clone()));
            }
            runs.push(TestRun { text: case_text(case), expect, hits });
        }
        Ok(runs)
    }

    /// Whether the expected codes are on in the config the tool runs with, printed by `effective.op` for an empty
    /// file of the unit (06.108); `None` when the tool file gives no such operation.
    fn effective(&self, s: &Subject<'_>, unit: UnitId) -> Option<AuditStatus> {
        let (t, audit) = (s.t, s.audit);
        let eff = audit.effective.as_ref()?;
        let dir = self.facts.units().get(unit).dir();
        let view: &dyn UnitView = self.units.at(dir);
        let cwd = if dir.is_empty() { self.root.to_path_buf() } else { self.root.join(dir) };
        let language = s.rule.scope.language.as_ref().and_then(|l| self.facts.catalog().ecosystems().languages.get(l));
        let ext = language.and_then(|l| l.example.clone()).map(|e| format!(".{e}")).unwrap_or_default();
        let name = format!("forge_audit_{}_{}{ext}", std::process::id(), self.names.fetch_add(1, Ordering::Relaxed));
        let (op, text) = (OpName::parse(eff.op.as_deref()?).ok()?, eff.text.as_ref()?);
        let bound = match self.bind(view, &t.tool, op) {
            Ok(b) => b,
            Err(status) => return Some(status),
        };
        let empty = cwd.join(name);
        std::fs::write(&empty, "").ok()?;
        let inputs = OpInputs {
            files: vec![empty.to_string_lossy().into_owned()],
            cwd: Some(cwd.to_path_buf()),
            ..OpInputs::default()
        };
        let outcome = bound.run(&self.resolver.runner(), &inputs);
        let _ = std::fs::remove_file(&empty);
        let OpOutcome::Ran(out) = outcome else {
            return None;
        };
        let on = codes_in_text(text, &out.both());
        t.codes.iter().find(|c| !on.contains(c)).map(|c| not_on(c, &t.tool))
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
                let stem =
                    Path::new(name).file_stem().map_or_else(|| name.to_owned(), |s| s.to_string_lossy().into_owned());
                let fill = |s: &str| s.replace("{stem}", &stem).replace("{file}", &shown);
                let config_at = cwd.join(fill(file));
                // The project's own file of that name is never overwritten.
                if !config_at.exists() {
                    w.write(&config_at, &fill(config));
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

/// A `forge pack test` case repository: its facts, root, tool resolver and units.
#[derive(Clone, Copy)]
pub(crate) struct CaseRepository<'a, 'c> {
    pub(crate) facts: &'a ProjectFacts<'c>,
    pub(crate) root: &'a Path,
    pub(crate) resolver: &'a ToolResolver<'a>,
    pub(crate) units: &'a FactsUnits,
}

/// One test case of a rule whose enforcements are all `tool` enforcements, handed to the tool of `t` as its audit
/// does (06.109) in the root unit of `root` (a `forge pack test` case repository, 04.84): the hits its report read.
/// `Err`: why the tool could not tell.
pub(crate) fn case_hits(
    at: &CaseRepository<'_, '_>,
    rule: &Rule,
    t: &ToolCheck,
    case: (Expect, &RuleCase),
) -> Result<Vec<forge_tools::read::Hit>, String> {
    let CaseRepository { facts, root, resolver, units } = *at;
    let spec = resolver.specs().get(&t.tool).cloned().ok_or_else(|| format!("{} cannot be audited", t.tool))?;
    let audit = spec.audit.as_ref().ok_or_else(|| format!("{} cannot be audited", t.tool))?;
    let auditor =
        Auditor { facts, root, resolver, units, table: Mutex::new(ToolTable::new()), names: AtomicUsize::new(0) };
    let subject = Subject { rule, t, audit };
    let status = |s: AuditStatus| match s {
        AuditStatus::Satisfied => "satisfied".to_owned(),
        AuditStatus::Unsatisfied(w) | AuditStatus::Skipped(w) | AuditStatus::Unavailable(w) => w,
    };
    let mut runs = auditor.runs(&subject, facts.units().root().id(), &[case]).map_err(status)?;
    Ok(runs.pop().map(|r| r.hits).unwrap_or_default())
}
