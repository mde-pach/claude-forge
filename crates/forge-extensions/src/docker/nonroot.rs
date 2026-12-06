//! `docker-nonroot`: the final stage of each Dockerfile runs as a non-root `USER`, set in that stage or inherited
//! from the named stage it builds on. Images that run non-root by default (the data `docker`'s `nonroot_images`)
//! are exempt.

use forge_sdk::action::{ActionResponse, Attribution, Candidate};
use forge_sdk::{Registry, kind};
use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::{Answer, Call, ExtError, regex, respond};

/// The data the code reads.
const DATA: &str = "docker";

/// The role of Dockerfiles.
const DOCKERFILE: &str = "dockerfile";

/// How many `FROM <stage>` links are followed before giving up (a cycle).
const MAX_HOPS: usize = 50;

/// Registers `docker-nonroot`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("docker-nonroot", |req, ports| respond(req, ports, check)).data::<DockerData>(DATA);
}

/// `data/docker.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DockerData {
    /// Images that run non-root by default: their name (lower-cased) matches this expression.
    nonroot_images: String,
}

/// One build stage: its base image, its name (lower-cased, `""` without `AS`), its last `USER` (`""` without).
struct Stage {
    image: String,
    name: String,
    user: String,
}

fn check(call: &Call<'_>) -> Answer {
    let data: DockerData = call.data(DATA)?;
    let exempt = Regex::new(&data.nonroot_images)
        .map_err(|e| ExtError::Unusable { what: "the data docker's nonroot_images".to_owned(), why: e.to_string() })?;
    let mut found = Vec::new();
    for f in call.files() {
        if !call.in_role(DOCKERFILE, f)? {
            continue;
        }
        let Some(text) = call.read(f)? else { continue };
        found.extend(judge(call, f, &stages(&text), &exempt));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The finding of a Dockerfile's stages, if its final stage runs as root.
fn judge(call: &Call<'_>, file: &str, stages: &[Stage], exempt: &Regex) -> Option<Candidate> {
    let mut at = stages.len().checked_sub(1)?;
    let mut user = stages[at].user.clone();
    let mut image = stages[at].image.clone();
    for _ in 0..MAX_HOPS {
        if !user.is_empty() {
            break;
        }
        let parent = image.to_lowercase();
        let Some(k) = (0..at).rev().find(|&j| !stages[j].name.is_empty() && stages[j].name == parent) else {
            break;
        };
        at = k;
        user = stages[k].user.clone();
        image = stages[k].image.clone();
    }
    if user.is_empty() {
        return (!exempt.is_match(&image.to_lowercase()))
            .then(|| call.at_file(file, "the final stage has no USER (it runs as root); add a non-root USER"));
    }
    regex!(r"^(root|0)(:.*)?$")
        .is_match(&user)
        .then(|| call.at_file(file, format!("the final stage runs as USER {user}; use a non-root user")))
}

/// The stages of a Dockerfile, in order.
fn stages(text: &str) -> Vec<Stage> {
    let mut out: Vec<Stage> = Vec::new();
    for rec in records(text) {
        let instr = rec.split(char::is_whitespace).next().unwrap_or("").to_uppercase();
        let args = regex!(r"^\s*[A-Za-z]+\s*").replace(&rec, "");
        let w: Vec<&str> = args.split_whitespace().collect();
        match instr.as_str() {
            "FROM" => {
                let i = w.iter().position(|x| !x.starts_with("--")).unwrap_or(w.len());
                let image = w.get(i).copied().unwrap_or("").to_owned();
                let name = match w.get(i + 1) {
                    Some(a) if a.eq_ignore_ascii_case("as") => {
                        w.get(i + 2).map(|x| x.to_lowercase()).unwrap_or_default()
                    }
                    _ => String::new(),
                };
                out.push(Stage { image, name, user: String::new() });
            }
            "USER" => {
                if let Some(s) = out.last_mut() {
                    w.first().copied().unwrap_or("").clone_into(&mut s.user);
                }
            }
            _ => {}
        }
    }
    out
}

/// The instructions of a Dockerfile: continuation lines joined, comments and blank lines dropped.
fn records(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        match &cur {
            None if regex!(r"^\s*(#|$)").is_match(line) => continue,
            Some(_) if regex!(r"^\s*#").is_match(line) => continue,
            _ => {}
        }
        let mut c = cur.take().unwrap_or_default();
        if let Some(m) = regex!(r"\\\s*$").find(line) {
            c.push_str(&line[..m.start()]);
            c.push(' ');
            cur = Some(c);
            continue;
        }
        c.push_str(line);
        if !c.is_empty() {
            out.push(c);
        }
    }
    out.extend(cur.filter(|c| !c.is_empty()));
    out
}
