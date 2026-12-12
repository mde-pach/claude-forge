//! The version cache (06.12): what each executable identity reports (and the other answers kept by identity:
//! environments' asks and probes, 03.68, 03.69, and provided values, 06.151), kept in `<state>/facts/tool-versions.json`
//! across runs until the identity changes, the most recently used entries kept. A value with an owner: the
//! resolver holds it, [`VersionCache::save`] writes it back.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use forge_core::fs::write_atomic;
use forge_core::version::Version;
use forge_core::world::home::Home;
use serde::{Deserialize, Serialize};

/// The file under `<state>/facts/`.
const FILE: &str = "tool-versions.json";

/// An executable's identity: its path, size and modification time, and those of the file it resolves to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Identity(String);

impl Identity {
    /// The identity of the executable at `path`; `None` when it cannot be read.
    pub fn of(path: &Path) -> Option<Identity> {
        let link = fs::symlink_metadata(path).ok()?;
        let real_path = fs::canonicalize(path).ok()?;
        let real = fs::metadata(&real_path).ok()?;
        Some(Identity(format!(
            "{}|{}|{}|{}|{}|{}",
            path.display(),
            link.size(),
            link.mtime(),
            real_path.display(),
            real.size(),
            real.mtime()
        )))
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

/// The entries kept (06.12).
const ENTRIES: usize = 200;

/// The cross-run version cache.
#[derive(Debug)]
pub struct VersionCache {
    file: PathBuf,
    stored: std::sync::Mutex<Stored>,
    loaded: OnceLock<()>,
}

impl VersionCache {
    /// The cache of `home`; read on first use.
    pub fn new(home: &Home) -> VersionCache {
        VersionCache {
            file: home.facts_dir().join(FILE),
            stored: std::sync::Mutex::new(Stored::default()),
            loaded: OnceLock::new(),
        }
    }

    fn load(&self) {
        self.loaded.get_or_init(|| {
            let read: Option<Stored> = fs::read(&self.file).ok().and_then(|b| serde_json::from_slice(&b).ok());
            if let (Some(s), Ok(mut st)) = (read, self.stored.lock()) {
                *st = s;
            }
        });
    }

    fn key(identity: &Identity, args: &[String]) -> String {
        format!("{}|{}", identity.0, args.join(" "))
    }

    /// What `identity` reported for `args`, when known.
    pub fn get(&self, identity: &Identity, args: &[String]) -> Option<Version> {
        self.load();
        let mut st = self.stored.lock().ok()?;
        st.counter += 1;
        let now = st.counter;
        let e = st.entries.get_mut(&Self::key(identity, args))?;
        e.used = now;
        Version::parse(&e.version).ok()
    }

    /// Remembers what `identity` reported for `args`.
    pub fn put(&self, identity: &Identity, args: &[String], version: &Version) {
        self.keep(&Self::key(identity, args), &version.to_string());
    }

    /// The text kept under `key` (an environment's or a provider's answer, 03.68, 06.151), when known.
    pub fn answer(&self, key: &str) -> Option<String> {
        self.load();
        let mut st = self.stored.lock().ok()?;
        st.counter += 1;
        let now = st.counter;
        let e = st.entries.get_mut(key)?;
        e.used = now;
        Some(e.version.clone())
    }

    /// Keeps `text` under `key`.
    pub fn keep(&self, key: &str, text: &str) {
        self.load();
        let Ok(mut st) = self.stored.lock() else {
            return;
        };
        st.counter += 1;
        let used = st.counter;
        st.entries.insert(key.to_owned(), Entry { version: text.to_owned(), used });
        let over = st.entries.len().saturating_sub(ENTRIES);
        if over > 0 {
            let mut by_age: Vec<(u64, String)> = st.entries.iter().map(|(k, e)| (e.used, k.clone())).collect();
            by_age.sort();
            for (_, k) in by_age.into_iter().take(over) {
                st.entries.remove(&k);
            }
        }
    }

    /// Writes the cache back; a cache that cannot be written only costs time on the next run.
    pub fn save(&self) {
        if self.loaded.get().is_none() {
            return;
        }
        let Ok(st) = self.stored.lock() else { return };
        if let (Ok(bytes), Some(dir)) = (serde_json::to_vec(&*st), self.file.parent()) {
            let _ = fs::create_dir_all(dir);
            let _ = write_atomic(&self.file, &bytes);
        }
    }
}

/// The first `x.y` or `x.y.z` in `text` (spec 06 "Version"): a missing number counts as 0.
pub fn version_in(text: &str) -> Option<Version> {
    static RE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(\d+)\.(\d+)(?:\.(\d+))?").ok()).as_ref()?;
    let c = re.captures(text)?;
    let n = |i: usize| c.get(i).map_or("0", |m| m.as_str());
    Version::parse(&format!("{}.{}.{}", n(1), n(2), n(3))).ok()
}
