//! This machine's consent and key (05.36–05.42): `<state>/user/selector/` (directory 0700, files 0600), never in a
//! repository or under `~/.claude`. The one reader and writer of that directory.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::fs::{Lock, Mode, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::state::STATE_WAIT;
use forge_core::world::home::Home;

use crate::error::StoreError;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OffReason {
    /// Nobody consented to the disclosure here.
    #[error("nobody consented to the capability selector on this machine ({} apply --user asks)", forge_core::PROGRAM)]
    NoConsent,
    /// The consent was given to another disclosure text (05.38).
    #[error(
        "what the capability selector is sent changed since consent was given ({} apply --user asks again)",
        forge_core::PROGRAM
    )]
    DisclosureChanged,
    /// Consent, but no key stored.
    #[error("the capability selector has no key on this machine ({} apply --user asks for it)", forge_core::PROGRAM)]
    NoKey,
}

/// Whether the selector is asked on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectorState {
    /// Consent to the current disclosure and a key.
    On(SelectorKey),
    /// Off, and why.
    Off(OffReason),
}

/// The consent file (the disclosure's sha256 on its first line, then the time and the text consented to) and the key
/// file. They hold what the person decided and typed: Forge cannot rebuild them, so one that cannot be read is an
/// error, never an absent consent.
#[derive(Debug, Clone)]
pub struct SelectorStore {
    consent: PathBuf,
    key: PathBuf,
}

impl SelectorStore {
    /// The store of the user whose state root `home` holds.
    pub fn new(home: &Home) -> SelectorStore {
        SelectorStore { consent: home.selector_consent(), key: home.selector_key() }
    }

    /// Whether the selector is asked here, for the disclosure in effect.
    pub fn state(&self, disclosure: &str) -> Result<SelectorState, StoreError> {
        let Some(consent) = read_optional(&self.consent)? else {
            return Ok(SelectorState::Off(OffReason::NoConsent));
        };
        let hash = Sha256Hex::of_bytes(disclosure.as_bytes());
        if consent.lines().next().map(str::trim) != Some(hash.as_str()) {
            return Ok(SelectorState::Off(OffReason::DisclosureChanged));
        }
        let key = read_optional(&self.key)?.and_then(|k| SelectorKey::new(&k));
        Ok(key.map_or(SelectorState::Off(OffReason::NoKey), SelectorState::On))
    }

    /// Whether the person consented to `disclosure` here (05.37, 05.38).
    pub fn consented_to(&self, disclosure: &str) -> Result<bool, StoreError> {
        Ok(!matches!(self.state(disclosure)?, SelectorState::Off(OffReason::NoConsent | OffReason::DisclosureChanged)))
    }

    /// Records consent to `disclosure`, given at `at` (time since the Unix epoch).
    pub fn consent(&self, disclosure: &str, at: Duration) -> Result<(), StoreError> {
        let hash = Sha256Hex::of_bytes(disclosure.as_bytes());
        write(&self.consent, &format!("{hash}\nconsented at {}\n{disclosure}\n", at.as_secs()))
    }

    /// Stores the key, replacing any earlier one (05.39).
    pub fn store_key(&self, key: &SelectorKey) -> Result<(), StoreError> {
        write(&self.key, &format!("{}\n", key.expose()))
    }
}

/// Writes `text` at `path`, privately, under its lock (12.44).
fn write(path: &Path, text: &str) -> Result<(), StoreError> {
    let _lock = Lock::of(path, STATE_WAIT)?;
    write_atomic(path, text.as_bytes(), Mode::Private).map_err(|e| StoreError::Write { path: e.path, source: e.source })
}

/// A file's text; `None` when it does not exist.
fn read_optional(path: &Path) -> Result<Option<String>, StoreError> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(StoreError::Read { path: path.to_path_buf(), source }),
    }
}
