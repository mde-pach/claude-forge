//! `file://` URIs of paths, as language servers write them.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, percent_encode};

/// Every byte but `A-Z a-z 0-9 - . _ ~ /` is percent-encoded.
const ENCODED: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~').remove(b'/');

/// The `file://` URI of a path, percent-encoded: its name in its folder's real path, so a link has its own and a file
/// that is gone the one it had.
pub fn uri(path: &Path) -> String {
    let real = path.parent().zip(path.file_name()).and_then(|(dir, name)| Some(dir.canonicalize().ok()?.join(name)));
    let real = real.unwrap_or_else(|| path.to_path_buf());
    format!("file://{}", percent_encode(real.as_os_str().as_bytes(), ENCODED))
}

/// The path of a `file://` URI; any other text is taken as a path.
pub fn path_of(uri: &str) -> PathBuf {
    match uri.strip_prefix("file://") {
        Some(rest) => PathBuf::from(OsString::from_vec(percent_decode_str(rest).collect())),
        None => PathBuf::from(uri),
    }
}
