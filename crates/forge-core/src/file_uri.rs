//! `file://` URIs of paths, as language servers write them.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

/// Every byte but `A-Z a-z 0-9 - . _ ~ /` is percent-encoded.
const ENCODED: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~').remove(b'/');

/// The `file://` URI of a path (its real path when it exists), percent-encoded.
pub fn uri(path: &Path) -> String {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    format!("file://{}", utf8_percent_encode(&real.to_string_lossy(), ENCODED))
}

/// The path of a `file://` URI; any other text is taken as a path.
pub fn path_of(uri: &str) -> PathBuf {
    match uri.strip_prefix("file://") {
        Some(rest) => PathBuf::from(OsString::from_vec(percent_decode_str(rest).collect())),
        None => PathBuf::from(uri),
    }
}
