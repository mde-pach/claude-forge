//! The pinned tools the harness itself runs (Bun and uv, to install a fixture's packages): the release the bundled
//! tool file's `provision` names, from Forge's tool cache when a test already had Forge install it, else unpacked once
//! by the harness into `<shared cache>/harness/<tool>-<version>/`, from the release mirror's cache
//! ([`crate::http::upstream`]) and checked against the pin's sha256.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::files::{find_named, sha256_hex};
use crate::fixtures::{bundled_tool, cached_pin};
use crate::paths;
use crate::process::must_run;

/// The executable `<tool>` of the pin of the bundled tool `tool`.
#[track_caller]
pub fn pinned(tool: &str) -> PathBuf {
    let provision = &bundled_tool(tool)["provision"];
    let version = text(&provision["version"]);
    if let Some(exe) = cached_pin(tool, version, tool) {
        return exe;
    }
    let dir = paths::shared_cache().join("harness").join(format!("{tool}-{version}"));
    if !dir.is_dir() {
        let asset = asset(&provision["release"]["assets"]);
        let url =
            format!("{}{}", text(&provision["release"]["url"]), text(&asset["file"])).replace("{version}", version);
        unpack(&url, text(&asset["sha256"]), &dir);
    }
    find_named(&dir, tool).unwrap_or_else(|| panic!("no {tool} in {}", dir.display()))
}

#[track_caller]
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("a pin's field is a string, not {value}"))
}

/// This machine's asset among a pin's `assets`: a musl Linux takes its own (`<os>-<arch>-musl`) when there is one.
#[track_caller]
fn asset(assets: &Value) -> &Value {
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "Darwin-arm64",
        ("macos", _) => "Darwin-x86_64",
        (_, "aarch64") => "Linux-aarch64",
        _ => "Linux-x86_64",
    };
    let musl = fs::read_dir("/lib")
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with("ld-musl-"));
    musl.then(|| assets.get(format!("{platform}-musl")))
        .flatten()
        .or_else(|| assets.get(platform))
        .unwrap_or_else(|| panic!("the pin has no release for {platform}: {assets}"))
}

/// Unpacks the archive at `url` into `dir` (made whole by a rename, so concurrent tests agree).
#[track_caller]
fn unpack(url: &str, sha256: &str, dir: &Path) {
    let archive = crate::http::upstream(url.trim_start_matches("https://"), None)
        .unwrap_or_else(|status| panic!("cannot download {url}: HTTP {status}"))
        .body;
    let bytes = fs::read(&archive).unwrap_or_else(|e| panic!("cannot read {}: {e}", archive.display()));
    assert_eq!(sha256_hex(&bytes), sha256, "the sha256 of {url}");
    let tmp = PathBuf::from(format!("{}.tmp-{}", dir.display(), std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap_or_else(|e| panic!("cannot create {}: {e}", tmp.display()));
    if url.ends_with(".zip") {
        must_run(Command::new("unzip").args(["-q", "-o"]).arg(&archive).arg("-d").arg(&tmp));
    } else {
        must_run(Command::new("tar").arg("-xzf").arg(&archive).arg("-C").arg(&tmp));
    }
    if fs::rename(&tmp, dir).is_err() {
        // Another test made it first.
        let _ = fs::remove_dir_all(&tmp);
    }
}
