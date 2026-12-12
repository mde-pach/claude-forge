//! forge-app's `Out` and `Prompt` ports over this process's stdout, stderr and terminal (11.13, 11.16).

use std::io::{BufRead, IsTerminal, Write};
use std::sync::Mutex;

use forge_app::port::{Out, Prompt, Question, Reply, StdoutClosed, Terminal, Tour};

/// A line held while the tour has the terminal (10.79): for stdout or for the person.
enum Held {
    Out(String),
    Person(String),
}

/// The lines held; `None` while nothing holds them.
static HELD: Mutex<Option<Vec<Held>>> = Mutex::new(None);

/// From now on, printed and told lines are held.
pub(crate) fn hold() {
    if let Ok(mut held) = HELD.lock() {
        held.get_or_insert_with(Vec::new);
    }
}

/// Prints the held lines, in order, and stops holding.
pub(crate) fn release() {
    let lines = HELD.lock().ok().and_then(|mut h| h.take()).unwrap_or_default();
    for line in lines {
        match line {
            Held::Out(text) => {
                let _ = Std.print(&text);
            }
            Held::Person(line) => Std.tell(&line),
        }
    }
}

/// Holds `line` when lines are held; gives it back otherwise.
fn held(line: Held) -> Option<Held> {
    match HELD.lock() {
        Ok(mut h) => match h.as_mut() {
            Some(lines) => {
                lines.push(line);
                None
            }
            None => Some(line),
        },
        Err(_) => Some(line),
    }
}

/// Prefixes every line of `text` with `forge: ` (11.13).
pub(crate) fn person_lines(text: &str) -> String {
    text.lines().map(|l| format!("forge: {l}\n")).collect()
}

/// stdout for reports, stderr for the person.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Std;

impl Out for Std {
    fn print(&self, text: &str) -> Result<(), StdoutClosed> {
        let Some(Held::Out(text)) = held(Held::Out(text.to_owned())) else {
            return Ok(());
        };
        let mut out = std::io::stdout().lock();
        out.write_all(text.as_bytes()).and_then(|()| out.flush()).map_err(|_| StdoutClosed)
    }

    fn tell(&self, line: &str) {
        let Some(Held::Person(line)) = held(Held::Person(line.to_owned())) else {
            return;
        };
        let _ = std::io::stderr().lock().write_all(person_lines(&line).as_bytes());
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
        let _ = err.write_all(format!("forge: {text} ").as_bytes());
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
            Question::Choice { text, keys } => loop {
                Console::show(text);
                let answer = Console::read_line().to_lowercase();
                let mut chars = answer.chars();
                if let (Some(c), None) = (chars.next(), chars.next())
                    && keys.contains(&c)
                {
                    return Reply::Key(c);
                }
            },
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
