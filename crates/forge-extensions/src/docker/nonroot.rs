//! `docker-nonroot`: the final stage of each Dockerfile runs as a non-root `USER`, set in that stage or inherited
//! from the named stage it builds on. Images that run non-root by default (the data `docker`'s `nonroot_images`)
//! are exempt.

use forge_core::pattern::Pattern;
use forge_sdk::RecordSyntax;
use forge_sdk::action::{ActionResponse, Attribution, Candidate};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::{Answer, Call, regex};

/// The data the code reads.
pub(crate) const DATA: &str = "docker";

/// The data saying how a Dockerfile is written: the record syntax the pack's `grep` rules read too (04.38).
pub(crate) const SYNTAX: &str = "dockerfile";

/// The role of Dockerfiles.
const DOCKERFILE: &str = "dockerfile";

/// How many `FROM <stage>` links are followed before giving up (a cycle).
const MAX_HOPS: usize = 50;

/// `data/docker.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DockerData {
    /// Images that run non-root by default: their name (lower-cased) matches this expression.
    nonroot_images: Pattern,
}

/// One build stage: its base image, its name (lower-cased, `""` without `AS`), its last `USER` (`""` without).
struct Stage {
    image: String,
    name: String,
    user: String,
}

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let data: DockerData = call.data(DATA)?;
    let syntax: RecordSyntax = call.data(SYNTAX)?;
    let mut found = Vec::new();
    for f in call.files() {
        if !call.in_role(DOCKERFILE, f)? {
            continue;
        }
        let Some(text) = call.read(f)? else { continue };
        found.extend(judge(call, f, &stages(&text, &syntax), &data.nonroot_images));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The finding of a Dockerfile's stages, if its final stage runs as root.
fn judge(call: &Call<'_>, file: &str, stages: &[Stage], exempt: &Pattern) -> Option<Candidate> {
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
fn stages(text: &str, syntax: &RecordSyntax) -> Vec<Stage> {
    let mut out: Vec<Stage> = Vec::new();
    for record in syntax.records(text) {
        let words: Vec<&str> = record.text.text[record.body..].split_whitespace().collect();
        if record.is(syntax.stage.as_deref()) {
            let named = words.get(1).is_some_and(|a| a.eq_ignore_ascii_case("as"));
            let name = words.get(2).filter(|_| named).map(|n| n.to_lowercase()).unwrap_or_default();
            out.push(Stage { image: words.first().copied().unwrap_or("").to_owned(), name, user: String::new() });
        } else if record.is(Some("USER"))
            && let Some(stage) = out.last_mut()
        {
            words.first().copied().unwrap_or("").clone_into(&mut stage.user);
        }
    }
    out
}
