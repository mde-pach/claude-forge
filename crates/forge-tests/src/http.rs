//! Loopback HTTP for the tests: one server, [`HttpServer::serve`], whose handler answers each request, and the
//! release mirror every test's Forge downloads through.
//!
//! The server is HTTP/1.1 with `Connection: close`, a thread per connection, and records every request (method,
//! path, headers, body), so a test can see what Forge sent. It lives as long as the test process.
//!
//! The mirror ([`mirror_url`]) is Forge's release mirror (`<config>/downloads.yaml`, 12.54), set for every
//! [`crate::Project`]: a request for `/<host>/<path>` is answered from `<shared cache>/mirror/<host>/<path>/`, fetched
//! once from `https://<host>/<path>` when absent ([`upstream`]). So a pinned release, a uv-managed Python, a PyPI file or an npm
//! package is downloaded from its host once per shared cache, never on every run. The text of an index page (JSON or
//! HTML) is served with its `https://` links pointing at the mirror, so uv and Bun fetch the files it names through
//! it too.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use crate::files::sha256_hex;
use crate::pack::write;
use crate::paths;

/// One request a [`HttpServer`] got.
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// `GET`, `POST`, …
    pub method: String,
    /// The request target (`/v1.2.3/SHA256SUMS`).
    pub path: String,
    /// Every header, names lowercased, in order.
    pub headers: Vec<(String, String)>,
    /// The body (per `Content-Length`), as text.
    pub body: String,
}

impl Request {
    /// The value of header `name` (lowercase), when sent.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// An answer: status, content type, location and body.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    /// The HTTP status.
    pub status: u16,
    /// The `Content-Type`, when any.
    pub content_type: Option<String>,
    /// The `Location`, when any.
    pub location: Option<String>,
    /// The body.
    pub body: Vec<u8>,
}

impl Reply {
    /// `200` with `body`.
    pub fn ok(content_type: Option<&str>, body: impl Into<Vec<u8>>) -> Reply {
        Reply { status: 200, content_type: content_type.map(str::to_string), body: body.into(), ..Reply::default() }
    }

    /// `status` with an empty body.
    pub fn status(status: u16) -> Reply {
        Reply { status, ..Reply::default() }
    }

    /// `302` to `location`.
    pub fn redirect(location: String) -> Reply {
        Reply { status: 302, location: Some(location), ..Reply::default() }
    }
}

/// A loopback HTTP server; see the module.
pub struct HttpServer {
    /// `http://127.0.0.1:<port>`.
    pub url: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl HttpServer {
    /// Serves every request with `handler`, recording it first.
    pub fn serve(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> HttpServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("cannot bind loopback: {e}"));
        HttpServer::on(listener, handler)
    }

    /// Serves at the first free port of `ports`: uv and Bun cache what they install by the address it came from, so a
    /// mirror at a new port each run would have every package unpacked and kept again. Any free port when all are taken.
    fn at_one_of(ports: Range<u16>, handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> HttpServer {
        match ports.into_iter().find_map(|port| TcpListener::bind(("127.0.0.1", port)).ok()) {
            Some(listener) => HttpServer::on(listener, handler),
            None => HttpServer::serve(handler),
        }
    }

    fn on(listener: TcpListener, handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> HttpServer {
        let url = format!("http://{}", listener.local_addr().unwrap_or_else(|e| panic!("no local address: {e}")));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let handler = Arc::new(handler);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (seen, handler) = (Arc::clone(&seen), Arc::clone(&handler));
                std::thread::spawn(move || {
                    let Some(request) = read_request(&stream) else {
                        return;
                    };
                    seen.lock().unwrap_or_else(|e| e.into_inner()).push(request.clone());
                    let reply = handler(&request);
                    let _ = write_reply(stream, &reply);
                });
            }
        });
        HttpServer { url, requests }
    }

    /// Serves the files below `root`: a file with 200, anything else 404.
    pub fn files(root: PathBuf) -> HttpServer {
        HttpServer::serve(move |r| match fs::read(root.join(r.path.trim_start_matches('/'))) {
            Ok(bytes) => Reply::ok(None, bytes),
            Err(_) => Reply::status(404),
        })
    }

    /// Every request so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The paths requested so far, in order.
    pub fn paths(&self) -> Vec<String> {
        self.requests().into_iter().map(|r| r.path).collect()
    }
}

fn write_reply(mut stream: TcpStream, reply: &Reply) -> std::io::Result<()> {
    let mut head =
        format!("HTTP/1.1 {} Test\r\nContent-Length: {}\r\nConnection: close\r\n", reply.status, reply.body.len());
    if let Some(t) = &reply.content_type {
        head.push_str(&format!("Content-Type: {t}\r\n"));
    }
    if let Some(l) = &reply.location {
        head.push_str(&format!("Location: {l}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&reply.body)?;
    stream.flush()
}

/// Reads one request: its line, headers and body.
fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut parts = first.split_whitespace();
    let mut request = Request {
        method: parts.next().unwrap_or_default().to_string(),
        path: parts.next().unwrap_or("/").to_string(),
        ..Request::default()
    };
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            request.headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let length = request.header("content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let mut body = vec![0u8; length];
    if reader.read_exact(&mut body).is_ok() {
        request.body = String::from_utf8_lossy(&body).into_owned();
    }
    Some(request)
}

// ----- the release mirror -----

/// The release mirror of this test process: `http://127.0.0.1:<port>`.
pub fn mirror_url() -> &'static str {
    static MIRROR: OnceLock<HttpServer> = OnceLock::new();
    &MIRROR.get_or_init(|| HttpServer::at_one_of(21700..21732, |r| mirrored("", r))).url
}

/// The npm registry's own face of the mirror: Bun asks a registry for `/<package>` at its root, whatever path its
/// URL has, so the registry gets a server of its own, answering for `registry.npmjs.org`.
fn npm_mirror_url() -> &'static str {
    static NPM: OnceLock<HttpServer> = OnceLock::new();
    &NPM.get_or_init(|| HttpServer::at_one_of(21732..21764, |r| mirrored("registry.npmjs.org/", r))).url
}

/// The variables that send uv's and Bun's own downloads through the mirror: the managed Pythons, the PyPI index and
/// the npm registry. They are the package managers' settings, not Forge's. uv waits long for an answer: the mirror
/// gives none before it has the whole file, and a wheel can be a gigabyte (torch's on Linux).
pub fn package_mirrors() -> Vec<(String, String)> {
    let m = mirror_url();
    [
        ("UV_PYTHON_INSTALL_MIRROR", format!("{m}/github.com/astral-sh/python-build-standalone/releases/download")),
        ("UV_DEFAULT_INDEX", format!("{m}/pypi.org/simple")),
        ("UV_HTTP_TIMEOUT", "600".to_string()),
        ("BUN_CONFIG_REGISTRY", format!("{}/", npm_mirror_url())),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

/// Points the Forge of `config_root` at `mirror` (a base URL) as its release mirror: `<config>/downloads.yaml`
/// (12.54). [`crate::Project`] does it for [`mirror_url`]; a test that wants downloads to fail points it at a dead port.
#[track_caller]
pub fn write_mirror_config(config_root: &Path, mirror: &str) {
    write(&config_root.join("downloads.yaml"), &format!("mirror: {mirror}\n"));
}

/// An upstream file in the shared cache.
#[derive(Debug, Clone)]
pub struct Upstream {
    /// Its file.
    pub body: PathBuf,
    /// Its content type.
    pub content_type: String,
}

impl Upstream {
    /// Whether it is an index page (JSON or HTML), which a server may write otherwise for another `Accept`.
    fn is_index(&self) -> bool {
        self.content_type.contains("json") || self.content_type.contains("html")
    }
}

/// The upstream file `https://<rest>` from the shared cache, fetched once (`curl`, made whole by a rename so
/// concurrent tests agree). Each URL is a directory `<shared cache>/mirror/<rest>/`, so `…/typescript` and
/// `…/typescript/-/typescript-5.9.2.tgz` both have a place: a release file is its `body` with its content `type`; an
/// index page, whose form depends on the request's `Accept` header (`accept`), is kept per header, as
/// `body-<hash>` and `type-<hash>`. Upstream's refusal is `Err(status)`: a 4xx (a package that does not exist) is
/// kept like an index page, as `status-<hash>`, so it is asked once too; no answer or a 5xx is `Err(502)` and asked
/// again next time.
pub fn upstream(rest: &str, accept: Option<&str>) -> Result<Upstream, u16> {
    if rest.split('/').any(|s| s == "..") {
        return Err(404);
    }
    let dir = paths::shared_cache().join("mirror").join(rest);
    let by_accept = format!("-{}", &sha256_hex(accept.unwrap_or_default())[..8]);
    // one fetch of a URL at a time: who asks for it meanwhile waits for that one, and gets what it kept
    static FETCHING: Mutex<BTreeMap<PathBuf, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());
    let one = Arc::clone(FETCHING.lock().unwrap_or_else(|e| e.into_inner()).entry(dir.clone()).or_default());
    let _one = one.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = kept(&dir, &by_accept) {
        return kept;
    }
    fs::create_dir_all(&dir).map_err(|_| 502u16)?;
    // another test process may fetch it too: each writes its own file and the rename makes one of them whole
    let tmp = dir.join(format!(".tmp-{}-{}", std::process::id(), &by_accept));
    let mut curl = Command::new("curl");
    curl.args(["-sSL", "-o"]).arg(&tmp).args(["-w", "%{http_code} %{content_type}"]);
    if let Some(accept) = accept {
        curl.args(["-H", &format!("Accept: {accept}")]);
    }
    let out = curl.arg(format!("https://{rest}")).output().map_err(|_| 502u16)?;
    let written = String::from_utf8_lossy(&out.stdout).into_owned();
    let (code, content_type) = written.split_once(' ').unwrap_or((written.as_str(), ""));
    let code: u16 = code.trim().parse().unwrap_or(0);
    if !out.status.success() || !(200..300).contains(&code) {
        let _ = fs::remove_file(&tmp);
        if (400..500).contains(&code) {
            let _ = fs::write(dir.join(format!("status{by_accept}")), code.to_string());
            return Err(code);
        }
        return Err(502);
    }
    let mut file = Upstream { body: dir.join("body"), content_type: content_type.trim().to_string() };
    let mut type_file = dir.join("type");
    if file.is_index() {
        file.body = dir.join(format!("body{by_accept}"));
        type_file = dir.join(format!("type{by_accept}"));
    }
    fs::write(type_file, &file.content_type).map_err(|_| 502u16)?;
    fs::rename(&tmp, &file.body).map_err(|_| 502u16)?;
    Ok(file)
}

/// What `dir` keeps of a URL for this `Accept` header: the file, or upstream's refusal.
fn kept(dir: &Path, by_accept: &str) -> Option<Result<Upstream, u16>> {
    for kept in ["", by_accept] {
        let body = dir.join(format!("body{kept}"));
        if body.is_file() {
            let content_type = fs::read_to_string(dir.join(format!("type{kept}"))).map_err(|_| 502u16);
            return Some(content_type.map(|content_type| Upstream { body, content_type }));
        }
    }
    let status = fs::read_to_string(dir.join(format!("status{by_accept}"))).ok()?;
    status.trim().parse().ok().map(Err)
}

/// The mirror's answer to `r`: the upstream file, an index's links pointing back at the mirror.
fn mirrored(host: &str, r: &Request) -> Reply {
    let rest = format!("{host}{}", r.path.trim_start_matches('/'));
    let file = match upstream(&rest, r.header("accept")) {
        Ok(file) => file,
        Err(status) => return Reply::status(status),
    };
    let Ok(body) = fs::read(&file.body) else { return Reply::status(502) };
    let body = if file.is_index() {
        String::from_utf8_lossy(&body).replace("https://", &format!("{}/", mirror_url())).into_bytes()
    } else {
        body
    };
    Reply::ok(Some(file.content_type.as_str()).filter(|t| !t.is_empty()), body)
}
