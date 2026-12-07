//! INI files as Python's `configparser` reads them (no interpolation): the one INI reader.
//!
//! Section names are case-sensitive; keys are lowercased, as `configparser` does. `[DEFAULT]` values are inherited by every section. A line indented deeper
//! than its key continues the value (joined with `\n`); `#` and `;` start comment lines.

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
}

const DEFAULT: &str = "DEFAULT";
impl Ini {
    /// Parses `text`.
    pub fn parse(text: &str) -> Result<Ini, IniError> {
        let mut r = Reader { all: vec![(DEFAULT.to_owned(), Vec::new())], sect: None, key: None, indent_level: 0 };
        for (n, raw) in text.lines().enumerate() {
            r.line(raw, n + 1)?;
        }
        let join = |raw: Raw| -> Vec<(String, String)> {
            raw.into_iter().map(|(k, v)| (k, v.join("\n").trim_end().to_owned())).collect()
        };
        let mut it = r.all.into_iter();
        let defaults = join(it.next().map(|d| d.1).unwrap_or_default());
        Ok(Ini { defaults, sections: it.map(|(s, e)| (s, join(e))).collect() })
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

/// A section's keys with their values as lists of lines, joined at the end.
type Raw = Vec<(String, Vec<String>)>;

/// The sections read so far (DEFAULT first), the current section and key, and the indent of the last key line.
struct Reader {
    all: Vec<(String, Raw)>,
    sect: Option<usize>,
    key: Option<usize>,
    indent_level: usize,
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
        entries.push((k, vec![v]));
        self.key = Some(entries.len() - 1);
        Ok(())
    }
}
