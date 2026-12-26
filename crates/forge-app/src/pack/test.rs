//! `forge pack test`: every case run, each line reported as its case ends, the type services started stopped.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use forge_core::fs::PathError;
use forge_project::Stages;
use forge_project::packs::model::items::Rule;
use forge_services::policy::WAITS;
use forge_services::types::client::TypesClient;
use forge_tools::audit::Expect;
use rayon::iter::{ParallelBridge as _, ParallelIterator as _};
use serde_json::{Value, json};

use super::catalogue::catalogue_cases;
use super::policy::policy_cases;
use super::{CaseLine, RuleCases, Started, pack_project};
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::port::StdoutClosed;

impl CaseLine {
    /// The line of a case that did not get to run.
    pub(super) fn failed(item: String, case: usize, expect: Expect, detail: String) -> CaseLine {
        CaseLine { item, case, expect, passed: false, detail, ms: 0 }
    }

    /// The line of a case `run` gives, passed or not with what it says, and how long it took.
    pub(super) fn timed(
        item: String,
        case: usize,
        expect: Expect,
        run: impl FnOnce() -> Result<(bool, String), String>,
    ) -> CaseLine {
        let began = std::time::Instant::now();
        let (passed, detail) = run().unwrap_or_else(|e| (false, e));
        let ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
        CaseLine { item, case, expect, passed, detail, ms }
    }

    fn json(&self) -> Value {
        json!({
            "item": self.item,
            "case": self.case,
            "expect": <&str>::from(self.expect),
            "outcome": if self.passed { "pass" } else { "fail" },
            "detail": self.detail,
            "ms": self.ms,
        })
    }
}

/// Whether the item `id` is named by `ids` (a pack names its subtree).
fn named(ids: &[String], id: &str) -> bool {
    ids.is_empty() || ids.iter().any(|n| forge_core::ids::within(id, n))
}

/// `forge pack test [<id>…] [--json]`: every case of every loaded rule, policy and catalogue (or of the named packs and items);
/// each failing case printed; exit 1 iff a case fails (02.62–02.67).
pub fn test(ctx: &Context<'_>, ids: &[String], json: bool) -> Result<Exit, AppError> {
    // 08.69: `forge pack test` installs what its cases need
    let project = pack_project(ctx, forge_check::Trigger::FullReport)?;
    project.with(|stages| tested(ctx, (ids, json), stages))
}

/// The cases of the packs loaded, installing what they declare through the pack tool's table (`forge pack test` is
/// full-report, 08.69).
fn tested(ctx: &Context<'_>, (ids, json): (&[String], bool), stages: &Stages<'_, '_>) -> Result<Exit, AppError> {
    let (world, catalog, tools, host) = (ctx.world, stages.catalog()?, stages.tools()?, stages.project().host());
    if let Some(id) = ids.iter().find(|id| catalog.decidable(id).ok().flatten().is_none()) {
        return Err(AppError::UnknownId(id.clone()));
    }
    let began = std::time::Instant::now();
    let mut tally = Tally { json, passed: 0, failed: 0, closed: false };
    let scratch = world.env.tmpdir().join(format!("forge-pack-test-{}", world.unique_name()));
    std::fs::create_dir_all(&scratch).map_err(PathError::at(&scratch))?;
    // The type service finds its repository through its working directory, resolved (`/var` → `/private/var`
    // on macOS): the case repositories are named as resolved, or the paths in its fingerprint never agree.
    let scratch = std::fs::canonicalize(&scratch).map_err(PathError::at(&scratch))?;
    let started = Arc::new(Started::default());
    // An interrupt stops the type services started so far and removes the case repositories before the process
    // ends; a panic or an error drops `started`, which stops them too.
    let _hold = forge_core::world::interrupt::Hold::start(world, {
        let (started, scratch) = (Arc::clone(&started), scratch.clone());
        Box::new(move || {
            started.close();
            let _ = std::fs::remove_dir_all(&scratch);
        })
    });
    let rules = RuleCases { ctx, catalog, scratch: &scratch, started: Arc::clone(&started), tools, host };
    let named_rules: Vec<&Rule> = catalog.rules().filter(|r| named(ids, r.id.as_str())).collect();
    rules.run(&named_rules, &mut |l| tally.emit(ctx, &l));
    let models = catalog.command_models();
    for policy in catalog.policies().filter(|p| named(ids, p.id.as_str())) {
        for l in policy_cases(ctx, &rules, &models, policy) {
            tally.emit(ctx, &l);
        }
    }
    for catalogue in catalog.catalogues().filter(|c| named(ids, c.id.as_str())) {
        for l in catalogue_cases(ctx, &rules, catalogue) {
            tally.emit(ctx, &l);
        }
    }
    started.close();
    let _ = std::fs::remove_dir_all(&scratch);
    if tally.closed {
        return Err(StdoutClosed.into());
    }
    let summary = format!("{} passed, {} failed in {} s", tally.passed, tally.failed, began.elapsed().as_secs());
    if json {
        ctx.out.tell(&summary);
    } else {
        ctx.out.print(&format!("{summary}\n"))?;
    }
    Ok(Exit::no_when(tally.failed > 0))
}

/// The cases reported so far: each printed as it ends (02.66, 02.67), and counted for the summary.
struct Tally {
    json: bool,
    passed: usize,
    failed: usize,
    closed: bool,
}

impl Tally {
    fn emit(&mut self, ctx: &Context<'_>, l: &CaseLine) {
        if l.passed {
            self.passed += 1;
        } else {
            self.failed += 1;
        }
        let text = if self.json {
            format!("{}\n", l.json())
        } else if !l.passed {
            format!("FAIL {} {}[{}]: {}\n", l.item, <&str>::from(l.expect), l.case, l.detail)
        } else {
            return;
        };
        if !self.closed && ctx.out.print(&text).is_err() {
            self.closed = true;
        }
    }
}

impl Started {
    /// Runs `start`, which starts the services on `sockets`, unless the test is closing; `None` when it is.
    pub(super) fn starting<T>(
        &self,
        sockets: impl IntoIterator<Item = PathBuf>,
        start: impl FnOnce() -> T,
    ) -> Option<T> {
        let gate = self.gate.read().ok()?;
        if *gate {
            return None;
        }
        if let Ok(mut s) = self.sockets.lock() {
            s.extend(sockets);
        }
        Some(start())
    }

    /// Whether the test is closing: no case starts any more.
    pub(super) fn closed(&self) -> bool {
        self.gate.read().map_or(true, |g| *g)
    }

    pub(super) fn stop(&self, socket: &Path) {
        if let Ok(mut s) = self.sockets.lock() {
            s.remove(socket);
        }
        let _ = TypesClient::new(socket, "", WAITS).stop();
    }

    /// No service starts any more; those running are stopped.
    fn close(&self) {
        if let Ok(mut g) = self.gate.write() {
            *g = true;
        }
        let all = self.sockets.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
        for socket in all {
            let _ = TypesClient::new(&socket, "", WAITS).stop();
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        self.close();
    }
}

/// What a pool's worker does with one item: the lines it sends go to the pool's `emit`.
type Work<'w, T> = dyn Fn(T, &dyn Fn(CaseLine)) + Sync + 'w;

/// Runs `work` on each of `items` on rayon's pool, the next item to the first free worker; each line a worker sends
/// is handed to `emit` on this thread as it comes.
pub(super) fn pool<T: Send>(items: Vec<T>, work: &Work<'_, T>, emit: &mut dyn FnMut(CaseLine)) {
    let (tx, rx) = std::sync::mpsc::channel::<CaseLine>();
    std::thread::scope(|s| {
        s.spawn(move || {
            items.into_iter().par_bridge().for_each_with(tx, |tx, item| {
                work(item, &|l| {
                    let _ = tx.send(l);
                });
            });
        });
        for line in rx {
            emit(line);
        }
    });
}
