//! Files the agent writes outside the repository (a script in `/tmp`, a scratch test): the
//! project's rules apply to them too, since they follow the agent, not the repository's root. They
//! are checked as the agent writes them; they are not the project's files, so Stop does not check
//! them and they never hold it. A rule whose `scope.paths` is anchored at the repository's root
//! (`/**`: the git rules) does not apply to them. The agent's scratch files (in the session's
//! temporary directories) are judged only by the rules with `scope.scratch`.
//!
//! The checker works on a git repository and repository-relative paths, so these files are
//! checked in a mirror: a session-owned git repository whose top-level entries link to the
//! project's (its configuration, its code), committed once, with a copy of each outside file at
//! `_outside/<absolute path>`. A check there sees the copies as new files and the project's
//! configuration as its own; findings are given back under the real path, and what a fixer or
//! formatter changed in a copy is written back to the real file, as Forge does in the repository.

use std::path::{Path, PathBuf};

use forge_core::Report;

use crate::proc::{GIT_CAP, git, git_env};
use crate::{Project, Runtime, snapshot, state};

/// The mirror's directory of copies; a copy's path is this, then the real absolute path.
const PREFIX: &str = forge_detect::facts::OUTSIDE_DIR;

/// The session's mirror (`<session>/outside`).
fn dir(p: &Project) -> PathBuf {
    p.session_dir.join("outside")
}

/// Whether `abs`, outside the repository, is the agent's own work: not Claude Code's or Forge's
/// files, nor a directory the rules never look in.
pub(crate) fn applies(rt: &Runtime, p: &Project, abs: &Path) -> bool {
    // a large output (a log) is not code the rules are about, and is not copied
    let small = std::fs::metadata(abs).is_ok_and(|m| m.is_file() && m.len() <= snapshot::COPY_MAX);
    if !abs.is_absolute() || abs.starts_with(&p.root) || !small || binary(abs) {
        return false;
    }
    let s = abs.to_string_lossy();
    if s.contains('\n') || snapshot::excluded(s.trim_start_matches('/'), &p.excluded(&rt.home)) {
        return false;
    }
    if rt.home.is_internal_path(abs) {
        return false;
    }
    let mut own: Vec<PathBuf> = vec![
        rt.home.cache_root().to_path_buf(),
        rt.home.state_root().to_path_buf(),
        p.state.clone(),
    ];
    if let Some(d) = forge_render::lock::claude_config_dir(
        rt.env.claude_config_dir.clone(),
        rt.env.home_dir.clone(),
    ) {
        own.push(d);
    }
    !own.iter().any(|d| abs.starts_with(d))
}

/// Whether `abs` holds binary data (a NUL byte in its first 8 KiB, as git tells): bytecode, an
/// image, an archive; not code the rules read.
fn binary(abs: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 8192];
    std::fs::File::open(abs)
        .and_then(|mut f| f.read(&mut head))
        .is_ok_and(|n| head[..n].contains(&0))
}

/// The files a Bash command writes through a redirection (`cat > /tmp/x.py <<EOF`, `>>`), as
/// absolute paths; a target or directory known only when the command runs is left out.
pub(crate) fn bash_targets(rt: &Runtime, command: &str, cwd: &Path) -> Vec<PathBuf> {
    use forge_guard::parse::{self, Dir, Start};
    let parsed = parse::parse(
        command,
        &Start::new(Dir::Known(parse::normalize(cwd)), rt.env.home_dir.clone()),
    );
    let mut out: Vec<PathBuf> = Vec::new();
    for c in &parsed.commands {
        for r in c.redirects.iter().filter(|r| r.writes_file()) {
            if r.target.dynamic || r.target.text.is_empty() {
                continue;
            }
            let t = Path::new(&r.target.text);
            let abs = if t.is_absolute() {
                t.to_path_buf()
            } else {
                match c.dir.known() {
                    Some(d) => d.join(t),
                    None => continue,
                }
            };
            out.push(parse::normalize(&abs));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Where the session writes files a command does not name (`$TMPDIR/x.py`, a script that writes
/// its output, `cp`, `tee`): the temporary directory Claude Code gives each command in its sandbox
/// (`<CLAUDE_CODE_TMPDIR, else /tmp>/claude-<uid>`; Claude Code tells the agent to write its
/// temporary files there, and sets that `TMPDIR` only in the command's shell, never in its own
/// environment, which the hooks inherit), the `TMPDIR` the hooks run with (the command's own
/// when the sandbox is off), and the directories of the files the session already wrote outside
/// the repository this turn. Never a directory holding the repository, nor the home directory
/// itself or above it.
fn scratch_roots(rt: &Runtime, p: &Project) -> Vec<PathBuf> {
    let mut out = tmp_roots(rt, p);
    out.extend(
        copied(&dir(p))
            .iter()
            .filter_map(|f| f.parent().map(Path::to_path_buf)),
    );
    let home = rt.env.home_dir.clone();
    let mut roots: Vec<PathBuf> = Vec::new();
    for r in out {
        let Ok(r) = std::fs::canonicalize(&r) else {
            continue;
        };
        let too_wide = p.root.starts_with(&r)
            || r.parent().is_none()
            || home.as_ref().is_some_and(|h| h.starts_with(&r));
        if !too_wide && !roots.iter().any(|k| r.starts_with(k)) {
            roots.retain(|k| !k.starts_with(&r));
            roots.push(r);
        }
    }
    roots
}

/// The session's temporary directories: the one Claude Code gives each command
/// (`<CLAUDE_CODE_TMPDIR, else /tmp>/claude-<uid>`) and the `TMPDIR` the hooks run with, as they
/// exist (resolved). A file under one of them is the agent's scratch.
fn tmp_roots(rt: &Runtime, p: &Project) -> Vec<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(uid) = std::fs::metadata(&p.state).map(|m| m.uid()) {
        let base = rt
            .env
            .claude_code_tmpdir
            .clone()
            .unwrap_or_else(|| "/tmp".into());
        out.push(base.join(format!("claude-{uid}")));
    }
    out.extend(rt.env.tmpdir.clone());
    out.into_iter()
        .filter_map(|r| std::fs::canonicalize(r).ok())
        // never a directory holding the repository
        .filter(|r| !p.root.starts_with(r))
        .collect()
}

/// The most entries, the deepest level and the longest time a search of the scratch directories
/// takes after a command: a temporary directory can hold much more than the session's files.
const SCAN_ENTRIES: usize = 5000;
const SCAN_DEPTH: usize = 6;
const SCAN_TIME: std::time::Duration = std::time::Duration::from_millis(200);

/// What the search of the scratch directories found after a command.
pub(crate) struct Changed {
    /// The files changed since the command started, newest first.
    pub files: Vec<PathBuf>,
    /// The search stopped before it had seen everything (its entries, depth or time ran out).
    pub cut: bool,
}

/// The files changed in the session's scratch directories since `since` (the command's start):
/// what a command wrote outside the repository however it named the file. Hidden directories and
/// the installed dependencies' (`node_modules`, a virtualenv) are not entered.
pub(crate) fn changed_since(rt: &Runtime, p: &Project, since: std::time::SystemTime) -> Changed {
    let until = std::time::Instant::now() + SCAN_TIME;
    let deps = p.excluded(&rt.home);
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    let mut seen = 0usize;
    let mut cut = false;
    let mut stack: Vec<(PathBuf, usize)> =
        scratch_roots(rt, p).into_iter().map(|r| (r, 0)).collect();
    'walk: while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > SCAN_ENTRIES || std::time::Instant::now() > until {
                cut = true;
                break 'walk;
            }
            let Ok(t) = e.file_type() else { continue };
            let path = e.path();
            if t.is_dir() {
                let hidden = e.file_name().to_string_lossy().starts_with('.');
                let inside = path
                    .join("_")
                    .to_string_lossy()
                    .trim_start_matches('/')
                    .to_string();
                if hidden || snapshot::excluded(&inside, &deps) {
                    continue;
                }
                if depth < SCAN_DEPTH {
                    stack.push((path, depth + 1));
                } else {
                    cut = true;
                }
            } else if t.is_file()
                && let Ok(m) = e.metadata()
                && let Ok(at) = m.modified()
                && at >= since
            {
                found.push((at, path));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let files = found
        .into_iter()
        .map(|(_, f)| f)
        .filter(|f| applies(rt, p, f))
        .collect();
    Changed { files, cut }
}

/// The person's note when the search stopped early: files the command wrote may be unchecked.
pub(crate) fn cut_note() -> forge_core::Note {
    forge_core::Note::new(
        forge_core::NoteKind::Environment,
        format!(
            "The temporary directories where Claude Code's commands write were too large to search fully after a command (more than {SCAN_ENTRIES} entries, {SCAN_DEPTH} levels or {} ms), so some files the agent wrote outside the repository may not have been checked. The files a command names (`> /tmp/x.py`) and those written with Edit or Write are still checked.",
            SCAN_TIME.as_millis()
        ),
    )
}

/// The real paths of this turn's copies in the mirror `m`.
fn copied(m: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![m.join(PREFIX)];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path);
            } else if let Some(real) = path
                .strip_prefix(m)
                .ok()
                .and_then(|r| real_path(&r.to_string_lossy()))
            {
                out.push(real);
            }
        }
    }
    out
}

/// The copy's repository-relative path in the mirror.
fn virtual_path(abs: &Path) -> String {
    format!("{PREFIX}{}", abs.display())
}

/// The real path of a mirror path, when it is a copy.
fn real_path(virt: &str) -> Option<PathBuf> {
    virt.strip_prefix(PREFIX)
        .filter(|r| r.starts_with('/'))
        .map(PathBuf::from)
}

/// The mirror, made on first use: a git repository linking each top-level entry of the project
/// (but `.git`), committed, so that only the copies are a change.
fn mirror(p: &Project) -> Option<PathBuf> {
    let m = dir(p);
    if m.join(".git").is_dir() {
        return Some(m);
    }
    let _ = std::fs::remove_dir_all(&m);
    if !state::ensure_dir(&m) {
        return None;
    }
    for e in std::fs::read_dir(&p.root).ok()?.flatten() {
        let name = e.file_name();
        if name == ".git" || name == PREFIX {
            continue;
        }
        std::os::unix::fs::symlink(e.path(), m.join(&name)).ok()?;
    }
    let who: [(&str, &std::ffi::OsStr); 4] = [
        ("GIT_AUTHOR_NAME", "forge".as_ref()),
        ("GIT_AUTHOR_EMAIL", "forge@localhost".as_ref()),
        ("GIT_COMMITTER_NAME", "forge".as_ref()),
        ("GIT_COMMITTER_EMAIL", "forge@localhost".as_ref()),
    ];
    let ok = git(&m, &["init", "-q"], GIT_CAP).is_some()
        && git(&m, &["add", "-A"], GIT_CAP).is_some()
        && git_env(
            &m,
            &[
                "commit",
                "-q",
                "--no-verify",
                "--allow-empty",
                "-m",
                "project",
            ],
            &who,
            None,
            GIT_CAP,
        )
        .is_some_and(|r| r.ok);
    if !ok {
        let _ = std::fs::remove_dir_all(&m);
        return None;
    }
    Some(m)
}

/// A new turn: the copies of the last one are dropped.
pub(crate) fn new_turn(p: &Project) {
    let _ = std::fs::remove_dir_all(dir(p).join(PREFIX));
}

/// Copies `abs` into the mirror; its mirror path and the bytes copied.
fn copy_in(m: &Path, abs: &Path) -> Option<(String, Vec<u8>)> {
    let virt = virtual_path(abs);
    let bytes = std::fs::read(abs).ok()?;
    let dst = m.join(&virt);
    state::ensure_dir(dst.parent()?);
    std::fs::write(&dst, &bytes).ok()?;
    Some((virt, bytes))
}

/// What the checks changed in the copies goes back to the real files.
fn write_back(m: &Path, copies: &[(String, Vec<u8>)]) {
    for (virt, before) in copies {
        let Ok(now) = std::fs::read(m.join(virt)) else {
            continue;
        };
        if now != *before
            && let Some(real) = real_path(virt)
        {
            let _ = std::fs::write(real, now);
        }
    }
}

/// Findings and notes under the real paths.
fn to_real(mut report: Report) -> Report {
    let fix = |s: &str| s.replace(&format!("{PREFIX}/"), "/");
    for f in &mut report.findings {
        if let Some(path) = &f.path {
            f.path = Some(fix(path));
        }
        f.message = fix(&f.message);
    }
    for n in &mut report.notes {
        n.text = fix(&n.text);
    }
    report
}

/// The edit-time checks of the outside files the agent just wrote.
pub(crate) fn post_edit(rt: &Runtime, p: &Project, files: &[PathBuf]) -> Report {
    let Some(m) = mirror(p) else {
        return Report::default();
    };
    let pairs: Vec<(&PathBuf, (String, Vec<u8>))> = files
        .iter()
        .filter_map(|f| copy_in(&m, f).map(|c| (f, c)))
        .collect();
    let copies: Vec<(String, Vec<u8>)> = pairs.iter().map(|(_, c)| c.clone()).collect();
    if copies.is_empty() {
        return Report::default();
    }
    let tmp = tmp_roots(rt, p);
    let is_scratch =
        |abs: &Path| std::fs::canonicalize(abs).is_ok_and(|c| tmp.iter().any(|r| c.starts_with(r)));
    let mut report = Report::default();
    for scratch in [true, false] {
        let virt: Vec<String> = pairs
            .iter()
            .filter(|(f, _)| is_scratch(f) == scratch)
            .map(|(_, (v, _))| v.clone())
            .collect();
        if virt.is_empty() {
            continue;
        }
        let r = rt.checker.post_edit_outside(&m, &virt, scratch);
        report.findings.extend(r.findings);
        report.notes.extend(r.notes);
    }
    write_back(&m, &copies);
    to_real(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_maps_back_to_its_real_path() {
        let v = virtual_path(Path::new("/tmp/suite/stress.py"));
        assert_eq!(v, "_outside/tmp/suite/stress.py");
        assert_eq!(real_path(&v), Some(PathBuf::from("/tmp/suite/stress.py")));
        assert_eq!(real_path("app/main.py"), None);
        assert_eq!(real_path("_outsider/x.py"), None);
    }
}
