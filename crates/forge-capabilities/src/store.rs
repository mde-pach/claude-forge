//! This machine's consent and key (05.36–05.42): `<state>/user/selector/` (directory 0700, files 0600), never in a
//! repository or under `~/.claude`. The one reader and writer of that directory.

use std::fmt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::fs::{Mode, write_atomic_mode};
use forge_core::hash::Sha256Hex;
use forge_core::world::home::Home;

use crate::error::StoreError;

/// The consent file: the disclosure's sha256 on its first line, then the time and the text consented to.
const CONSENT: &str = "consent";
/// The key file.
const KEY: &str = "key";
/// The directory's mode.
const DIR_MODE: u32 = 0o700;
/// The files' mode.
const FILE_MODE: u32 = 0o600;

/// The selector's key. It is sent only in a selector call's authorization (05.41): it has no `Display`, and its
/// `Debug` hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct SelectorKey(String);

impl SelectorKey {
    /// A key typed or read from the key variable; `None` when blank.
    pub fn new(text: &str) -> Option<SelectorKey> {
        let t = text.trim();
        (!t.is_empty()).then(|| SelectorKey(t.to_owned()))
    }

    /// The key itself, for the authorization of a selector call and nothing else.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SelectorKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SelectorKey(<hidden>)")
    }
}

/// Why the selector is not asked on this machine (05.36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffReason {
    /// `FORGE_CAPABILITIES=off` in the session's environment (05.34).
    SwitchedOff,
    /// Nobody consented to the disclosure here.
    NoConsent,
    /// The consent was given to another disclosure text (05.38).
    DisclosureChanged,
    /// Consent, but no key stored.
    NoKey,
}

impl fmt::Display for OffReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            OffReason::SwitchedOff => "FORGE_CAPABILITIES=off",
            OffReason::NoConsent => {
                "nobody consented to the capability selector on this machine (forge apply --user asks)"
            }
            OffReason::DisclosureChanged => {
                "what the capability selector is sent changed since consent was given (forge apply --user asks again)"
            }
            OffReason::NoKey => "the capability selector has no key on this machine (forge apply --user asks for it)",
        })
    }
}

/// Whether the selector is asked on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectorState {
    /// Consent to the current disclosure and a key.
    On(SelectorKey),
    /// Off, and why.
    Off(OffReason),
}

/// The consent and key directory.
#[derive(Debug, Clone)]
pub struct SelectorStore {
    dir: PathBuf,
}

impl SelectorStore {
    /// The store of the user whose state root `home` holds.
    pub fn new(home: &Home) -> SelectorStore {
        SelectorStore { dir: home.selector_dir() }
    }

    /// Whether the selector is asked here, for the disclosure in effect.
    pub fn state(&self, disclosure: &str) -> Result<SelectorState, StoreError> {
        let Some(consent) = read_optional(&self.dir.join(CONSENT))? else {
            return Ok(SelectorState::Off(OffReason::NoConsent));
        };
        let hash = Sha256Hex::of_bytes(disclosure.as_bytes());
        if consent.lines().next().map(str::trim) != Some(hash.as_str()) {
            return Ok(SelectorState::Off(OffReason::DisclosureChanged));
        }
        let key = read_optional(&self.dir.join(KEY))?.and_then(|k| SelectorKey::new(&k));
        Ok(key.map_or(SelectorState::Off(OffReason::NoKey), SelectorState::On))
    }

    /// Whether the person consented to `disclosure` here (05.37, 05.38).
    pub fn consented_to(&self, disclosure: &str) -> Result<bool, StoreError> {
        Ok(!matches!(self.state(disclosure)?, SelectorState::Off(OffReason::NoConsent | OffReason::DisclosureChanged)))
    }

    /// Records consent to `disclosure`, given at `at` (time since the Unix epoch).
    pub fn consent(&self, disclosure: &str, at: Duration) -> Result<(), StoreError> {
        let hash = Sha256Hex::of_bytes(disclosure.as_bytes());
        self.write(CONSENT, &format!("{hash}\nconsented at {}\n{disclosure}\n", at.as_secs()))
    }

    /// Stores the key, replacing any earlier one (05.39).
    pub fn store_key(&self, key: &SelectorKey) -> Result<(), StoreError> {
        self.write(KEY, &format!("{}\n", key.expose()))
    }

    fn write(&self, name: &str, text: &str) -> Result<(), StoreError> {
        let err = |path: &Path| {
            let path = path.to_path_buf();
            move |source| StoreError::Write { path, source }
        };
        std::fs::create_dir_all(&self.dir).map_err(err(&self.dir))?;
        std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(DIR_MODE)).map_err(err(&self.dir))?;
        let path = self.dir.join(name);
        write_atomic_mode(&path, text.as_bytes(), Mode::Set(FILE_MODE))
            .map_err(|e| StoreError::Write { path: e.path, source: e.source })
    }
}

/// A file's text; `None` when it does not exist.
fn read_optional(path: &Path) -> Result<Option<String>, StoreError> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(StoreError::Read { path: path.to_path_buf(), source }),
    }
}
