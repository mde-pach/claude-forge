//! INI files as Python's `configparser` reads them (no interpolation): the one INI reader.
//!
//! Section names are case-sensitive; keys are lowercased, as `configparser` does. `[DEFAULT]` values are inherited by every section. A line indented deeper
//! than its key continues the value (joined with `\n`); `#` and `;` start comment lines. [`add_key`], [`add_missing`]
//! and [`extend`] edit the text in place, at the lines the reader gives.

use crate::lines::splice;

/// What makes a text not INI.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IniError {
    /// A key before any `[section]`.
    #[error("a key before any section header (line {line})")]
    NoSection {
        /// The line (from 1).
        line: usize,
    },
    /// A line that is neither a section, a key, a comment nor a continuation.
    #[error("not a key = value line (line {line})")]
    NotAKey {
        /// The line (from 1).
        line: usize,
    },
    /// A section header repeated.
    #[error("section [{section}] appears twice (line {line})")]
    DuplicateSection {
        /// The section.
        section: String,
        /// The line (from 1).
        line: usize,
    },
    /// A key repeated in one section.
    #[error("key {key:?} appears twice in [{section}] (line {line})")]
    DuplicateKey {
        /// The section.
        section: String,
        /// The key.
        key: String,
        /// The line (from 1).
        line: usize,
    },
}

/// A parsed INI file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ini {
    defaults: Vec<(String, String)>,
    sections: Vec<(String, Vec<(String, String)>)>,
    /// Where each header and each key is, in file order.
    places: Vec<Place>,
}

/// The lines (from 0) of a section's header, or of a key and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    section: String,
    /// The key, lowercased; `None` for the header.
    key: Option<String>,
    first: usize,
    /// Its last line that is not blank.
    last: usize,
    /// The line of each line of its value.
    value: Vec<usize>,
}

const DEFAULT: &str = "DEFAULT";
impl Ini {
    /// Parses `text`.
    pub fn parse(text: &str) -> Result<Ini, IniError> {
        let mut r = Reader {
            all: vec![(DEFAULT.to_owned(), Vec::new())],
            sect: None,
            key: None,
            indent_level: 0,
            places: Vec::new(),
        };
        for (n, raw) in text.lines().enumerate() {
            r.line(raw, n + 1)?;
        }
        let join = |raw: Raw| -> Vec<(String, String)> {
            raw.into_iter().map(|(k, v)| (k, v.join("\n").trim_end().to_owned())).collect()
        };
        let mut it = r.all.into_iter();
        let defaults = join(it.next().map(|d| d.1).unwrap_or_default());
        Ok(Ini { defaults, sections: it.map(|(s, e)| (s, join(e))).collect(), places: r.places })
    }

    /// The section names, in file order (`DEFAULT` excluded).
    pub fn sections(&self) -> impl Iterator<Item = &str> {
        self.sections.iter().map(|(s, _)| s.as_str())
    }

    /// Whether the section exists.
    pub fn has_section(&self, name: &str) -> bool {
        self.sections.iter().any(|(s, _)| s == name)
    }

    /// A section's items, `DEFAULT`'s first then its own (overriding), as `parser[section].items()` gives them;
    /// empty for a missing section.
    pub fn items(&self, section: &str) -> Vec<(String, String)> {
        let Some((_, own)) = self.sections.iter().find(|(s, _)| s == section) else {
            return Vec::new();
        };
        let mut out = self.defaults.clone();
        for (k, v) in own {
            match out.iter_mut().find(|(ek, _)| ek == k) {
                Some(e) => e.1.clone_from(v),
                None => out.push((k.clone(), v.clone())),
            }
        }
        out
    }

    /// One value of a section (`DEFAULT` included); `key` is compared lowercased as stored.
    pub fn get(&self, section: &str, key: &str) -> Option<String> {
        self.items(section).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// The file as JSON: `{section: {key: value}}`, each section with `DEFAULT`'s values.
    pub fn to_json(&self) -> serde_json::Value {
        let sections = self.sections().map(|s| {
            let items = self.items(s).into_iter().map(|(k, v)| (k, serde_json::Value::String(v))).collect();
            (s.to_owned(), serde_json::Value::Object(items))
        });
        serde_json::Value::Object(sections.collect())
    }
}

/// The line (from 1) in `text` of what `path` names in the file's JSON: a section, its key (`DEFAULT`'s where it is
/// inherited), or a line of the key's value by its index; `None` when it is not there or the text does not parse.
pub fn line_of(text: &str, path: &crate::keypath::Segments) -> Option<u32> {
    let ini = Ini::parse(text).ok()?;
    let (section, key, index) = match path.segments() {
        [section] => (section, None, None),
        [section, key] => (section, Some(key), None),
        [section, key, index] => (section, Some(key), Some(index.parse::<usize>().ok()?)),
        _ => return None,
    };
    let of = |section: &str| ini.places.iter().find(|p| p.section == section && p.key.as_ref() == key);
    let place = of(section).or_else(|| of(DEFAULT).filter(|_| key.is_some()))?;
    let line = index.map_or(Some(place.first), |i| place.value.get(i).copied())?;
    Some(crate::lines::number(line))
}

/// `text` with `line` put after its line `at` (from 0).
fn insert_after(text: &str, at: usize, line: &str) -> String {
    splice(text, at + 1..at + 1, &[line])
}

/// `text` with `key = value` added at the end of `section`, which is added when `text` lacks it.
pub fn add_key(text: &str, section: &str, key: &str, value: &str) -> Result<String, IniError> {
    let ini = Ini::parse(text)?;
    let entry = format!("{key} = {value}");
    Ok(match ini.places.iter().rfind(|p| p.section == section) {
        Some(end) => insert_after(text, end.last, &entry),
        None => {
            let header = format!("[{section}]");
            let lines = [String::new(), header, entry];
            let blank_ends = text.lines().last().is_none_or(|l| l.trim().is_empty());
            splice(text, usize::MAX..usize::MAX, &lines[usize::from(blank_ends)..])
        }
    })
}

/// `text` with the `keys` that `section` lacks added at its end, and those keys. The section `""` is the lines before
/// the first header, which `configparser` has no name for (an `.npmrc`): there a line is `key=value` or a key alone,
/// its case kept, and what follows the first header is not read.
pub fn add_missing<'k>(
    text: &str,
    section: &str,
    keys: impl IntoIterator<Item = (&'k String, &'k String)>,
) -> Result<(String, Vec<(String, String)>), IniError> {
    let mut out = text.to_owned();
    let mut added = Vec::new();
    for (key, value) in keys {
        if section.is_empty() {
            let Some(at) = top_place(&out, key) else { continue };
            out = splice(&out, at..at, &[format!("{key} = {value}")]);
        } else {
            if Ini::parse(&out)?.get(section, &key.to_lowercase()).is_some() {
                continue;
            }
            out = add_key(&out, section, key, value)?;
        }
        added.push((key.clone(), value.clone()));
    }
    Ok((out, added))
}

/// The line where `key` is added before the first header of `text`: after the last key there, else before the comment
/// lines right above the header; `None` when the key is there.
fn top_place(text: &str, key: &str) -> Option<usize> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let header = lines.iter().position(|l| l.starts_with('['));
    let top = &lines[..header.unwrap_or(lines.len())];
    let comment = |l: &str| l.starts_with(['#', ';']);
    let is_key = |l: &str| !l.is_empty() && !comment(l);
    if top.iter().any(|l| is_key(l) && l.split('=').next().is_some_and(|k| k.trim() == key)) {
        return None;
    }
    Some(match top.iter().rposition(|l| is_key(l)) {
        Some(last) => last + 1,
        None if header.is_none() => top.len(),
        None => top.iter().rposition(|l| !comment(l)).map_or(0, |blank| blank + 1),
    })
}

/// `text` with `more` added at the end of the value of `key` in `section`, on a line of its own where the value has
/// several; the key is added when the section lacks it.
pub fn extend(text: &str, section: &str, key: &str, more: &str) -> Result<String, IniError> {
    let ini = Ini::parse(text)?;
    let lowered = key.to_lowercase();
    let place = ini.places.iter().find(|p| p.section == section && p.key.as_ref() == Some(&lowered));
    let Some(place) = place else {
        return add_key(text, section, key, more);
    };
    let last = text.lines().nth(place.last).unwrap_or_default();
    if place.first < place.last {
        let indent = &last[..last.len() - last.trim_start().len()];
        return Ok(insert_after(text, place.last, &format!("{indent}{more}")));
    }
    Ok(splice(text, place.last..place.last + 1, &[format!("{} {more}", last.trim_end())]))
}

/// A section's keys with their values as lists of lines, joined at the end.
type Raw = Vec<(String, Vec<String>)>;

/// The sections read so far (DEFAULT first), the current section and key, and the indent of the last key line.
struct Reader {
    all: Vec<(String, Raw)>,
    sect: Option<usize>,
    key: Option<usize>,
    indent_level: usize,
    places: Vec<Place>,
}

impl Reader {
    fn line(&mut self, raw: &str, line: usize) -> Result<(), IniError> {
        let stripped = raw.trim();
        if stripped.starts_with(['#', ';']) {
            return Ok(());
        }
        let indent = raw.len() - raw.trim_start().len();
        // A blank line, or one indented deeper than its key, continues the value.
        if stripped.is_empty() || indent > self.indent_level {
            if let Some(lines) = self.value() {
                lines.push(stripped.to_owned());
                if let Some(place) = self.places.last_mut() {
                    place.value.push(line - 1);
                    if !stripped.is_empty() {
                        place.last = line - 1;
                    }
                }
                return Ok(());
            }
            if stripped.is_empty() {
                return Ok(());
            }
        }
        self.indent_level = indent;
        match stripped.strip_prefix('[').and_then(|inner| Some(&inner[..inner.rfind(']').filter(|&c| c > 0)?])) {
            Some(name) => self.section(name, line),
            None => self.entry(stripped, line),
        }
    }

    /// The lines of the value being read.
    fn value(&mut self) -> Option<&mut Vec<String>> {
        Some(&mut self.all[self.sect?].1[self.key?].1)
    }

    fn section(&mut self, name: &str, line: usize) -> Result<(), IniError> {
        self.key = None;
        let index = match self.all.iter().position(|(s, _)| s == name) {
            Some(0) => 0,
            Some(_) => return Err(IniError::DuplicateSection { section: name.to_owned(), line }),
            None => {
                self.all.push((name.to_owned(), Vec::new()));
                self.all.len() - 1
            }
        };
        self.sect = Some(index);
        self.places.push(Place {
            section: name.to_owned(),
            key: None,
            first: line - 1,
            last: line - 1,
            value: Vec::new(),
        });
        Ok(())
    }

    fn entry(&mut self, stripped: &str, line: usize) -> Result<(), IniError> {
        let sc = self.sect.ok_or(IniError::NoSection { line })?;
        let pos = stripped.find(['=', ':']).ok_or(IniError::NotAKey { line })?;
        let k = stripped[..pos].trim().to_lowercase();
        let v = stripped[pos + 1..].trim().to_owned();
        let (section, entries) = &mut self.all[sc];
        if entries.iter().any(|(ek, _)| *ek == k) {
            return Err(IniError::DuplicateKey { section: section.clone(), key: k, line });
        }
        self.places.push(Place {
            section: section.clone(),
            key: Some(k.clone()),
            first: line - 1,
            last: line - 1,
            value: vec![line - 1],
        });
        entries.push((k, vec![v]));
        self.key = Some(entries.len() - 1);
        Ok(())
    }
}
