//! A server's Unix socket: its address (06.124's long-path rule), binding it once (06.116), knowing whether it is
//! still the server's own (an orphan stops), and the one-JSON-object-per-line exchange the control requests and the
//! type service use (06.127).

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use forge_core::hash::hex;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::error::{CallError, ServiceError};

/// The longest socket path `bind` takes everywhere (macOS's `sun_path` is 104 bytes, Linux's 108, with the NUL).
const SUN_PATH_MAX: usize = 103;

/// The address a server binds for `path`: `path` itself when it fits, else `<tmpdir>/forge-<16 hex>.sock` (06.124).
pub fn address(path: &Path, tmpdir: &Path) -> PathBuf {
    if path.as_os_str().len() <= SUN_PATH_MAX {
        return path.to_path_buf();
    }
    let digest = Sha256::digest(path.as_os_str().as_encoded_bytes());
    tmpdir.join(format!("forge-{}.sock", hex(&digest[..8])))
}

/// Makes `at` a link to the socket `to` (06.124), replacing what is there; nothing when it already is one.
pub fn link(at: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::read_link(at).is_ok_and(|t| t == to) {
        return Ok(());
    }
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = at.with_extension(format!("link-{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    std::os::unix::fs::symlink(to, &tmp)?;
    std::fs::rename(&tmp, at)
}

/// The identity of the socket file (device, inode); `None` when it is gone.
fn identity(path: &Path) -> Option<(u64, u64)> {
    std::fs::symlink_metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

/// A socket this server bound.
#[derive(Debug)]
pub struct Bound {
    path: PathBuf,
    identity: Option<(u64, u64)>,
}

impl Bound {
    /// Binds `path`. Refuses when a server already answers there (06.116); a dead server's file is replaced.
    pub fn bind(path: &Path) -> Result<(UnixListener, Bound), ServiceError> {
        if UnixStream::connect(path).is_ok() {
            return Err(ServiceError::AlreadyServing(path.to_path_buf()));
        }
        let bind_error = |why: String| ServiceError::Bind { path: path.to_path_buf(), why };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| bind_error(e.to_string()))?;
        }
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(bind_error(e.to_string())),
        }
        let listener = UnixListener::bind(path).map_err(|e| bind_error(e.to_string()))?;
        Ok((listener, Bound { path: path.to_path_buf(), identity: identity(path) }))
    }

    /// Whether the socket file is still the one this server bound (not removed, not taken over by another server).
    pub fn still_ours(&self) -> bool {
        self.identity.is_some() && identity(&self.path) == self.identity
    }

    /// Whether the repository `root` and the socket are still there, looked at once every `every` (`checked`: when
    /// last); `true` in between.
    pub fn kept(&self, root: &Path, checked: &mut Instant, every: Duration) -> bool {
        if checked.elapsed() < every {
            return true;
        }
        *checked = Instant::now();
        root.is_dir() && self.still_ours()
    }

    /// Removes the socket file when it is still ours, after waking a blocked `accept`.
    pub fn release(&self) {
        if self.still_ours() {
            let _ = UnixStream::connect(&self.path);
            let _ = std::fs::remove_file(&self.path);
        }
    }

    /// The address.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Sends one request as a JSON line on a new connection to `addr` and reads one JSON line back, within `wait`.
pub fn call<Q: Serialize, A: DeserializeOwned>(addr: &Path, request: &Q, wait: Duration) -> Result<A, CallError> {
    opened(addr, request, wait).map(|(_, answer)| answer)
}

/// One request and its answer, waited for in slices of `slice`: when one ends with no answer, `more` says whether
/// to wait another (06.162).
pub fn call_while<Q: Serialize, A: DeserializeOwned>(
    addr: &Path,
    request: &Q,
    slice: Duration,
    mut more: impl FnMut() -> bool,
) -> Result<A, CallError> {
    let stream = UnixStream::connect(addr).map_err(|e| CallError::NotRunning(e.to_string()))?;
    let _ = stream.set_read_timeout(Some(slice));
    let _ = stream.set_write_timeout(Some(slice));
    let mut line = serde_json::to_vec(request).map_err(|e| CallError::Unreadable(e.to_string()))?;
    line.push(b'\n');
    let mut writer = &stream;
    writer.write_all(&line).map_err(|e| CallError::NotRunning(e.to_string()))?;
    let mut reader = BufReader::new(&stream);
    let mut answer = String::new();
    loop {
        match reader.read_line(&mut answer) {
            Ok(0) => return Err(CallError::Closed),
            Ok(_) => return serde_json::from_str(&answer).map_err(|e| CallError::Unreadable(e.to_string())),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) && more() => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return Err(CallError::Timeout);
            }
            Err(e) => return Err(CallError::NotRunning(e.to_string())),
        }
    }
}

/// One request and its answer, the connection kept open: what it asked lasts while the caller holds it.
pub fn opened<Q: Serialize, A: DeserializeOwned>(
    addr: &Path,
    request: &Q,
    wait: Duration,
) -> Result<(UnixStream, A), CallError> {
    let stream = UnixStream::connect(addr).map_err(|e| CallError::NotRunning(e.to_string()))?;
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let mut line = serde_json::to_vec(request).map_err(|e| CallError::Unreadable(e.to_string()))?;
    line.push(b'\n');
    let mut writer = &stream;
    writer.write_all(&line).map_err(|e| CallError::NotRunning(e.to_string()))?;
    let mut reader = BufReader::new(&stream);
    let mut answer = String::new();
    match reader.read_line(&mut answer) {
        Ok(0) => Err(CallError::Closed),
        Ok(_) => {
            let answer = serde_json::from_str(&answer).map_err(|e| CallError::Unreadable(e.to_string()))?;
            drop(reader);
            Ok((stream, answer))
        }
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Err(CallError::Timeout),
        Err(e) => Err(CallError::NotRunning(e.to_string())),
    }
}

/// Serves one connection of JSON-line requests: each line read is answered by `answer` with one line, until the
/// client closes. An unreadable line gets `unreadable(why)`.
pub fn serve_lines<Q, A>(stream: UnixStream, mut answer: impl FnMut(Q) -> A, unreadable: impl Fn(String) -> A)
where
    Q: DeserializeOwned,
    A: Serialize,
{
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        let a = match serde_json::from_str::<Q>(&line) {
            Ok(q) => answer(q),
            Err(e) => unreadable(e.to_string()),
        };
        let Ok(mut out) = serde_json::to_vec(&a) else {
            return;
        };
        out.push(b'\n');
        if writer.write_all(&out).is_err() {
            return;
        }
    }
}
