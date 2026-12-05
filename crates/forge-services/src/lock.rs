//! Starters of one server are serialised by a lock directory holding the starter's process id; a lock whose process
//! is dead is taken over (06.115).

use std::path::{Path, PathBuf};
use std::time::Instant;

use forge_core::world::proc::{Invocation, Proc};

use crate::error::ServiceError;
use crate::policy::Waits;

/// The start lock, held until dropped.
#[derive(Debug)]
pub struct StartLock {
    dir: PathBuf,
}

const PID_FILE: &str = "pid";

fn alive(proc: &Proc, pid: u32) -> bool {
    let probe = Invocation::new("kill").args(["-0", &pid.to_string()]);
    proc.run(&probe).is_ok_and(|o| o.status.success())
}

impl StartLock {
    /// Takes the lock at `dir`, waiting until `until` for another live starter to release it.
    pub fn take(dir: &Path, proc: &Proc, until: Instant, waits: &Waits) -> Result<StartLock, ServiceError> {
        if let Some(parent) = dir.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ServiceError::state(parent, e))?;
        }
        loop {
            match std::fs::create_dir(dir) {
                Ok(()) => {
                    std::fs::write(dir.join(PID_FILE), std::process::id().to_string())
                        .map_err(|e| ServiceError::state(dir, e))?;
                    return Ok(StartLock { dir: dir.to_path_buf() });
                }
                Err(_) => {
                    let holder = std::fs::read_to_string(dir.join(PID_FILE)).ok().and_then(|p| p.trim().parse().ok());
                    match holder {
                        Some(pid) if !alive(proc, pid) => {
                            let _ = std::fs::remove_dir_all(dir);
                            continue;
                        }
                        _ => {}
                    }
                    if Instant::now() >= until {
                        return Err(ServiceError::Locked(dir.display().to_string()));
                    }
                    std::thread::sleep(waits.poll);
                }
            }
        }
    }
}

impl Drop for StartLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
