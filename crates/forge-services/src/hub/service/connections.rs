//! The hub's socket: each connection read on a thread of its own, a client's messages turned into events, a control
//! connection (its first byte `{`) answered there.

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use serde_json::json;

use super::{Event, HubStatus};
use crate::control::Control;
use crate::rpc::read_frame;

pub(super) fn accept(listener: std::os::unix::net::UnixListener, tx: &Sender<Event>, status: &Arc<Mutex<HubStatus>>) {
    let mut next = 0u64;
    for conn in listener.incoming() {
        let Ok(conn) = conn else { continue };
        let Ok(reader) = conn.try_clone() else {
            continue;
        };
        let mut reader = BufReader::new(reader);
        let control = reader.fill_buf().is_ok_and(|b| b.first() == Some(&b'{'));
        if control {
            let (tx, status) = (tx.clone(), status.clone());
            std::thread::spawn(move || control_connection(reader, conn, &tx, &status));
            continue;
        }
        next += 1;
        let id = next;
        if tx.send(Event::Client(id, Arc::new(Mutex::new(conn)))).is_err() {
            return;
        }
        let tx = tx.clone();
        std::thread::spawn(move || {
            while let Ok(Some(msg)) = read_frame(&mut reader) {
                if tx.send(Event::FromClient(id, msg)).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::ClientGone(id));
        });
    }
}

fn control_connection(
    mut reader: BufReader<UnixStream>,
    mut out: UnixStream,
    tx: &Sender<Event>,
    status: &Mutex<HubStatus>,
) {
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
        let answer = match serde_json::from_str::<Control>(&line) {
            Ok(Control::Ping) => json!({"status": status.lock().ok().map(|s| s.clone())}),
            Ok(Control::Stop) => {
                let _ = tx.send(Event::Stop);
                json!({"stopping": true})
            }
            Err(e) => json!({"error": format!("unreadable request: {e}")}),
        };
        line.clear();
        if crate::rpc::write_line(&mut out, &answer).is_err() {
            return;
        }
    }
}
