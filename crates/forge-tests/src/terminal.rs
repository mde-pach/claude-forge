//! `Terminal`: the binary under test run under a pseudo-terminal, so that it sees a terminal on stdin, stdout and
//! stderr and asks its questions (`forge apply`'s consent and decisions, 07.25, 10.8). A test waits for each question
//! and types the answer; the transcript is what a person would have seen.

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::Duration;

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use regex::Regex;

use crate::process::{Buffer, FINISH_SECS, drain, poll, pump, text_of};
use crate::run::Run;

/// How long [`Terminal::expect`] waits for a text.
pub const EXPECT_SECS: u64 = 60;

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
    output: Buffer,
    readers: Vec<JoinHandle<()>>,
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
            .openpty(PtySize { rows: 50, cols: 200, pixel_width: 0, pixel_height: 0 })
            .unwrap_or_else(|e| panic!("cannot open a pseudo-terminal for `{shown}`: {e}"));
        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        cmd.cwd(cwd);
        cmd.env_clear();
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.env("TERM", "xterm-256color");
        let child =
            pair.slave.spawn_command(cmd).unwrap_or_else(|e| panic!("cannot start `{shown}` under a terminal: {e}"));
        // Only the child holds the terminal's slave side, so the reader sees the end when it exits.
        drop(pair.slave);
        let reader =
            pair.master.try_clone_reader().unwrap_or_else(|e| panic!("cannot read the terminal of `{shown}`: {e}"));
        let writer =
            pair.master.take_writer().unwrap_or_else(|e| panic!("cannot write to the terminal of `{shown}`: {e}"));
        let output = Buffer::default();
        let readers = vec![pump(reader, Buffer::clone(&output))];
        Terminal { shown, child, _master: pair.master, writer: Some(writer), output, readers, cursor: 0, ended: false }
    }

    /// Everything the terminal showed so far, escape sequences removed and line ends made `\n`. Typed answers
    /// appear in it, echoed as a terminal echoes them.
    pub fn output(&self) -> String {
        clean(&text_of(&self.output))
    }

    fn running(&mut self) -> bool {
        if !self.ended {
            self.ended = self.child.try_wait().ok().flatten().is_some();
        }
        !self.ended
    }

    /// Consumes up to the end of the first `text` after what earlier calls consumed; whether it was there.
    fn consume(&mut self, text: &str) -> bool {
        let out = self.output();
        let found = out.get(self.cursor..).and_then(|rest| rest.find(text));
        if let Some(at) = found {
            self.cursor += at + text.len();
        }
        found.is_some()
    }

    /// Waits (at most [`EXPECT_SECS`]) for `text` to appear after what earlier `expect`s consumed, and consumes up
    /// to its end. Panics with the transcript when it does not appear.
    #[track_caller]
    pub fn expect(&mut self, text: &str) -> &mut Self {
        let mut gone = false;
        let found = poll(Duration::from_secs(EXPECT_SECS), || {
            if self.consume(text) {
                return true;
            }
            gone = !self.running() && self.readers.iter().all(JoinHandle::is_finished);
            gone
        }) && !gone;
        if !found {
            panic!(
                "`{}`: {text:?} did not appear ({})\n--- terminal\n{}",
                self.shown,
                if gone { "the process ended" } else { "timed out" },
                self.output()
            );
        }
        self
    }

    /// What the terminal shows now: its 50 × 200 cells as text, a row a line (the tour's screen while it has the
    /// terminal, 10.79).
    pub fn screen(&self) -> String {
        let (rows, cols) =
            (std::num::NonZeroU16::MIN.saturating_add(49), std::num::NonZeroU16::MIN.saturating_add(199));
        let mut parser = vt100::Parser::new(rows, cols, 0);
        parser.process(text_of(&self.output).as_bytes());
        parser.screen().contents()
    }

    /// Waits (at most [`EXPECT_SECS`]) until the screen shows `text`. Panics with the screen when it does not.
    #[track_caller]
    pub fn expect_screen(&mut self, text: &str) -> &mut Self {
        let mut gone = false;
        let found = poll(Duration::from_secs(EXPECT_SECS), || {
            if self.screen().contains(text) {
                return true;
            }
            gone = !self.running() && self.readers.iter().all(JoinHandle::is_finished);
            gone
        }) && !gone;
        if !found {
            panic!(
                "`{}`: {text:?} is not on the screen ({})\n--- screen\n{}",
                self.shown,
                if gone { "the process ended" } else { "timed out" },
                self.screen()
            );
        }
        self
    }

    /// Presses `keys`, one at a time: [`Key`]s for the tour (10.79).
    #[track_caller]
    pub fn press(&mut self, keys: &[Key]) -> &mut Self {
        for k in keys {
            self.send(k.bytes());
            // One read per key: a terminal app reads an escape sequence whole only when it arrives alone.
            std::thread::sleep(Duration::from_millis(40));
        }
        self
    }

    /// Types `text` as is (no Enter).
    #[track_caller]
    pub fn send(&mut self, text: &str) -> &mut Self {
        let writer = self.writer.as_mut().unwrap_or_else(|| panic!("the terminal of `{}` is closed", self.shown));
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
        poll(Duration::from_secs(FINISH_SECS), || {
            if self.consume(prompt) {
                self.send_line(reply);
                return false;
            }
            !self.running()
        });
        self.finish()
    }

    /// Ctrl-C: the terminal sends SIGINT to its foreground process group.
    #[track_caller]
    pub fn interrupt(&mut self) -> &mut Self {
        self.send("\u{3}")
    }

    /// Waits (at most [`FINISH_SECS`]) for the process to end and returns what it did: its exit code, and the whole
    /// transcript as `stdout` (a terminal mixes stdout and stderr; `stderr` is empty).
    #[track_caller]
    pub fn finish(mut self) -> Run {
        if !poll(Duration::from_secs(FINISH_SECS), || !self.running()) {
            let _ = self.child.kill();
            panic!("`{}` did not end within {FINISH_SECS} s; killed\n--- terminal\n{}", self.shown, self.output());
        }
        let status = self.child.wait().unwrap_or_else(|e| panic!("cannot wait for `{}`: {e}", self.shown));
        self.writer = None;
        drain(&mut self.readers);
        let code = i32::try_from(status.exit_code()).unwrap_or(i32::MAX);
        Run { command: self.shown.clone(), code, stdout: self.output(), stderr: String::new() }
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

/// A key of the tour (10.79).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Tab,
    Esc,
}

impl Key {
    fn bytes(self) -> &'static str {
        match self {
            Key::Up => "\x1b[A",
            Key::Down => "\x1b[B",
            Key::Right => "\x1b[C",
            Key::Left => "\x1b[D",
            Key::Enter => "\r",
            Key::Space => " ",
            Key::Tab => "\t",
            Key::Esc => "\x1b",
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
    re.replace_all(text, "").replace("\r\n", "\n").replace('\r', "")
}
