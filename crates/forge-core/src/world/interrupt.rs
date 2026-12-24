//! The signals port: INT, HUP and TERM. A check run (08.38) holds them with a [`Guard`]: a signal stops every
//! action's process group at once and the run ends `not-run`. A long command that starts detached servers
//! (`forge pack test`) holds them with a [`Hold`]: its cleanup runs, then the process ends as the signal would have
//! ended it.
//!
//! The signals are taken once per process (outside a guard each still ends the process as it would by default); a
//! watcher thread kills the process groups of the children the World's processes run when a signal comes. Every
//! action runs in a process group of its own (08.55), led by the child Forge started.

use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use super::World;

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

impl Flags {
    /// The signal that came last.
    fn last(&self) -> i32 {
        i32::try_from(self.signal.load(Ordering::SeqCst)).unwrap_or(SIGNALS[0])
    }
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

/// Whether a signal came while a [`Guard`] holds the signals.
pub fn requested() -> bool {
    flags().is_some_and(|f| !f.idle.load(Ordering::SeqCst) && f.interrupted.load(Ordering::SeqCst))
}

/// A commit run's guard: while it lives a signal interrupts the run instead of ending the process.
pub struct Guard {
    done: Arc<AtomicBool>,
    watcher: Option<std::thread::JoinHandle<()>>,
    /// Whether it holds the signals: a guard taken inside another (a check run within `forge pack test`) leaves
    /// them to the outer one, whose watcher stops the same process groups.
    holds: bool,
}

/// Whether a guard holds the signals.
static HELD: AtomicBool = AtomicBool::new(false);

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

/// A write's hold on the signals: while it lives, INT, HUP or TERM stops the commands running and is kept
/// ([`requested`]) for what is being written to be finished or put back; dropping it then ends the process as the
/// signal would have.
pub struct Finish {
    guard: Option<Guard>,
}

impl Finish {
    /// Holds the signals until dropped.
    pub fn start(world: &World) -> Finish {
        Finish { guard: Some(Guard::start(world)) }
    }
}

impl Drop for Finish {
    fn drop(&mut self) {
        // one held by an outer guard is the outer one's to answer
        let came = self.guard.take().is_some_and(|guard| guard.holds && requested());
        if came && let Some(flags) = flags() {
            let _ = signal_hook::low_level::emulate_default_handler(flags.last());
        }
    }
}

impl Guard {
    /// Starts guarding: signals interrupt the run, and a watcher stops the actions' process groups when one comes.
    pub fn start(world: &World) -> Guard {
        Guard::watch(world, None)
    }

    fn watch(world: &World, cleanup: Option<Cleanup>) -> Guard {
        let done = Arc::new(AtomicBool::new(false));
        let Some(flags) = flags() else {
            return Guard { done, watcher: None, holds: false };
        };
        if HELD.swap(true, Ordering::SeqCst) {
            return Guard { done, watcher: None, holds: false };
        }
        flags.interrupted.store(false, Ordering::SeqCst);
        flags.idle.store(false, Ordering::SeqCst);
        let proc = world.proc.clone();
        let stop = Arc::clone(&done);
        let watcher = std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                if flags.interrupted.load(Ordering::SeqCst) {
                    let Some(cleanup) = cleanup else {
                        proc.kill_running();
                        return;
                    };
                    // The servers first: they stop their own language servers, which a killed group would orphan.
                    cleanup();
                    proc.kill_running();
                    flags.idle.store(true, Ordering::SeqCst);
                    let _ = signal_hook::low_level::emulate_default_handler(flags.last());
                    return;
                }
                std::thread::sleep(POLL);
            }
        });
        Guard { done, watcher: Some(watcher), holds: true }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        if let Some(w) = self.watcher.take() {
            let _ = w.join();
        }
        if self.holds
            && let Some(flags) = flags()
        {
            flags.idle.store(true, Ordering::SeqCst);
            HELD.store(false, Ordering::SeqCst);
        }
    }
}
