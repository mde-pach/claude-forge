//! What a command prints while the tour has the whole terminal (10.79): held, in order, and written once it ends.

use std::io::Write;
use std::sync::Mutex;

use forge_app::port::person_text;

/// What is printed: for stdout as it is, or a line for the person.
pub(crate) enum Line<T> {
    Out(T),
    Person(T),
}

/// The lines held; `None` while nothing holds them.
static HELD: Mutex<Option<Vec<Line<String>>>> = Mutex::new(None);

/// From now on, what is printed is held.
pub(crate) fn hold() {
    if let Ok(mut held) = HELD.lock() {
        held.get_or_insert_with(Vec::new);
    }
}

/// Writes the held lines, in order, and stops holding.
pub(crate) fn release() {
    for line in HELD.lock().ok().and_then(|mut h| h.take()).unwrap_or_default() {
        match line {
            Line::Out(text) => {
                let _ = write_out(&text);
            }
            Line::Person(line) => write_person(&line),
        }
    }
}

/// Holds `line` when lines are held; whether it did.
pub(crate) fn take(line: Line<&str>) -> bool {
    let Ok(mut held) = HELD.lock() else { return false };
    let Some(lines) = held.as_mut() else { return false };
    lines.push(match line {
        Line::Out(text) => Line::Out(text.to_owned()),
        Line::Person(line) => Line::Person(line.to_owned()),
    });
    true
}

/// Writes `text` to stdout.
pub(crate) fn write_out(text: &str) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Writes `line` for the person on stderr (11.13).
pub(crate) fn write_person(line: &str) {
    let _ = std::io::stderr().lock().write_all(format!("{}\n", person_text(line)).as_bytes());
}
