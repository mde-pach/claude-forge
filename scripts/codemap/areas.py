"""The area, group, part and kind of a repository path (README: "What is measured")."""

import os

CONFIG_TOP = {
    ".github", ".cargo", ".config", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rust-toolchain",
    "clippy.toml", "rustfmt.toml", ".gitignore", ".git-blame-ignore-revs", ".gitattributes",
}
DIST_TOP = {"npm", "python", "install.sh"}
PACK_KINDS = ("rules", "policies", "tools", "roles", "capabilities", "catalogues", "setups", "commands", "data",
              "extensions")
PACK_FILES = {"pack.yaml": "pack.yaml", "ecosystem.yaml": "ecosystem"}
CRATE_PARTS = {"build.rs": "build", "src": "src", "tests": "tests", "examples": "examples", "benches": "benches",
               "Cargo.toml": "manifest"}
CRATE_KINDS = {"manifest": "config", "readme": "docs"}  # of a crate's files other than Rust ones


def folder_below(parts: list[str]) -> str:
    return parts[1] if len(parts) > 2 else "(root)"


def spec_chapter(parts: list[str]) -> str:
    return os.path.splitext(parts[1])[0] if len(parts) == 2 else parts[1]


def docs_folder(parts: list[str]) -> str:
    if len(parts) == 2:
        return "(root)"
    return "src/" + parts[2] if parts[1] == "src" and len(parts) > 3 else parts[1]


def fixture_folder(parts: list[str]) -> str:
    return "/".join(parts[1:3]) if len(parts) > 3 else folder_below(parts)


def top_folder(parts: list[str]) -> str:
    return parts[0]


# top-level folder or file -> (area, its group, part, kind)
TOP_AREAS = {
    "spec": ("spec", spec_chapter, "chapter", "spec"),
    "docs": ("docs", docs_folder, "site", "docs"),
    "schemas": ("schemas", folder_below, "schema", "schemas"),
    "design": ("design", folder_below, "design", "docs"),
    "tests": ("e2e", folder_below, "e2e", "other"),
    "fixtures": ("fixtures", fixture_folder, "fixture", "other"),
    **{top: ("ci-config", top_folder, "config", "config") for top in CONFIG_TOP},
    **{top: ("distribution", top_folder, "distribution", "other") for top in DIST_TOP},
}


def crate_file(parts: list[str]) -> tuple[str, str, str, str]:
    crate, sub, name = parts[1], parts[2], parts[-1]
    part = CRATE_PARTS.get(sub) or ("readme" if sub.lower().startswith("readme") else "other")
    if name.endswith(".rs"):
        kind = "rust-tests" if part == "tests" or crate.endswith("-tests") else "rust"
    else:
        kind = CRATE_KINDS.get(part, "other")
    return "crates", crate, part, kind


def pack_file(parts: list[str], pack_dirs: frozenset[str]) -> tuple[str, str, str, str]:
    """A pack file's group is its innermost pack: the nearest folder holding a `pack.yaml`, as a path under `packs/`
    (`typescript/nextjs`), so sub-packs are their own groups. Its part is the innermost kind folder of its path inside
    that pack."""
    depth = len(parts) - 1
    while depth > 2 and "/".join(parts[:depth]) not in pack_dirs:
        depth -= 1
    pack = "/".join(parts[1:depth]) if len(parts) > 2 else "(root)"
    kinds = [seg for seg in parts[depth:-1] if seg in PACK_KINDS]
    part = PACK_FILES.get(parts[-1]) or (kinds[-1] if kinds else "other")
    return "packs", pack, part, "packs"


def classify(path: str, pack_dirs: frozenset[str] = frozenset()) -> tuple[str, str, str, str]:
    """(area, group, part, kind) of a repository path."""
    parts = path.split("/")
    top = parts[0]
    if top == "crates" and len(parts) > 2:
        return crate_file(parts)
    if top == "packs" and len(parts) > 1:
        return pack_file(parts, pack_dirs)
    if top in TOP_AREAS:
        area, group, part, kind = TOP_AREAS[top]
        return area, group(parts), part, kind
    if len(parts) == 1 and (path.endswith(".md") or path == "LICENSE"):
        return "root-docs", path, "doc", "docs"
    return "other", top, "other", "other"
