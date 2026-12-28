//! What git holds of a path: at a revision, as it would check it out (08.11), and in the working tree, by an id that is
//! the same while the content is. A symbolic link's content is its text on both sides (08.70).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::File;

use serde::{Deserialize, Serialize};

use super::{GitError, GitRepo, PATHS_A_CALL, split_nul};
use crate::fs::{Content, Held};
use crate::hash::Sha256Hex;

/// What identifies a path's content in the working tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContentId {
    /// No file is there.
    Absent,
    /// A file, by its blob id.
    File(String),
    /// A symbolic link, by the hash of its text.
    Link(String),
    /// A file is there and cannot be read.
    Unreadable,
}

impl fmt::Display for ContentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContentId::Absent => f.write_str("absent"),
            ContentId::File(id) => write!(f, "file {id}"),
            ContentId::Link(id) => write!(f, "link {id}"),
            ContentId::Unreadable => f.write_str("unreadable"),
        }
    }
}

/// The mode git gives a symbolic link.
const LINK: &str = "120000";

impl GitRepo {
    /// The files `paths` are at `rev`, as git checks them out: line endings and filters applied. A path the revision
    /// has no file at is left out.
    pub fn checked_out(&self, rev: &str, paths: &[String]) -> Result<BTreeMap<String, Held>, GitError> {
        let mut found = BTreeMap::new();
        let mut files = Vec::new();
        for chunk in paths.chunks(PATHS_A_CALL) {
            let mut args = vec!["--literal-pathspecs", "ls-tree", "-z", rev, "--"];
            args.extend(chunk.iter().map(String::as_str));
            for record in split_nul(&self.run(&args)?) {
                // `<mode> <type> <oid>\t<path>`
                let Some((entry, path)) = record.split_once('\t') else {
                    continue;
                };
                match entry.split(' ').collect::<Vec<_>>()[..] {
                    [LINK, _, oid] => {
                        let text = self.run(&["cat-file", "blob", oid])?;
                        found.insert(path.to_owned(), Held::Link(text));
                    }
                    [_, "blob", oid] => files.push((oid.to_owned(), path.to_owned())),
                    _ => {}
                }
            }
        }
        // the batch reads one path per line: a path holding a line break is asked for alone
        let (alone, lines): (Vec<_>, Vec<_>) = files.into_iter().partition(|(_, p)| p.contains('\n'));
        for (oid, path) in alone {
            let bytes = self.run(&["cat-file", "--filters", &format!("--path={path}"), &oid])?;
            found.insert(path, Held::File(bytes));
        }
        found.extend(self.filtered(lines)?);
        Ok(found)
    }

    /// The blobs `files` (each with its path) as git checks them out, by one process.
    fn filtered(&self, files: Vec<(String, String)>) -> Result<Vec<(String, Held)>, GitError> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let input: String = files.iter().map(|(oid, path)| format!("{oid} {path}\n")).collect();
        // The size git prints is the blob's, not that of what it prints after filtering: a line no content can hold,
        // made of the hash of every content asked for, parts them instead.
        let mark = Sha256Hex::of_bytes(input.as_bytes());
        let format = format!("--batch={} %(objectname)", mark.as_str());
        let out = self.run_with_input(&["cat-file", "--filters", &format], input.into_bytes())?;
        let mut rest = &out[..];
        let mut found = Vec::new();
        for (oid, path) in files {
            let header = format!("{} {oid}\n", mark.as_str());
            let Some(content) = rest.strip_prefix(header.as_bytes()) else {
                return Err(self.unexpected("cat-file --batch --filters", &format!("no content for {path}")));
            };
            let next = format!("\n{} ", mark.as_str());
            let end = find(content, next.as_bytes()).unwrap_or(content.len().saturating_sub(1));
            found.push((path, Held::File(content[..end].to_vec())));
            rest = content.get(end + 1..).unwrap_or_default();
        }
        Ok(found)
    }

    /// Those of `paths` that `rev` has.
    pub fn held_at(&self, rev: &str, paths: &[String]) -> Result<BTreeSet<String>, GitError> {
        let mut held = BTreeSet::new();
        for chunk in paths.chunks(PATHS_A_CALL) {
            let mut args = vec!["--literal-pathspecs", "ls-tree", "-z", "--name-only", rev, "--"];
            args.extend(chunk.iter().map(String::as_str));
            held.extend(split_nul(&self.run(&args)?));
        }
        Ok(held)
    }

    /// What identifies the content of each of `paths` in the working tree; the files' by one process.
    pub fn content_ids(&self, paths: &[String]) -> Result<BTreeMap<String, ContentId>, GitError> {
        let mut ids = BTreeMap::new();
        let mut files = Vec::new();
        for path in paths {
            let at = self.root().join(path);
            let id = match std::fs::symlink_metadata(&at) {
                Ok(m) if m.is_file() && File::open(&at).is_ok() => {
                    files.push(path);
                    continue;
                }
                Ok(m) if m.is_file() => ContentId::Unreadable,
                _ => match Content::read(&at) {
                    Content::Held(held) => ContentId::Link(Sha256Hex::of_bytes(held.bytes()).as_str().to_owned()),
                    Content::Absent => ContentId::Absent,
                    Content::Unreadable => ContentId::Unreadable,
                },
            };
            ids.insert(path.clone(), id);
        }
        // git reads one path per line: a path holding a line break is hashed alone
        let (alone, lines): (Vec<&String>, Vec<&String>) = files.into_iter().partition(|p| p.contains('\n'));
        for p in alone {
            let out = self.run(&["hash-object", "--", p])?;
            ids.insert(p.clone(), ContentId::File(String::from_utf8_lossy(&out).trim().to_owned()));
        }
        if !lines.is_empty() {
            let input: String = lines.iter().map(|p| format!("{p}\n")).collect();
            let out = self.run_with_input(&["hash-object", "--stdin-paths"], input.into_bytes())?;
            let text = String::from_utf8_lossy(&out);
            ids.extend(lines.into_iter().cloned().zip(text.lines().map(|id| ContentId::File(id.to_owned()))));
        }
        Ok(ids)
    }
}

/// Where `part` first is in `bytes`.
fn find(bytes: &[u8], part: &[u8]) -> Option<usize> {
    bytes.windows(part.len()).position(|w| w == part)
}
