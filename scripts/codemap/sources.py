"""The files of a revision, read from git or from the working tree, and what the revision is."""

import io
import os
import subprocess
import tarfile

# Paths never measured. `.claude/` is local agent settings, `scripts/codemap/out/` this tool's own output; the docs
# build products are not sources.
EXCLUDE_PREFIXES = (".claude/", "target/", "scripts/codemap/out/")
DOCS_EXCLUDED_SEGMENTS = {"node_modules", "dist", ".data"}


def git(repo: str, *args: str, binary: bool = False):
    out = subprocess.run(["git", "-C", repo, *args], capture_output=True, check=True).stdout
    return out if binary else out.decode("utf-8", "replace")


def excluded(path: str) -> bool:
    if path.startswith(EXCLUDE_PREFIXES):
        return True
    parts = path.split("/")
    return parts[0] == "docs" and any(p in DOCS_EXCLUDED_SEGMENTS for p in parts[1:])


def read_rev(repo: str, rev: str) -> dict[str, bytes]:
    """Every regular file of `rev`, read from `git archive` in memory: the checkout is never touched."""
    data = git(repo, "archive", "--format=tar", rev, binary=True)
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        return {m.name: tar.extractfile(m).read() for m in tar.getmembers() if m.isfile() and not excluded(m.name)}


def read_worktree(repo: str) -> dict[str, bytes]:
    """The files `git add -A` would commit: tracked files as they are on disk, plus untracked, unignored ones."""
    listed = git(repo, "ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0")
    files = {}
    for path in sorted(set(p for p in listed if p)):
        full = os.path.join(repo, path)
        if excluded(path) or os.path.islink(full) or not os.path.isfile(full):
            continue
        with open(full, "rb") as fh:
            files[path] = fh.read()
    return files


def read_files(repo: str, rev: str | None) -> dict[str, bytes]:
    """The files of `rev`, or of the working tree when `rev` is None."""
    return read_worktree(repo) if rev is None else read_rev(repo, rev)


def rev_info(repo: str, rev: str | None) -> dict:
    target = rev or "HEAD"
    sha, date, subject = git(repo, "show", "-s", "--format=%H%x00%cI%x00%s", target).rstrip("\n").split("\0")
    info = {"commit": sha, "short": sha[:8], "date": date, "subject": subject}
    if rev is None:
        status = git(repo, "status", "--porcelain", "--untracked-files=normal").splitlines()
        changed = sorted(line[3:] for line in status if not excluded(line[3:]))
        branch = git(repo, "rev-parse", "--abbrev-ref", "HEAD").strip()
        info.update(label=f"local ({branch} {sha[:8]}, {len(changed)} uncommitted)", worktree=True,
                    changed_files=len(changed))
    else:
        # A ref keeps its name (origin/main); a bare commit is shown by its id and subject.
        name = rev if not sha.startswith(rev) else f"{sha[:8]} {subject[:60]}"
        info.update(label=name, worktree=False, changed_files=0, requested=rev)
    return info
