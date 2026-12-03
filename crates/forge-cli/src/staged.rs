//! The commit check reads what the commit holds (§10.1): the edits not staged are put aside for
//! its run and put back after, as the pre-commit framework does. They are saved first as a patch
//! in the git directory, so an interrupted check never loses them; a patch left there by one
//! stops the next commit check until the person has put it back.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The patch's name in the git directory.
const PATCH: &str = "forge-unstaged.patch";

/// The edits put aside: the patch that holds them and the paths it touches.
pub struct Unstaged {
    root: PathBuf,
    patch: PathBuf,
    paths: Vec<String>,
    restored: bool,
}

fn git(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(root)
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    c
}

fn output(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let o = git(root, args)
        .stdout(Stdio::piped())
        .output()
        .map_err(|e| format!("git could not run: {e}"))?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

fn names(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

/// Writes the index's copy of `paths` into the working tree.
fn checkout_index(root: &Path, paths: &[String]) -> Result<(), String> {
    let mut child = git(root, &["checkout-index", "-f", "-z", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("git could not run: {e}"))?;
    if let Some(mut input) = child.stdin.take() {
        for p in paths {
            input
                .write_all(p.as_bytes())
                .and_then(|()| input.write_all(b"\0"))
                .map_err(|e| e.to_string())?;
        }
    }
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git checkout-index failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

fn apply(root: &Path, patch: &Path) -> bool {
    git(root, &["apply", "--whitespace=nowarn"])
        .arg(patch)
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// What to say when the edits could not be put back: where they are and how to restore them.
fn kept(root: &Path, patch: &Path) -> String {
    let shown = patch
        .strip_prefix(root)
        .unwrap_or(patch)
        .display()
        .to_string();
    format!(
        "forge: your unstaged changes are saved in {shown}: put them back with `git apply {shown}`, then delete it"
    )
}

/// Puts the unstaged edits of tracked files aside: the working tree then holds what the index
/// holds, for the files the commit has (new files not added stay where they are, out of the
/// check). None: nothing to put aside (or not in a repository: the check says why).
pub fn hide(root: &Path) -> Result<Option<Unstaged>, String> {
    let Ok(dir) = output(root, &["rev-parse", "--absolute-git-dir"]) else {
        return Ok(None);
    };
    let patch = PathBuf::from(String::from_utf8_lossy(&dir).trim()).join(PATCH);
    if patch.exists() {
        return Err(format!(
            "an earlier commit check was interrupted.\n{}",
            kept(root, &patch)
        ));
    }
    // a file added with `git add -N` is new in the working tree, not in the commit: left alone
    let intent: Vec<String> = names(&output(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=A",
        ],
    )?);
    let paths: Vec<String> = names(&output(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules",
        ],
    )?)
    .into_iter()
    .filter(|p| !intent.contains(p))
    .collect();
    if paths.is_empty() {
        return Ok(None);
    }
    let mut args: Vec<String> = [
        "diff",
        "--binary",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--ignore-submodules",
        "--",
    ]
    .map(String::from)
    .to_vec();
    args.extend(paths.iter().map(|p| format!(":(literal){p}")));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let diff = output(root, &refs)?;
    std::fs::write(&patch, &diff).map_err(|e| format!("{}: {e}", patch.display()))?;
    let unstaged = Unstaged {
        root: root.to_path_buf(),
        patch,
        paths,
        restored: false,
    };
    // the patch is saved: from here a failure puts the edits back (Drop)
    checkout_index(root, &unstaged.paths)?;
    Ok(Some(unstaged))
}

impl Unstaged {
    /// Puts the edits back. A file the check wrote meanwhile (a relocked lock) is given its
    /// index copy first when the patch does not apply over it, as the pre-commit framework does.
    /// Err: they could not be, and are still in the patch.
    pub fn restore(mut self) -> Result<(), String> {
        self.put_back()
    }

    fn put_back(&mut self) -> Result<(), String> {
        if self.restored {
            return Ok(());
        }
        self.restored = true;
        let ok = apply(&self.root, &self.patch)
            || (checkout_index(&self.root, &self.paths).is_ok() && apply(&self.root, &self.patch));
        if ok {
            let _ = std::fs::remove_file(&self.patch);
            Ok(())
        } else {
            Err(kept(&self.root, &self.patch))
        }
    }
}

impl Drop for Unstaged {
    fn drop(&mut self) {
        if let Err(e) = self.put_back() {
            eprintln!("{e}");
        }
    }
}

/// Keeps this process alive through Ctrl-C, a hang-up or a TERM while the edits are aside, so it
/// puts them back: the check's tools still stop (a handler is not inherited by the programs it
/// starts). Returns what puts the default handling back.
pub fn hold_signals() -> impl Drop {
    extern "C" fn noted(_: libc::c_int) {}
    const SIGNALS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];
    for s in SIGNALS {
        // SAFETY: an empty handler, installed before any thread the check starts reads signals
        unsafe {
            libc::signal(s, noted as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    }
    struct Release;
    impl Drop for Release {
        fn drop(&mut self) {
            for s in SIGNALS {
                // SAFETY: back to the default handling
                unsafe {
                    libc::signal(s, libc::SIG_DFL);
                }
            }
        }
    }
    Release
}
