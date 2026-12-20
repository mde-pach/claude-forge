//! Downloads (spec 12): one HTTP client, HTTPS only (plain HTTP only to the loopback host, for local mirrors and
//! tests), the platform's certificate store, the proxies of the environment, user agent `claude-forge/<version>`.
//! A release mirror (`<config>/downloads.yaml`, 12.54) takes every `https://` download: `https://<rest>` is fetched
//! as `<mirror>/<rest>`.
//!
//! The clients and the mirror are read on first use, so a process that never downloads pays nothing for them.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use sha2::{Digest, Sha256};

use serde::Deserialize;

use crate::hash::Sha256Hex;
use crate::world::env::Env;

/// A download failed.
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    /// The URL is not `https://` (nor plain `http://` to the loopback host).
    #[error("refused to download {0}: only https:// URLs are allowed")]
    Insecure(String),
    /// The release mirror's configuration cannot be used (12.54): nothing is downloaded.
    #[error("the release mirror's configuration {0}")]
    Mirror(String),
    /// The network or the TLS handshake failed.
    #[error("network error: {0}")]
    Network(String),
    /// Nothing came back within the timeout.
    #[error("timed out")]
    TimedOut,
    /// The server answered with an error status.
    #[error("the server answered HTTP {0}")]
    Status(u16),
    /// The body is larger than the limit.
    #[error("the download is larger than {0} bytes")]
    TooLarge(u64),
    /// The body's sha256 is not the expected one.
    #[error("checksum mismatch: expected {expected}, got {actual}")]
    Checksum {
        /// The expected digest.
        expected: Sha256Hex,
        /// The body's digest.
        actual: Sha256Hex,
    },
    /// The body could not be written.
    #[error("cannot write {}: {source}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
}

impl From<ureq::Error> for HttpError {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(s) => HttpError::Status(s),
            other => HttpError::Network(other.to_string()),
        }
    }
}

/// How long a connection may take to open.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long the body may stall between two reads.
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
/// How long one download may take in all.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Redirects followed over HTTPS (release hosts redirect to their storage).
const MAX_REDIRECTS: u32 = 10;

/// Whether a URL is fetched over TLS or is a loopback plain-HTTP URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transport {
    Https,
    Loopback,
}

fn transport(url: &str) -> Option<Transport> {
    if url.starts_with("https://") {
        return Some(Transport::Https);
    }
    let rest = url.strip_prefix("http://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => authority.split(':').next().unwrap_or(""),
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1").then_some(Transport::Loopback)
}

/// A JSON POST: where, with which bearer token, what body, within how long, and the largest reply read.
#[derive(Debug, Clone, Copy)]
pub struct JsonPost<'a> {
    /// The URL (https, or plain http to the loopback host).
    pub url: &'a str,
    /// The bearer token of the `Authorization` header, if any.
    pub bearer: Option<&'a str>,
    /// The JSON body.
    pub body: &'a [u8],
    /// The longest the whole exchange may take.
    pub timeout: std::time::Duration,
    /// The largest reply body read, in bytes.
    pub limit: u64,
}

/// A reply to a POST: its status and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpReply {
    /// The HTTP status.
    pub status: u16,
    /// The body.
    pub body: Vec<u8>,
}

/// `<config>/downloads.yaml` (12.54).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DownloadsFile {
    mirror: String,
}

/// The HTTP client.
#[derive(Debug)]
pub struct Http {
    proxy: Option<String>,
    no_proxy: Vec<String>,
    downloads: Option<PathBuf>,
    mirror: OnceLock<Result<Option<String>, String>>,
    https: OnceLock<ureq::Agent>,
    loopback: OnceLock<ureq::Agent>,
}

impl Http {
    /// A client using `env`'s proxies and the release mirror the file `downloads` names, when it exists.
    pub fn new(env: &Env, downloads: Option<PathBuf>) -> Http {
        Http {
            proxy: env.https_proxy().map(str::to_owned),
            no_proxy: env.no_proxy().into_iter().map(str::to_owned).collect(),
            downloads,
            mirror: OnceLock::new(),
            https: OnceLock::new(),
            loopback: OnceLock::new(),
        }
    }

    /// The mirror's base URL, without a trailing `/`; `None` without a configuration file.
    fn mirror(&self) -> Result<Option<&str>, HttpError> {
        let read = || {
            let Some(path) = &self.downloads else { return Ok(None) };
            let why = |why: String| format!("{} {why}", path.display());
            let text = match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(why(format!("cannot be read: {e}"))),
            };
            let value = crate::yaml::parse_strict(&text).map_err(|e| why(format!("is not valid YAML: {e}")))?;
            let file = DownloadsFile::deserialize(value).map_err(|e| why(format!("is not valid: {e}")))?;
            let mirror = file.mirror.trim_end_matches('/').to_owned();
            if transport(&format!("{mirror}/")).is_none() {
                return Err(why(format!("names the mirror {mirror}: only https:// URLs are allowed")));
            }
            Ok(Some(mirror))
        };
        match self.mirror.get_or_init(read) {
            Ok(m) => Ok(m.as_deref()),
            Err(why) => Err(HttpError::Mirror(why.clone())),
        }
    }

    /// Where a download of `url` goes: through the mirror for an `https://` URL when there is one.
    fn release_url(&self, url: &str) -> Result<String, HttpError> {
        match (url.strip_prefix("https://"), self.mirror()?) {
            (Some(rest), Some(mirror)) => Ok(format!("{mirror}/{rest}")),
            _ => Ok(url.to_owned()),
        }
    }

    fn proxy(&self) -> Option<ureq::Proxy> {
        let p = ureq::Proxy::new(self.proxy.as_deref()?).ok()?;
        let mut b = ureq::Proxy::builder(p.protocol()).host(p.host()).port(p.port());
        if let Some(u) = p.username() {
            b = b.username(u);
        }
        if let Some(pw) = p.password() {
            b = b.password(pw);
        }
        for h in &self.no_proxy {
            b = b.no_proxy(h);
        }
        b.build().ok()
    }

    fn agent(&self, t: Transport) -> &ureq::Agent {
        let build = || {
            let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
            let config = ureq::Agent::config_builder()
                .https_only(t == Transport::Https)
                // A loopback URL never redirects elsewhere: plain HTTP stays on this machine.
                .max_redirects(if t == Transport::Https { MAX_REDIRECTS } else { 0 })
                .tls_config(tls)
                .proxy(match t {
                    Transport::Https => self.proxy(),
                    Transport::Loopback => None,
                })
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .timeout_recv_body(Some(STALL_TIMEOUT))
                .timeout_global(Some(DOWNLOAD_TIMEOUT))
                .user_agent(concat!("claude-forge/", env!("CARGO_PKG_VERSION")))
                .build();
            ureq::Agent::new_with_config(config)
        };
        match t {
            Transport::Https => self.https.get_or_init(build),
            Transport::Loopback => self.loopback.get_or_init(build),
        }
    }

    fn reader(&self, url: &str, limit: u64) -> Result<impl Read + use<>, HttpError> {
        let url = self.release_url(url)?;
        let t = transport(&url).ok_or_else(|| HttpError::Insecure(url.clone()))?;
        let resp = self.agent(t).get(&url).call()?;
        Ok(resp.into_body().into_with_config().limit(limit.saturating_add(1)).reader())
    }

    /// POSTs the JSON `body` to `url` (https only, or loopback), with an optional bearer token, within `timeout`.
    /// Any HTTP status is a reply (the caller judges it); the body is read up to `limit` bytes.
    pub fn post_json(&self, post: &JsonPost<'_>) -> Result<HttpReply, HttpError> {
        let JsonPost { url, bearer, body, timeout, limit } = *post;
        let t = transport(url).ok_or_else(|| HttpError::Insecure(url.to_owned()))?;
        let mut req = self
            .agent(t)
            .post(url)
            .config()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build()
            .header("content-type", "application/json");
        if let Some(token) = bearer {
            req = req.header("authorization", &format!("Bearer {token}"));
        }
        let resp = req.send(body).map_err(|e| match e {
            ureq::Error::Timeout(_) => HttpError::TimedOut,
            other => HttpError::from(other),
        })?;
        let status = resp.status().as_u16();
        let mut out = Vec::new();
        let mut r = resp.into_body().into_with_config().limit(limit.saturating_add(1)).reader();
        copy_limited(&mut r, limit, |chunk| {
            out.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(HttpReply { status, body: out })
    }

    /// The body at `url` (through the mirror), at most `limit` bytes.
    pub fn get_bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, HttpError> {
        let mut out = Vec::new();
        let mut r = self.reader(url, limit)?;
        copy_limited(&mut r, limit, |chunk| {
            out.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(out)
    }

    /// Downloads `url` (through the mirror) into `dest` (at most `limit` bytes), through a temporary sibling renamed into place, and only
    /// when its sha256 is `expected`; otherwise `dest` is left untouched.
    pub fn download_verified(&self, url: &str, dest: &Path, limit: u64, expected: &Sha256Hex) -> Result<(), HttpError> {
        let write_err = |path: &Path| {
            let path = path.to_path_buf();
            move |source| HttpError::Write { path, source }
        };
        let dir = dest.parent().unwrap_or(Path::new("."));
        crate::fs::private_dir(dir).map_err(|e| write_err(dir)(e.source))?;
        // a temporary file is 0600: the asset lands private, as every file of the cache root
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(write_err(dir))?;
        let mut hasher = Sha256::new();
        let mut r = self.reader(url, limit)?;
        copy_limited(&mut r, limit, |chunk| {
            hasher.update(chunk);
            file.write_all(chunk).map_err(write_err(dir))
        })?;
        file.as_file().sync_all().map_err(write_err(dir))?;
        let actual = Sha256Hex::from_digest(&hasher.finalize());
        if *expected != actual {
            return Err(HttpError::Checksum { expected: expected.clone(), actual });
        }
        file.persist(dest).map_err(|e| write_err(dest)(e.error))?;
        Ok(())
    }
}

fn copy_limited(
    r: &mut impl Read,
    limit: u64,
    mut sink: impl FnMut(&[u8]) -> Result<(), HttpError>,
) -> Result<(), HttpError> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = match r.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                // ureq ends the body with an error once it passes the limit given to it (limit + 1).
                return Err(if total >= limit {
                    HttpError::TooLarge(limit)
                } else {
                    HttpError::Network(e.to_string())
                });
            }
        };
        total += n as u64;
        if total > limit {
            return Err(HttpError::TooLarge(limit));
        }
        sink(&buf[..n])?;
    }
}
