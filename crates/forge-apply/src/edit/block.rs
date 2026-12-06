//! The commit-time check's marked block in a hook manager's file (10.42, 10.49, 10.62): added between Forge's
//! markers, recorded with the hash of its lines, taken out by its markers; the rest of the file never changes.

use forge_core::hash::Sha256Hex;

use crate::artifact::BlockForm;

/// The line opening a block.
pub const BEGIN: &str = "# forge: begin (forge remove deletes this block)";
/// The line closing a block.
pub const END: &str = "# forge: end";

/// A block found by its markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// The begin marker's line index.
    begin: usize,
    /// The end marker's line index.
    end: usize,
    /// The begin marker's indentation.
    indent: String,
    /// The hash of the lines between the markers, indentation removed.
    pub(crate) hash: String,
}

/// The hash of a block's lines, indentation removed (spec 10 record format).
pub(crate) fn hash<S: AsRef<str>>(lines: &[S]) -> String {
    let body: Vec<&str> = lines.iter().map(|l| l.as_ref().trim_start()).collect();
    Sha256Hex::of_bytes(body.join("\n").as_bytes()).to_string()
}

/// The block in `text`, when both markers are there in order.
pub(crate) fn find(text: &str) -> Option<Found> {
    let lines: Vec<&str> = text.lines().collect();
    let begin = lines.iter().position(|l| l.trim() == BEGIN)?;
    let end = begin + lines[begin..].iter().position(|l| l.trim() == END)?;
    let indent = lines[begin][..lines[begin].len() - lines[begin].trim_start().len()].to_owned();
    Some(Found {
        begin,
        end,
        indent,
        hash: hash(&lines[begin + 1..end]),
    })
}

/// The block's lines as written at `indent`, markers included.
fn render(form: &BlockForm, indent: &str, lines: &[String]) -> Vec<String> {
    let mut out = vec![format!("{indent}{BEGIN}")];
    for (i, l) in lines.iter().enumerate() {
        out.push(match form {
            BlockForm::YamlList { .. } if i == 0 => format!("{indent}- {l}"),
            BlockForm::YamlList { .. } => format!("{indent}  {l}"),
            BlockForm::Shell | BlockForm::YamlMap { .. } => format!("{indent}{l}"),
        });
    }
    out.push(format!("{indent}{END}"));
    out
}

/// The hash a block of `lines` gets once written in `form`.
pub(crate) fn written_hash(form: &BlockForm, lines: &[String]) -> String {
    let r = render(form, "", lines);
    hash(&r[1..r.len() - 1])
}

fn join(lines: &[String], trailing: bool) -> String {
    let mut s = lines.join("\n");
    if trailing && !s.is_empty() {
        s.push('\n');
    }
    s
}

fn indent_of(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

/// The index just past the block of a key line at `at` (its more-indented, blank or comment lines; for a top-level
/// key, also its `- ` items at column 0), trailing blank lines left out.
fn block_end(lines: &[String], at: usize) -> usize {
    let own = indent_of(&lines[at]);
    let mut end = at + 1;
    let mut last = at + 1;
    while end < lines.len() {
        let l = &lines[end];
        let t = l.trim_start();
        let inside = t.is_empty()
            || t.starts_with('#')
            || indent_of(l) > own
            || (own == 0 && t.starts_with("- "));
        if !inside {
            break;
        }
        end += 1;
        if !t.is_empty() {
            last = end;
        }
    }
    last
}

/// The line index of `key:` among `lines[from..to]` at indentation `indent`.
fn key_line(lines: &[String], from: usize, to: usize, indent: usize, key: &str) -> Option<usize> {
    (from..to).find(|&i| {
        let l = &lines[i];
        indent_of(l) == indent
            && l.trim_start()
                .strip_prefix(key)
                .is_some_and(|r| r.trim_end().starts_with(':'))
    })
}

/// The indentation of the first child line of the key at `at`, if any.
fn child_indent(lines: &[String], at: usize, end: usize) -> Option<usize> {
    lines[at + 1..end]
        .iter()
        .find(|l| {
            let t = l.trim_start();
            !t.is_empty() && !t.starts_with('#')
        })
        .map(|l| indent_of(l))
}

/// `text` (`None`: the file is absent) with the block added in `form`.
pub(crate) fn insert(text: Option<&str>, form: &BlockForm, lines: &[String]) -> String {
    let mut all: Vec<String> = text
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    match form {
        BlockForm::Shell => {
            all.extend(render(form, "", lines));
        }
        BlockForm::YamlList { list } => match key_line(&all, 0, all.len(), 0, list) {
            Some(at) => {
                let end = block_end(&all, at);
                let indent = child_indent(&all, at, end).unwrap_or(2);
                let block = render(form, &" ".repeat(indent), lines);
                all.splice(end..end, block);
            }
            None => {
                all.push(format!("{list}:"));
                all.extend(render(form, "  ", lines));
            }
        },
        BlockForm::YamlMap { map } => {
            let (mut from, mut to, mut indent) = (0, all.len(), 0);
            for (depth, key) in map.iter().enumerate() {
                match key_line(&all, from, to, indent, key) {
                    Some(at) => {
                        let end = block_end(&all, at);
                        let child = child_indent(&all, at, end).unwrap_or(indent + 2);
                        (from, to, indent) = (at + 1, end, child);
                    }
                    None => {
                        let mut add = Vec::new();
                        for (d, k) in map[depth..].iter().enumerate() {
                            add.push(format!("{}{k}:", " ".repeat(indent + 2 * d)));
                        }
                        let inner = indent + 2 * (map.len() - depth);
                        add.extend(render(form, &" ".repeat(inner), lines));
                        all.splice(to..to, add);
                        return join(&all, true);
                    }
                }
            }
            all.splice(to..to, render(form, &" ".repeat(indent), lines));
        }
    }
    join(&all, true)
}

/// `text` with the found block replaced by `lines`, at the block's indentation.
pub(crate) fn replace(text: &str, found: &Found, form: &BlockForm, lines: &[String]) -> String {
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    all.splice(found.begin..=found.end, render(form, &found.indent, lines));
    join(&all, text.ends_with('\n'))
}

/// `text` without the found block; `None` when Forge created the file and nothing of the project's is left in it
/// (only blank lines and the keys Forge added on the way, 10.62).
pub(crate) fn remove(text: &str, found: &Found, created: bool) -> Option<String> {
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    all.drain(found.begin..=found.end);
    let empty = all.iter().all(|l| {
        let t = l.trim();
        t.is_empty() || (t.ends_with(':') && !t.contains(' '))
    });
    if created && empty {
        return None;
    }
    Some(join(&all, text.ends_with('\n')))
}
