//! `Terminal`: the binary under test run under a pseudo-terminal, so that it sees a terminal on stdin, stdout and
//! stderr and asks its questions (`forge apply`'s consent and decisions, 07.25, 10.8). A test waits for each question
//! and types the answer; the transcript is what a person would have seen.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use regex::Regex;

use crate::run::Run;

/// How long [`Terminal::expect`] waits for a text.
pub const EXPECT_SECS: u64 = 60;
/// How long [`Terminal::finish`] waits for the process to end.
pub const FINISH_SECS: u64 = 120;

/// A process running under a pseudo-terminal of 50 rows and 200 columns, with `TERM=xterm-256color` (and the
/// sandbox's `NO_COLOR=1`). Killed when dropped.
///
/// ```ignore
/// let mut t = p.forge_cmd().arg("apply").terminal();
/// t.answer("[y/N]", "n");
/// t.finish().exit(1).stdout_has("forge: cancelled; nothing written");
/// ```
pub struct Terminal {
    shown: String,
    child: Box<dyn Child + Send + Sync>,
    // Kept open for the whole run: dropping the master hangs up the terminal.
    _master: Box<dyn MasterPty + Send>,
    writer: Option<Box<dyn Write + Send>>,
    output: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    cursor: usize,
    ended: bool,
}

impl Terminal {
    pub(crate) fn start(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(String, String)],
        shown: String,
    ) -> Terminal {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 50,
                cols: 200,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap_or_else(|e| panic!("cannot open a pseudo-terminal for `{shown}`: {e}"));
        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        cmd.cwd(cwd);
        cmd.env_clear();
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.env("TERM", "xterm-256color");
        let child = pair
            .slave
            .spawn_command(cmd)
            .unwrap_or_else(|e| panic!("cannot start `{shown}` under a terminal: {e}"));
        // Only the child holds the terminal's slave side, so the reader sees the end when it exits.
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .unwrap_or_else(|e| panic!("cannot read the terminal of `{shown}`: {e}"));
        let writer = pair
            .master
            .take_writer()
            .unwrap_or_else(|e| panic!("cannot write to the terminal of `{shown}`: {e}"));
        let output = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&output);
        let reader = std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sink
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .extend_from_slice(&chunk[..n]),
                }
            }
        });
        Terminal {
            shown,
            child,
            _master: pair.master,
            writer: Some(writer),
            output,
            reader: Some(reader),
            cursor: 0,
            ended: false,
        }
    }

    /// Everything the terminal showed so far, escape sequences removed and line ends made `\n`. Typed answers
    /// appear in it, echoed as a terminal echoes them.
    pub fn output(&self) -> String {
        clean(&String::from_utf8_lossy(
            &self.output.lock().unwrap_or_else(|e| e.into_inner()),
        ))
    }

    fn running(&mut self) -> bool {
        if !self.ended {
            self.ended = self.child.try_wait().ok().flatten().is_some();
        }
        !self.ended
    }

    /// Waits (at most [`EXPECT_SECS`]) for `text` to appear after what earlier `expect`s consumed, and consumes up
    /// to its end. Panics with the transcript when it does not appear.
    #[track_caller]
    pub fn expect(&mut self, text: &str) -> &mut Self {
        let end = Instant::now() + Duration::from_secs(EXPECT_SECS);
        loop {
            let out = self.output();
            if let Some(at) = out.get(self.cursor..).and_then(|rest| rest.find(text)) {
                self.cursor += at + text.len();
                return self;
            }
            let gone = !self.running() && self.reader.as_ref().is_none_or(JoinHandle::is_finished);
            if gone || Instant::now() >= end {
                panic!(
                    "`{}`: {text:?} did not appear ({})\n--- terminal\n{out}",
                    self.shown,
                    if gone {
                        "the process ended"
                    } else {
                        "timed out"
                    }
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Types `text` as is (no Enter).
    #[track_caller]
    pub fn send(&mut self, text: &str) -> &mut Self {
        let writer = self
            .writer
            .as_mut()
            .unwrap_or_else(|| panic!("the terminal of `{}` is closed", self.shown));
        writer
            .write_all(text.as_bytes())
            .and_then(|()| writer.flush())
            .unwrap_or_else(|e| panic!("cannot type into `{}`: {e}", self.shown));
        self
    }

    /// Types `line` and Enter.
    #[track_caller]
    pub fn send_line(&mut self, line: &str) -> &mut Self {
        self.send(&format!("{line}\r"))
    }

    /// Waits for the question `prompt`, then types `reply` and Enter.
    #[track_caller]
    pub fn answer(&mut self, prompt: &str, reply: &str) -> &mut Self {
        self.expect(prompt).send_line(reply)
    }

    /// Answers `reply` to every question `prompt` until the process ends (however many it asks, none included),
    /// then returns what it did as [`Terminal::finish`] does.
    #[track_caller]
    pub fn answer_each(mut self, prompt: &str, reply: &str) -> Run {
        let end = Instant::now() + Duration::from_secs(FINISH_SECS);
        loop {
            let out = self.output();
            if let Some(at) = out.get(self.cursor..).and_then(|rest| rest.find(prompt)) {
                self.cursor += at + prompt.len();
                self.send_line(reply);
                continue;
            }
            if !self.running() || Instant::now() >= end {
                return self.finish();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Ctrl-C: the terminal sends SIGINT to its foreground process group.
    #[track_caller]
    pub fn interrupt(&mut self) -> &mut Self {
        self.send("\u{3}")
    }

    /// Ctrl-D: the end of input at the start of a line.
    #[track_caller]
    pub fn end_input(&mut self) -> &mut Self {
        self.send("\u{4}")
    }

    /// Waits (at most [`FINISH_SECS`]) for the process to end and returns what it did: its exit code, and the whole
    /// transcript as `stdout` (a terminal mixes stdout and stderr; `stderr` is empty).
    #[track_caller]
    pub fn finish(mut self) -> Run {
        let end = Instant::now() + Duration::from_secs(FINISH_SECS);
        while self.running() {
            if Instant::now() >= end {
                let _ = self.child.kill();
                panic!(
                    "`{}` did not end within {FINISH_SECS} s; killed\n--- terminal\n{}",
                    self.shown,
                    self.output()
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let status = self
            .child
            .wait()
            .unwrap_or_else(|e| panic!("cannot wait for `{}`: {e}", self.shown));
        self.writer = None;
        let drained = Instant::now() + Duration::from_secs(2);
        while self.reader.as_ref().is_some_and(|r| !r.is_finished()) && Instant::now() < drained {
            std::thread::sleep(Duration::from_millis(20));
        }
        if self.reader.as_ref().is_some_and(JoinHandle::is_finished) {
            let _ = self.reader.take().map(JoinHandle::join);
        }
        let code = i32::try_from(status.exit_code()).unwrap_or(i32::MAX);
        Run {
            command: self.shown.clone(),
            code,
            stdout: self.output(),
            stderr: String::new(),
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if self.running() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Removes ANSI escape sequences (CSI and OSC) and makes line ends `\n`.
fn clean(text: &str) -> String {
    static ESCAPES: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = ESCAPES.get_or_init(|| {
        Regex::new(r"\x1b\[[0-9;?<=>]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]")
            .unwrap_or_else(|e| panic!("{e}"))
    });
    re.replace_all(text, "")
        .replace("\r\n", "\n")
        .replace('\r', "")
}
