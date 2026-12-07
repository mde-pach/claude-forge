//! Project-sourced npm tools in a fixture (R0 183): the project's `package.json` dependencies installed into its
//! `node_modules` with the Bun Forge pins (`packs/typescript/bun/tools/bun.yaml`'s `provision`), the way the
//! typescript ecosystem's `install` installs an example project. Bundled formatters such as Biome and Prettier are
//! `source: project`, so a test of them needs this.
//!
//! The pinned Bun is the one in Forge's shared tool cache (`<cache root>/tools/bun/<version>/bun`) when a test
//! already had Forge download it; else the harness unpacks the pinned release, taken from the release mirror's
//! cache ([`crate::http::upstream`]) and checked against the pin's sha256, once into
//! `<shared cache>/harness/bun-<version>/`. Its packages come through the mirror too (`BUN_CONFIG_REGISTRY`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::files::sha256_hex;
use crate::paths;
use crate::project::Project;

/// Bun's pin, read from its tool file.
struct Pin {
    version: String,
    url: String,
    file: String,
    sha256: String,
}

/// This machine's asset key in a tool file's `provision.release.assets`.
fn asset_key() -> String {
    let os = match std::env::consts::OS {
        "macos" => "Darwin",
        _ => "Linux",
    };
    let arch = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "arm64",
        (_, "aarch64") => "aarch64",
        _ => "x86_64",
    };
    format!("{os}-{arch}")
}

fn pin() -> Pin {
    let provision = &crate::fixtures::bundled_tool("bun")["provision"];
    let text = |v: &serde_json::Value| v.as_str().expect("bun's provision field is a string").to_owned();
    let version = text(&provision["version"]);
    let asset = &provision["release"]["assets"][asset_key()];
    Pin {
        url: text(&provision["release"]["url"]).replace("{version}", &version),
        file: text(&asset["file"]),
        sha256: text(&asset["sha256"]),
        version,
    }
}

#[track_caller]
fn run(cmd: &mut Command) {
    let out = cmd.output().unwrap_or_else(|e| panic!("cannot run {cmd:?}: {e}"));
    assert!(
        out.status.success(),
        "{cmd:?} failed: {}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Unpacks the pinned release into `dir` (made whole by a rename, so concurrent tests agree).
fn download(pin: &Pin, dir: &Path) {
    let tmp = dir.with_extension(format!("tmp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap_or_else(|e| panic!("cannot create {}: {e}", tmp.display()));
    let url = format!("{}{}", pin.url, pin.file);
    let zip = crate::http::upstream(url.trim_start_matches("https://"), None)
        .unwrap_or_else(|status| panic!("cannot download {url}: HTTP {status}"));
    let bytes = fs::read(&zip).unwrap_or_else(|e| panic!("cannot read {}: {e}", zip.display()));
    assert_eq!(sha256_hex(&bytes), pin.sha256, "the sha256 of {}", pin.file);
    run(Command::new("unzip").args(["-q", "-o"]).arg(&zip).arg("-d").arg(&tmp));
    let unpacked = tmp.join(pin.file.trim_end_matches(".zip")).join("bun");
    fs::rename(&unpacked, tmp.join("bun")).unwrap_or_else(|e| panic!("cannot move {}: {e}", unpacked.display()));
    if fs::rename(&tmp, dir).is_err() {
        // Another test made it first.
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// The Bun Forge pins: Forge's cached copy, else the harness's own, downloaded once.
pub fn pinned_bun() -> PathBuf {
    static BUN: OnceLock<PathBuf> = OnceLock::new();
    BUN.get_or_init(|| {
        let pin = pin();
        let forge_copy = paths::shared_cache_root().join("tools/bun").join(&pin.version).join("bun");
        if forge_copy.is_file() {
            return forge_copy;
        }
        let dir = paths::shared_cache().join("harness").join(format!("bun-{}", pin.version));
        if !dir.join("bun").is_file() {
            download(&pin, &dir);
        }
        dir.join("bun")
    })
    .clone()
}

impl Project {
    /// Installs the project's `package.json` dependencies into `node_modules` with the pinned Bun
    /// (`bun install --silent`, the typescript ecosystem's `install`), so its project-sourced npm tools
    /// (`node_modules/.bin/<tool>`) are installed in the project (R0 183). Bun's download cache is shared by every
    /// test. `node` in the sandbox's `bin/` is the same Bun, so the tools' Node launchers run. Write a `.gitignore`
    /// naming `node_modules` before committing.
    pub fn install_npm_tools(&self) -> &Self {
        let bun = pinned_bun();
        let node = self.sandbox_bin().join("node");
        if !node.exists() {
            std::os::unix::fs::symlink(&bun, &node).unwrap_or_else(|e| panic!("cannot link {}: {e}", node.display()));
        }
        self.program(bun)
            .args(["install", "--silent"])
            .env("BUN_INSTALL_CACHE_DIR", paths::shared_cache().join("harness/bun-cache").display().to_string())
            .run()
            .success();
        self
    }
}
