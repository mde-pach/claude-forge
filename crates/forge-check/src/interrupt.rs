//! An interrupt during a commit run (08.38): INT, HUP or TERM stops every action's process group at once, the run
//! ends, the person's unstaged edits are put back, and the run is `not-run`. A long command that starts detached
//! servers (`forge pack test`) holds the signals the same way ([`Hold`]): its cleanup runs, then the process ends as
//! the signal would have ended it.
//!
//! forge-core has no signal port yet, so this is the smallest safe thing, kept here: the signals are taken once per
//! process (outside a commit run each still ends the process as it would by default), a commit run marks itself
//! active, and a watcher thread kills the process groups of this process's children when a signal comes. Every
//! action runs in a process group of its own (08.55), led by the child Forge started.

use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use forge_core::world::World;
use forge_core::world::proc::Invocation;

/// The signals that interrupt a run.
const SIGNALS: [i32; 3] = [signal_hook::consts::SIGINT, signal_hook::consts::SIGHUP, signal_hook::consts::SIGTERM];

/// How often the watcher looks for a signal.
const POLL: Duration = Duration::from_millis(50);

/// The process's signal state: whether no commit run is active (a signal then ends the process as by default),
/// whether a signal came during one, and which.
struct Flags {
    idle: Arc<AtomicBool>,
    interrupted: Arc<AtomicBool>,
    signal: Arc<AtomicUsize>,
}

static FLAGS: OnceLock<Option<Flags>> = OnceLock::new();

/// Takes the signals, once per process; `None` when they cannot be taken (the run then goes without the guard).
fn flags() -> Option<&'static Flags> {
    FLAGS
        .get_or_init(|| {
            let flags = Flags {
                idle: Arc::new(AtomicBool::new(true)),
                interrupted: Arc::new(AtomicBool::new(false)),
                signal: Arc::new(AtomicUsize::new(0)),
            };
            for s in SIGNALS {
                signal_hook::flag::register_conditional_default(s, Arc::clone(&flags.idle)).ok()?;
                signal_hook::flag::register_usize(s, Arc::clone(&flags.signal), usize::try_from(s).ok()?).ok()?;
                signal_hook::flag::register(s, Arc::clone(&flags.interrupted)).ok()?;
            }
            Some(flags)
        })
        .as_ref()
}

/// Whether the active commit run was interrupted.
pub(crate) fn requested() -> bool {
    flags().is_some_and(|f| !f.idle.load(Ordering::SeqCst) && f.interrupted.load(Ordering::SeqCst))
}

/// A commit run's guard: while it lives a signal interrupts the run instead of ending the process.
pub(crate) struct Guard {
    done: Arc<AtomicBool>,
    watcher: Option<std::thread::JoinHandle<()>>,
}

/// What a [`Hold`] does when a signal comes, before the process ends.
pub type Cleanup = Box<dyn FnOnce() + Send>;

/// A long command's hold on the signals: while it lives, INT, HUP or TERM interrupts the runs in progress, runs the
/// cleanup (the detached servers the command started are stopped), stops the actions' process groups, then ends the
/// process as the signal would have. Dropping it gives the signals back their default.
pub struct Hold {
    _guard: Guard,
}

impl Hold {
    /// Holds the signals until dropped; `cleanup` runs once if one comes.
    pub fn start(world: &World, cleanup: Cleanup) -> Hold {
        Hold { _guard: Guard::watch(world, Some(cleanup)) }
    }
}

impl Guard {
    /// Starts guarding: signals interrupt the run, and a watcher stops the actions' process groups when one comes.
    pub(crate) fn start(world: &World) -> Guard {
        Guard::watch(world, None)
    }

    fn watch(world: &World, cleanup: Option<Cleanup>) -> Guard {
        let done = Arc::new(AtomicBool::new(false));
        let Some(flags) = flags() else {
            return Guard { done, watcher: None };
        };
        flags.interrupted.store(false, Ordering::SeqCst);
        flags.idle.store(false, Ordering::SeqCst);
        let proc = world.proc.clone();
        let stop = Arc::clone(&done);
        let watcher = std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                if flags.interrupted.load(Ordering::SeqCst) {
                    let Some(cleanup) = cleanup else {
                        kill_children(&proc);
                        return;
                    };
                    // The servers first: they stop their own language servers, which a killed group would orphan.
                    cleanup();
                    kill_children(&proc);
                    flags.idle.store(true, Ordering::SeqCst);
                    let signal = i32::try_from(flags.signal.load(Ordering::SeqCst)).unwrap_or(SIGNALS[0]);
                    let _ = signal_hook::low_level::emulate_default_handler(signal);
                    return;
                }
                std::thread::sleep(POLL);
            }
        });
        Guard { done, watcher: Some(watcher) }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        if let Some(w) = self.watcher.take() {
            let _ = w.join();
        }
        if let Some(flags) = flags() {
            flags.idle.store(true, Ordering::SeqCst);
        }
    }
}

/// Kills the process group of each child of this process: each action leads its own (08.55).
fn kill_children(proc: &forge_core::world::proc::Proc) {
    let me = std::process::id().to_string();
    let Ok(out) = proc.run(&Invocation::new("pgrep").args(["-P", me.as_str()])) else {
        return;
    };
    for pid in out.stdout_text().split_whitespace().filter(|p| p.chars().all(|c| c.is_ascii_digit())) {
        let group = format!("-{pid}");
        // A group already gone needs nothing.
        let _ = proc.run(&Invocation::new("kill").args(["-KILL", "--", group.as_str()]));
    }
}
