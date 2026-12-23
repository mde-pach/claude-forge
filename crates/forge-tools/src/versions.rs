//! The version cache (06.12): what each executable identity reports (and the other answers kept by identity:
//! environments' asks and probes, 03.68, 03.69, and provided values, 06.151), kept in `<state>/facts/tool-versions.json`
//! across runs until the identity changes, the most recently used entries kept. A value with an owner: the
//! resolver holds it, [`VersionCache::save`] writes it back.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use forge_core::fs::Identity as EntryIdentity;
use forge_core::state::StateFile;
use forge_core::version::Version;
use forge_core::world::home::Home;
use serde::{Deserialize, Serialize};

/// A file's identity: its path and what the file system says of it (03.65), and those of the file it resolves to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Identity(String);

impl Identity {
    /// The identity of the file at `path`; `None` when it cannot be read.
    pub fn of(path: &Path) -> Option<Identity> {
        let real = fs::canonicalize(path).ok()?;
        let state = |p: &Path| {
            let EntryIdentity { len, modified_ns, changed_ns, inode, mode } = EntryIdentity::of_entry(p)?;
            Some(format!("{}|{len}|{modified_ns}|{changed_ns}|{inode}|{mode}", p.display()))
        };
        Some(Identity(format!("{}|{}", state(path)?, state(&real)?)))
    }

    /// The identity of `path` as one part of a key: a file that is not there has its own.
    pub fn part(path: &Path) -> String {
        Identity::of(path).map_or_else(|| format!("{}|-", path.display()), |i| i.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// What the executable reported for these version words.
    version: String,
    /// When it was last used, on the cache's own counter.
    used: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    counter: u64,
    entries: BTreeMap<String, Entry>,
}

impl Stored {
    /// Keeps `text` under `key` as the most recently used entry, the least recently used past [`ENTRIES`] dropped.
    fn keep(&mut self, key: &str, text: &str) {
        self.counter += 1;
        self.entries.insert(key.to_owned(), Entry { version: text.to_owned(), used: self.counter });
        let over = self.entries.len().saturating_sub(ENTRIES);
        if over > 0 {
            let mut by_age: Vec<(u64, String)> = self.entries.iter().map(|(k, e)| (e.used, k.clone())).collect();
            by_age.sort();
            for (_, k) in by_age.into_iter().take(over) {
                self.entries.remove(&k);
            }
        }
    }
}

/// The entries kept (06.12).
const ENTRIES: usize = 200;

/// The cross-run version cache: read once, the entries this process kept written back by [`VersionCache::save`].
#[derive(Debug)]
pub struct VersionCache {
    file: StateFile<Stored>,
    stored: std::sync::Mutex<Stored>,
    /// The keys this process used or kept: what [`VersionCache::save`] writes.
    kept: std::sync::Mutex<BTreeSet<String>>,
    loaded: OnceLock<()>,
}

impl VersionCache {
    /// The cache of `home`; read on first use.
    pub fn new(home: &Home) -> VersionCache {
        VersionCache {
            file: StateFile::new(home, home.tool_versions()),
            stored: std::sync::Mutex::new(Stored::default()),
            kept: std::sync::Mutex::new(BTreeSet::new()),
            loaded: OnceLock::new(),
        }
    }

    fn load(&self) {
        self.loaded.get_or_init(|| {
            if let Ok(mut st) = self.stored.lock() {
                *st = self.file.read();
            }
        });
    }

    fn key(identity: &Identity, args: &[String]) -> String {
        format!("{}|{}", identity.0, args.join(" "))
    }

    /// What `identity` reported for `args`, when known.
    pub fn get(&self, identity: &Identity, args: &[String]) -> Option<Version> {
        Version::parse(&self.answer(&Self::key(identity, args))?).ok()
    }

    /// Remembers what `identity` reported for `args`.
    pub fn put(&self, identity: &Identity, args: &[String], version: &Version) {
        self.keep(&Self::key(identity, args), &version.to_string());
    }

    /// The text kept under `key` (an environment's or a provider's answer, 03.68, 06.151), when known; it is now the
    /// most recently used.
    pub fn answer(&self, key: &str) -> Option<String> {
        self.load();
        let text = self.stored.lock().ok()?.entries.get(key)?.version.clone();
        self.keep(key, &text);
        Some(text)
    }

    /// Keeps `text` under `key`.
    pub fn keep(&self, key: &str, text: &str) {
        self.load();
        if let (Ok(mut st), Ok(mut kept)) = (self.stored.lock(), self.kept.lock()) {
            st.keep(key, text);
            kept.insert(key.to_owned());
        }
    }

    /// Writes the entries this process kept into the cache as it is now; a cache that cannot be written only costs
    /// time on the next run.
    pub fn save(&self) {
        let (Ok(st), Ok(kept)) = (self.stored.lock(), self.kept.lock()) else { return };
        if kept.is_empty() {
            return;
        }
        let mut mine: Vec<(&String, &Entry)> = st.entries.iter().filter(|(k, _)| kept.contains(*k)).collect();
        mine.sort_by_key(|(_, e)| e.used);
        let _ = self.file.update(|now| {
            for (key, entry) in mine {
                now.keep(key, &entry.version);
            }
        });
    }
}
