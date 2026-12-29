#!/usr/bin/env python3
"""Fails when qlty reports a smell that scripts/ci/qlty-kept.md does not keep, or when a kept row matches no smell.

A smell is named by its kind, its file and the function it is in (`-` for a file-level smell). Usage:
    python3 scripts/ci/qlty_gate.py [--qlty <path to the qlty binary>]
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
KEPT = ROOT / "scripts/ci/qlty-kept.md"
PARAMETERS = 6  # qlty's function-parameters starts there
DEFINITION = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:const\s+)?(?:unsafe\s+)?(?:fn|def|struct|enum|trait|class)\s+(\w+)")


def enclosing_function(path, line):
    """The name of the nearest function or type definition at or above `line`, or `-`."""
    lines = (ROOT / path).read_text(encoding="utf-8").splitlines()[:line]
    return next((m.group(1) for text in reversed(lines) if (m := DEFINITION.match(text))), "-")


def smell_key(result):
    kind = result["ruleId"].split(":", 1)[1]
    where = result["locations"][0]["physicalLocation"]
    path = where["artifactLocation"]["uri"]
    if kind == "file-complexity":
        return kind, path, "-"
    named = re.search(r"\): (\w+)$", result["message"]["text"])
    return kind, path, named.group(1) if named else enclosing_function(path, where["region"]["startLine"])


def miscounted(result):
    """Whether qlty found too many parameters only by counting each attribute (`#[case] x: T`) as one more."""
    count = re.search(r"many parameters \(count = (\d+)\)", result["message"]["text"])
    if not count:
        return False
    where = result["locations"][0]["physicalLocation"]
    lines = (ROOT / where["artifactLocation"]["uri"]).read_text(encoding="utf-8").splitlines()
    signature = "\n".join(lines[where["region"]["startLine"] - 1 : where["region"]["endLine"]])
    return int(count.group(1)) - signature.count("#[") < PARAMETERS


def smells(qlty):
    out = subprocess.run([qlty, "smells", "--all", "--include-tests", "--sarif"], cwd=ROOT, check=True,
                         capture_output=True, text=True).stdout
    return {smell_key(r) for r in json.loads(out)["runs"][0]["results"] if not miscounted(r)}


def kept():
    rows = (line.strip().strip("|").split("|") for line in KEPT.read_text(encoding="utf-8").splitlines()
            if line.startswith("| ") and not line.startswith("| Smell"))
    return {tuple(cell.strip().strip("`") for cell in row[:3]) for row in rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--qlty", default="qlty")
    found, allowed = smells(parser.parse_args().qlty), kept()
    for kind, path, function in sorted(found - allowed):
        print(f"smell not kept: {kind} {path} {function}")
    for kind, path, function in sorted(allowed - found):
        print(f"kept row matches no smell: {kind} {path} {function}")
    print(f"{len(found)} smells, {len(found & allowed)} kept")
    return 1 if found ^ allowed else 0


if __name__ == "__main__":
    sys.exit(main())
