//! What a child writes, read by a thread per stream while it runs.

use std::io::Read;
use std::process::Child;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

/// A child's standard output and error as they are read.
pub(super) struct Captured {
    stdout: Stream,
    stderr: Stream,
    /// Hears of each stream when it ends.
    ended: Receiver<()>,
}

impl Captured {
    /// Reads the piped streams of `child`.
    pub(super) fn of(child: &mut Child) -> Captured {
        let (tell, ended) = mpsc::channel();
        let stdout = child.stdout.take().map(|s| read(s, tell.clone())).unwrap_or_default();
        let stderr = child.stderr.take().map(|s| read(s, tell)).unwrap_or_default();
        Captured { stdout, stderr, ended }
    }

    /// Waits until both have ended, or for `deadline`.
    pub(super) fn wait(&self, deadline: Option<Instant>) {
        let next = || match deadline {
            Some(d) => self.ended.recv_timeout(d.saturating_duration_since(Instant::now())).is_ok(),
            None => self.ended.recv().is_ok(),
        };
        if next() {
            next();
        }
    }

    /// What was read of the output and of the error so far.
    pub(super) fn take(self) -> (Vec<u8>, Vec<u8>) {
        let bytes = |s: Stream| s.lock().map(|mut b| std::mem::take(&mut *b)).unwrap_or_default();
        (bytes(self.stdout), bytes(self.stderr))
    }
}

/// The bytes read of a stream so far.
type Stream = Arc<Mutex<Vec<u8>>>;

/// Reads `from` to its end, which `done` is told of.
fn read(mut from: impl Read + Send + 'static, done: Sender<()>) -> Stream {
    let bytes = Stream::default();
    let sink = Arc::clone(&bytes);
    thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            match from.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if let Ok(mut b) = sink.lock() {
                        b.extend_from_slice(&chunk[..n]);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = done.send(());
    });
    bytes
}
