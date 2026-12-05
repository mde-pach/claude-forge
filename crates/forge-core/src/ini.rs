//! INI files as Python's `configparser` reads them (no interpolation): the one INI reader (`setup.cfg`, `tox.ini`,
//! `.flake8`, `mypy.ini`, `.editorconfig`-like files).
//!
//! Case rules are explicit: section names are case-sensitive; keys follow the [`KeyCase`] the caller gives
//! (`configparser` lowercases them). `[DEFAULT]` values are inherited by every section. A line indented deeper
//! than its key continues the value (joined with `\n`); `#` and `;` start comment lines.

/// How keys are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCase {
    /// Lowercased, as `configparser` does.
    Lower,
    /// As written.
    AsWritten,
}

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
    pub fn parse(text: &str, case: KeyCase) -> Result<Ini, IniError> {
        // Values as lists of lines, joined at the end; DEFAULT first.
        type Raw = Vec<(String, Vec<String>)>;
        let mut all: Vec<(String, Raw)> = vec![(DEFAULT.to_owned(), Vec::new())];
        let mut sect: Option<usize> = None;
        let mut key: Option<usize> = None;
        let mut indent_level = 0usize;
        for (n, raw) in text.lines().enumerate() {
            let line = n + 1;
            let stripped = raw.trim();
            if stripped.starts_with('#') || stripped.starts_with(';') {
                continue;
            }
            if stripped.is_empty() {
                if let (Some(sc), Some(k)) = (sect, key) {
                    all[sc].1[k].1.push(String::new());
                }
                continue;
            }
            let indent = raw.len() - raw.trim_start().len();
            if let (Some(sc), Some(k)) = (sect, key)
                && indent > indent_level
            {
                all[sc].1[k].1.push(stripped.to_owned());
                continue;
            }
            indent_level = indent;
            if let Some(inner) = stripped.strip_prefix('[')
                && let Some(close) = inner.rfind(']')
                && close > 0
            {
                let name = &inner[..close];
                key = None;
                if name == DEFAULT {
                    sect = Some(0);
                } else {
                    if all[1..].iter().any(|(s, _)| s == name) {
                        return Err(IniError::DuplicateSection { section: name.to_owned(), line });
                    }
                    all.push((name.to_owned(), Vec::new()));
                    sect = Some(all.len() - 1);
                }
                continue;
            }
            let Some(sc) = sect else {
                return Err(IniError::NoSection { line });
            };
            let Some(pos) = stripped.find(['=', ':']) else {
                return Err(IniError::NotAKey { line });
            };
            let k = stripped[..pos].trim();
            let k = match case {
                KeyCase::Lower => k.to_lowercase(),
                KeyCase::AsWritten => k.to_owned(),
            };
            let v = stripped[pos + 1..].trim().to_owned();
            let (section, entries) = &mut all[sc];
            if entries.iter().any(|(ek, _)| *ek == k) {
                return Err(IniError::DuplicateKey { section: section.clone(), key: k, line });
            }
            entries.push((k, vec![v]));
            key = Some(entries.len() - 1);
        }
        let join = |raw: Raw| -> Vec<(String, String)> {
            raw.into_iter().map(|(k, v)| (k, v.join("\n").trim_end().to_owned())).collect()
        };
        let mut it = all.into_iter();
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

    /// One value of a section (`DEFAULT` included); `key` is compared as stored (see [`KeyCase`]).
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
