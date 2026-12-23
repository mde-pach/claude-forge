//! forge-app's `Out` and `Prompt` ports over this process's stdout, stderr and terminal (11.13, 11.16).

use std::io::{BufRead, IsTerminal, Write};

use forge_app::port::{Out, Prompt, Question, Reply, StdoutClosed, Terminal, Tour, person_text};

use crate::held::{self, Line, write_out, write_person};

/// stdout for reports, stderr for the person.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Std;

impl Out for Std {
    fn print(&self, text: &str) -> Result<(), StdoutClosed> {
        if held::take(Line::Out(text)) {
            return Ok(());
        }
        write_out(text).map_err(|_| StdoutClosed)
    }

    fn tell(&self, line: &str) {
        if !held::take(Line::Person(line)) {
            write_person(line);
        }
    }
}

/// The person at this process's terminal: asked on stderr, answering on stdin.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Console;

impl Console {
    fn read_line() -> String {
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
        line.trim().to_owned()
    }

    fn show(text: &str) {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(format!("{} ", person_text(text)).as_bytes());
        let _ = err.flush();
    }
}

impl Prompt for Console {
    fn tour(&self) -> Box<dyn Tour + '_> {
        Box::new(crate::tour::Screen::open())
    }

    fn terminal(&self) -> Terminal {
        if std::io::stdin().is_terminal() && std::io::stderr().is_terminal() {
            Terminal::Attended
        } else {
            Terminal::Absent
        }
    }

    fn ask(&self, question: &Question<'_>) -> Reply {
        match question {
            Question::YesNo(text) => {
                Console::show(&format!("{text} [y/N]"));
                match Console::read_line().to_lowercase().as_str() {
                    "y" | "yes" => Reply::Yes,
                    _ => Reply::No,
                }
            }
            Question::Line(text) => {
                Console::show(text);
                Reply::Text(Console::read_line())
            }
            Question::Secret(text) => {
                Console::show(text);
                let answer = without_echo(Console::read_line);
                let _ = std::io::stderr().write_all(b"\n");
                Reply::Text(answer)
            }
        }
    }
}

/// Runs `read` with the terminal's echo off, restoring it after.
#[cfg(unix)]
fn without_echo(read: impl FnOnce() -> String) -> String {
    use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
    let stdin = std::io::stdin();
    let Ok(before) = tcgetattr(&stdin) else {
        return read();
    };
    let mut quiet = before.clone();
    quiet.local_modes.remove(LocalModes::ECHO);
    let _ = tcsetattr(&stdin, OptionalActions::Now, &quiet);
    let answer = read();
    let _ = tcsetattr(&stdin, OptionalActions::Now, &before);
    answer
}

#[cfg(not(unix))]
fn without_echo(read: impl FnOnce() -> String) -> String {
    read()
}
