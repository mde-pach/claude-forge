//! `forge serve lsp <language>` (06.133): a stdio proxy between one LSP client and the repository's hub for the
//! language, which it starts (06.115) when none answers with the wanted fingerprint.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

use super::HubConfig;
use crate::error::ServiceError;
use crate::server::{Place, ServerName};
use crate::start::{Running, Starter};

/// Copies bytes from `from` to `to` until either side closes.
fn pump(mut from: impl Read, mut to: impl Write) {
    let mut buf = [0u8; 8192];
    loop {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if to.write_all(&buf[..n]).and_then(|()| to.flush()).is_err() {
                    return;
                }
            }
        }
    }
}

/// Makes sure the hub answers, then passes this process's stdin to it and its answers to stdout until the client
/// or the hub closes. Returns what starting it said for the person.
pub fn run(config: &HubConfig, place: &Place, starter: &Starter<'_>) -> Result<Running, ServiceError> {
    let name = ServerName::Lsp { language: config.language.clone() };
    let running = starter.ensure(&name, place, &config.label, &config.fingerprint)?;
    let stream = UnixStream::connect(&running.socket)
        .map_err(|e| ServiceError::Unavailable(format!("the {} hub does not answer: {e}", config.language)))?;
    let to_hub = stream.try_clone().map_err(|e| ServiceError::Unavailable(e.to_string()))?;
    std::thread::spawn(move || {
        pump(std::io::stdin().lock(), &to_hub);
        let _ = to_hub.shutdown(std::net::Shutdown::Write);
    });
    pump(&stream, std::io::stdout().lock());
    Ok(running)
}
