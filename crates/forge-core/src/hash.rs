//! SHA-256 as lowercase hex: checksums of downloads and pins, and content keys.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

/// Bytes as lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from(DIGITS[usize::from(b >> 4)]));
        s.push(char::from(DIGITS[usize::from(b & 0xf)]));
    }
    s
}

/// A string that is not a sha256 in hex.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a sha256 checksum (64 hex digits): {0:?}")]
pub struct Sha256Error(pub String);

/// A SHA-256 digest as 64 lowercase hex digits.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "String")]
#[schemars(inline, description = "", extend("pattern" = r"^[0-9a-f]{64}$"))]
pub struct Sha256Hex(String);

impl TryFrom<String> for Sha256Hex {
    type Error = Sha256Error;

    fn try_from(s: String) -> Result<Sha256Hex, Sha256Error> {
        Sha256Hex::parse(&s)
    }
}

impl Sha256Hex {
    /// Parses a checksum as written in a pin or `SHA256SUMS` (either case).
    pub fn parse(s: &str) -> Result<Sha256Hex, Sha256Error> {
        if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            Ok(Sha256Hex(s.to_ascii_lowercase()))
        } else {
            Err(Sha256Error(s.to_owned()))
        }
    }

    pub(crate) fn from_digest(digest: &[u8]) -> Sha256Hex {
        Sha256Hex(hex(digest))
    }

    /// The digest of `bytes`.
    pub fn of_bytes(bytes: &[u8]) -> Sha256Hex {
        Sha256Hex::from_digest(&Sha256::digest(bytes))
    }

    /// The digest of a file's content, streamed.
    pub fn of_file(path: &Path) -> io::Result<Sha256Hex> {
        let mut f = File::open(path)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => h.update(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(Sha256Hex::from_digest(&h.finalize()))
    }

    /// The hex digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Sha256Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
