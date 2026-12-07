#!/usr/bin/env python3
"""codemap: a static, reproducible map of the Forge repository.

    codemap.py refresh [--base REV]                      measure REV and the working tree, write out/codemap.html
    codemap.py snapshot [--rev REV] [--out FILE.json]   measure a revision (default: the working tree)
    codemap.py page SNAP.json... --out FILE.html         one self-contained page with every snapshot inline

Python 3.11 standard library only. The measures and their approximations are described in README.md.
The call graph is lexical: call sites are found by name in comment- and string-free text, and resolved to
definitions by name. It is not what rustc sees.
"""

import argparse
import os
import subprocess
import sys
import time

from page import build_page, dumps
from snapshot import HERE, snapshot
from sources import git

TRANSIENT = os.path.join(HERE, "transient.txt")


def repo_root(start: str) -> str:
    return subprocess.run(["git", "-C", start, "rev-parse", "--show-toplevel"], capture_output=True, check=True,
                          text=True).stdout.strip()


def write_text(path: str, text: str) -> None:
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)


def refresh(repo: str, args) -> None:
    remote, _, branch = args.base.partition("/")
    if branch:
        git(repo, "fetch", "--quiet", remote, branch)
    outdir = os.path.dirname(os.path.abspath(args.out))
    paths = [os.path.join(outdir, "base.json"), os.path.join(outdir, "local.json")]
    for rev, path in zip((args.base, None), paths):
        write_text(path, dumps(snapshot(repo, rev)) + "\n")
    size = build_page(paths, args.out, TRANSIENT)
    print(f"{args.out}: {size / 1e6:.2f} MB, {args.base} and the local working tree", file=sys.stderr)


def take_snapshot(repo: str, args) -> None:
    t0 = time.monotonic()
    snap = snapshot(repo, args.rev)
    text = dumps(snap) + "\n"
    if args.out:
        write_text(args.out, text)
    else:
        sys.stdout.write(text)
    r = snap["rust"]
    print(f"{snap['rev']['label']}: {snap['totals']['files']} files, {snap['totals']['lines']} lines, "
          f"{r['lengths']['all']['count']} functions, {r['calls'].get('sites', 0)} call sites "
          f"in {time.monotonic() - t0:.1f}s", file=sys.stderr)


def write_page(_repo: str, args) -> None:
    size = build_page(args.snapshots, args.out, args.transient)
    print(f"{args.out}: {size / 1e6:.2f} MB, {len(args.snapshots)} snapshots", file=sys.stderr)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", default=None, help="repository root (default: the repository holding this script)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    sp = sub.add_parser("snapshot", help="measure a revision or the working tree")
    sp.add_argument("--rev", default=None, help="a git revision (default: the working tree)")
    sp.add_argument("--out", default=None, help="output JSON (default: stdout)")
    sp.set_defaults(run=take_snapshot)
    rp = sub.add_parser("refresh", help="fetch origin/main, measure it and the local working tree, write the page")
    rp.add_argument("--base", default="origin/main", help="the revision to compare the local state with")
    rp.add_argument("--out", default=os.path.join(HERE, "out", "codemap.html"))
    rp.set_defaults(run=refresh)
    pp = sub.add_parser("page", help="write one self-contained HTML page from snapshots")
    pp.add_argument("snapshots", nargs="+")
    pp.add_argument("--out", required=True)
    pp.add_argument("--transient", default=TRANSIENT,
                    help="path prefixes the 'what stays' view hides (default: transient.txt beside this script)")
    pp.set_defaults(run=write_page)
    args = ap.parse_args(argv)
    args.run(args.repo or repo_root(HERE), args)


if __name__ == "__main__":
    main()
