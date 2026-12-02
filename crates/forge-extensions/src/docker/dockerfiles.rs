//! Dockerfiles: the final stage's user, through the stage graph (hadolint is its adapter's
//! reader, §16.5; the record rules are grep targets over the builtin data `records`, §6.2).

use std::sync::LazyLock;

use forge_core::{NoteKind, Report};
use regex::Regex;

use crate::support::cx::Cx;

macro_rules! re {
    ($name:ident, $src:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($src).expect("regex"));
    };
}

/// `forge_dockerfiles`: the in-scope files in file role @dockerfile.
fn dockerfiles(cx: &Cx<'_>) -> Vec<String> {
    cx.scope_files()
        .into_iter()
        .filter(|f| cx.role("dockerfile", f))
        .collect()
}

/// One instruction: its text (continuation lines joined, comments dropped).
struct Record {
    text: String,
}

impl Record {
    /// The instruction, upper-cased ("" when the line starts with whitespace, as the engine read it).
    fn instr(&self) -> String {
        self.text
            .split(|c: char| c.is_whitespace())
            .next()
            .unwrap_or("")
            .to_uppercase()
    }

    /// The arguments: the text after the instruction word.
    fn args(&self) -> String {
        re!(HEAD, r"^\s*[A-Za-z]+\s*");
        HEAD.replace(&self.text, "").into_owned()
    }
}

/// `forge_dockerfile_records`.
fn records(text: &str) -> Vec<Record> {
    re!(BLANK, r"^\s*(#|$)");
    re!(COMMENT, r"^\s*#");
    re!(CONT, r"\\\s*$");
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        match &cur {
            None if BLANK.is_match(line) => continue,
            Some(_) if COMMENT.is_match(line) => continue,
            _ => {}
        }
        let mut c = cur.take().unwrap_or_default();
        if let Some(m) = CONT.find(line) {
            c.push_str(&line[..m.start()]);
            c.push(' ');
            cur = Some(c);
            continue;
        }
        c.push_str(line);
        if !c.is_empty() {
            out.push(Record { text: c });
        }
    }
    out.extend(cur.filter(|c| !c.is_empty()).map(|text| Record { text }));
    out
}

fn words(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

fn each_dockerfile(cx: &Cx<'_>, mut f: impl FnMut(&str, &str)) {
    for df in dockerfiles(cx) {
        if let Some(text) = cx.now(&df) {
            f(&df, &text);
        }
    }
}

// ---------------------------------------------------------------- Forge's own checks

/// What the Dockerfile builtins read (builtin data `docker`, `packs/docker/builtins/docker.yaml`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DockerData {
    /// Images that run non-root by default: their name (lower-cased) matches.
    nonroot_images: String,
}

/// The images exempt from a USER, compiled.
fn nonroot_images(cx: &Cx<'_>) -> Result<Regex, Report> {
    let d: DockerData = cx.data("docker")?;
    Regex::new(&d.nonroot_images).map_err(|e| Report {
        findings: vec![],
        notes: vec![cx.note(NoteKind::ForgeFailure, format!("builtin data docker: {e}"))],
    })
}

/// `forge_docker_nonroot`: the final stage of each Dockerfile runs as a non-root USER, set in
/// that stage or inherited from the named stage it builds on; images that run non-root by
/// default (builtin data `docker`: cgr.dev/, dhi.io/, *nonroot*, …) are exempt.
pub fn nonroot(cx: &Cx<'_>, _args: &[String]) -> Report {
    re!(ROOT, r"^(root|0)(:.*)?$");
    let exempt = match nonroot_images(cx) {
        Ok(re) => re,
        Err(r) => return r,
    };
    let mut r = Report::default();
    each_dockerfile(cx, |df, text| {
        // per stage: image, name, user
        let mut stages: Vec<(String, String, String)> = Vec::new();
        for rec in records(text) {
            let args = rec.args();
            let w = words(&args);
            match rec.instr().as_str() {
                "FROM" => {
                    let i = w
                        .iter()
                        .position(|x| !x.starts_with("--"))
                        .unwrap_or(w.len());
                    let img = w.get(i).copied().unwrap_or("").to_string();
                    let name = if w.get(i + 1).map(|x| x.to_lowercase()) == Some("as".into()) {
                        w.get(i + 2).map(|x| x.to_lowercase()).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    stages.push((img, name, String::new()));
                }
                "USER" => {
                    if let Some(s) = stages.last_mut() {
                        s.2 = w.first().copied().unwrap_or("").to_string();
                    }
                }
                _ => {}
            }
        }
        let Some(last) = stages.len().checked_sub(1) else {
            return;
        };
        let (mut s, mut u, mut b) = (last, stages[last].2.clone(), stages[last].0.clone());
        for _ in 0..50 {
            if !u.is_empty() {
                break;
            }
            let Some(k) = (0..s)
                .rev()
                .find(|&j| !stages[j].1.is_empty() && stages[j].1 == b.to_lowercase())
            else {
                break;
            };
            s = k;
            u = stages[k].2.clone();
            b = stages[k].0.clone();
        }
        if u.is_empty() {
            if exempt.is_match(&b.to_lowercase()) {
                return;
            }
            r.findings.push(cx.at_line(
                df,
                0,
                "the final stage has no USER (it runs as root); add a non-root USER",
            ));
        } else if ROOT.is_match(&u) {
            r.findings.push(cx.at_line(
                df,
                0,
                format!("the final stage runs as USER {u}; use a non-root user"),
            ));
        }
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_join_continuations_and_drop_comments() {
        let r = records("# c\nFROM a\n\nRUN x \\\n  # note\n  && y\nUSER app\n");
        let t: Vec<&str> = r.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(t, ["FROM a", "RUN x    && y", "USER app"]);
        assert_eq!(r[1].instr(), "RUN");
        assert_eq!(r[1].args(), "x    && y");
    }
}
