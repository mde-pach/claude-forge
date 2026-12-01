//! The repository: credential files, dotenv files, build artifacts, generated files (the
//! original `repository.sh`; gitleaks and editorconfig-checker are their adapters' readers,
//! §16.5).

use std::collections::BTreeSet;

use forge_core::builtin::BuiltinCtx;
use forge_core::{Finding, NoteKind, Report};
use regex::Regex;

use crate::ctx::{Extra, existing, is_all, read};
use crate::util::{attr, git, git_lines, note};
use forge_check::builtins::CheckBuiltin;

/// The tracked files and the changed files that exist, sorted.
fn tracked_and_changed(ctx: &BuiltinCtx) -> Vec<String> {
    let mut all: BTreeSet<String> = git_lines(&ctx.root, &["ls-files"]).into_iter().collect();
    all.extend(existing(ctx));
    all.into_iter()
        .filter(|f| ctx.root.join(f).is_file())
        .collect()
}

/// What `forge_credential_files` reads of a tool's config files (builtin data
/// `credential_files`, by tool): a line of the file named `file` (anywhere) that gives a
/// credential a literal value.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LiteralCredential {
    file: String,
    line: String,
    says: String,
}

/// `forge_credential_files <@role>`: each tracked or added file of the role (credential
/// containers: keystores, private keys, auth files), and each line of a tool's config that gives
/// a credential a literal value (builtin data `credential_files`: `.npmrc`'s `_authToken`,
/// `_auth`, `_password`).
pub struct CredentialFiles;

impl CheckBuiltin for CredentialFiles {
    fn name(&self) -> &'static str {
        "credential_files"
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, args: &[String]) -> Report {
        let mut r = Report::default();
        let literal: std::collections::BTreeMap<String, LiteralCredential> =
            match crate::util::data(ctx, "credential_files") {
                Ok(d) => d,
                Err(n) => {
                    r.notes.push(n);
                    return r;
                }
            };
        let mut lines: Vec<(&LiteralCredential, Regex)> = Vec::new();
        for l in literal.values() {
            match Regex::new(&l.line) {
                Ok(re) => lines.push((l, re)),
                Err(e) => {
                    r.notes.push(note(
                        ctx,
                        NoteKind::ForgeFailure,
                        format!("builtin data credential_files: {e}"),
                    ));
                    return r;
                }
            }
        }
        let role = args.first().map(String::as_str);
        for f in tracked_and_changed(ctx) {
            if role.is_some_and(|role| x.roles.matches(role, &f)) {
                r.findings.push(
                    Finding::error(
                        &ctx.rule,
                        "is a credential file; keep it out of the repository (git rm --cached, .gitignore) and load it from a secret store",
                    )
                    .at(&f, Some(0)),
                );
            }
            let name = f.rsplit('/').next().unwrap_or(&f);
            for (l, re) in lines.iter().filter(|(l, _)| l.file == name) {
                for (i, text) in read(&ctx.root, &f).unwrap_or_default().lines().enumerate() {
                    if re.is_match(text) {
                        r.findings.push(
                            Finding::error(&ctx.rule, l.says.clone()).at(&f, Some(i as u32 + 1)),
                        );
                    }
                }
            }
        }
        r
    }
}

/// `forge_env_files`: each tracked or added dotenv file (role @env-files); then, when a template
/// or a .gitignore is part of the change (or with `--all`), each template's directory whose .env
/// git would not ignore.
pub struct EnvFiles;

impl CheckBuiltin for EnvFiles {
    fn name(&self) -> &'static str {
        "env_files"
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, _args: &[String]) -> Report {
        let mut r = Report::default();
        let files = tracked_and_changed(ctx);
        for f in files.iter().filter(|f| x.roles.matches("@env-files", f)) {
            r.findings.push(
                Finding::error(
                    &ctx.rule,
                    "is a dotenv file; keep it out of the repository (git rm --cached, .gitignore) and commit a template (.env.example) instead",
                )
                .at(f.as_str(), Some(0)),
            );
        }
        if !is_all(ctx)
            && !ctx.changed.iter().any(|f| {
                f == ".gitignore"
                    || f.ends_with("/.gitignore")
                    || x.roles.matches("@env-template", f)
            })
        {
            return r;
        }
        for t in files.iter().filter(|f| x.roles.matches("@env-template", f)) {
            let env = match t.rsplit_once('/') {
                Some((d, _)) => format!("{d}/.env"),
                None => ".env".to_string(),
            };
            if git(&ctx.root, &["check-ignore", "-q", "--no-index", "--", &env]).is_some() {
                continue;
            }
            r.findings.push(
                Finding::error(
                    &ctx.rule,
                    format!("is not git-ignored next to its template {t}; add .env to .gitignore"),
                )
                .at(env, None),
            );
        }
        r
    }
}

/// What `forge_artifacts` reads (builtin data `artifacts`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ArtifactsData {
    /// Files that mark their directory as output (a virtualenv's pyvenv.cfg, a cache's
    /// CACHEDIR.TAG).
    markers: Vec<String>,
}

/// `forge_artifacts <@role>`: each file of the change in the role (dependency, cache and build
/// output) or under a directory holding a marker file (builtin data `artifacts`: pyvenv.cfg, a
/// virtualenv; CACHEDIR.TAG, a cache), reported once per shallowest such directory.
pub struct Artifacts;

impl CheckBuiltin for Artifacts {
    fn name(&self) -> &'static str {
        "artifacts"
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, args: &[String]) -> Report {
        let role = args.first().map_or("@build-artifacts", String::as_str);
        let data: ArtifactsData = match crate::util::data(ctx, "artifacts") {
            Ok(d) => d,
            Err(n) => {
                return Report {
                    findings: vec![],
                    notes: vec![n],
                };
            }
        };
        let mut hits = BTreeSet::new();
        for f in existing(ctx) {
            let mut dir = String::new();
            let mut hit = None;
            let parts: Vec<&str> = f.split('/').collect();
            for seg in &parts[..parts.len() - 1] {
                if !dir.is_empty() {
                    dir.push('/');
                }
                dir.push_str(seg);
                let d = ctx.root.join(&dir);
                if data.markers.iter().any(|m| d.join(m).is_file())
                    || x.roles.matches(role, &format!("{dir}/"))
                {
                    hit = Some(format!("{dir}/"));
                    break;
                }
            }
            if hit.is_none() && x.roles.matches(role, &f) {
                hit = Some(f.clone());
            }
            hits.extend(hit);
        }
        let mut r = Report::default();
        for p in hits {
            r.findings.push(
                Finding::error(
                    &ctx.rule,
                    "is not ignored: it is dependency, cache or build output; add it to .gitignore (and git rm -r --cached it if it was committed)",
                )
                .at(p, None),
            );
        }
        r
    }
}

/// What `forge_generated_edits` reads (builtin data `generated_edits`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct GeneratedData {
    /// A line of a generated file's header (a regular expression).
    header: String,
    /// How many lines the header is.
    lines: usize,
}

/// `forge_generated_edits`: each changed in-scope file marked generated (linguist-generated in
/// .gitattributes, or a header line the builtin data `generated_edits` names: `@generated`,
/// `Code generated … DO NOT EDIT.`).
pub struct GeneratedEdits;

impl CheckBuiltin for GeneratedEdits {
    fn name(&self) -> &'static str {
        "generated_edits"
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, _args: &[String]) -> Report {
        let mut r = Report::default();
        let data: GeneratedData = match crate::util::data(ctx, "generated_edits") {
            Ok(d) => d,
            Err(n) => {
                r.notes.push(n);
                return r;
            }
        };
        let Ok(header) = Regex::new(&data.header) else {
            r.notes.push(note(
                ctx,
                NoteKind::ForgeFailure,
                "builtin data generated_edits: header is not a regular expression",
            ));
            return r;
        };
        for f in &x.files {
            let Some(text) = read(&ctx.root, f) else {
                continue;
            };
            let why = if attr(&ctx.root, "linguist-generated", f) == "true" {
                ".gitattributes marks it linguist-generated"
            } else if text.lines().take(data.lines).any(|l| header.is_match(l)) {
                "its header says it is generated"
            } else {
                continue;
            };
            r.findings.push(
                Finding::error(
                    &ctx.rule,
                    format!(
                        "is generated ({why}): change its source or generator and regenerate it, rather than editing it by hand"
                    ),
                )
                .at(f.as_str(), None),
            );
        }
        r
    }
}
