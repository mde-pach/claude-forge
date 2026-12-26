//! `forge self update [--version <v>]` (12.36–12.39): replaces the installed binary with a release, verified as the
//! launcher verifies its downloads, through a temporary file and a rename. It never touches a repository's pin.

use std::ffi::OsStr;
use std::path::Path;

use forge_core::fs::PathError;
use forge_core::ids::ReleaseVersion;
use forge_core::world::env::Switch;
use forge_core::{FORGE_VERSION, PROGRAM, REPOSITORY, shell, toml_doc};
use forge_launcher::{Fetched, background_download, latest_release};

use crate::context::Context;
use crate::exit::{AppError, Exit};

/// The command that prints `install.sh`, for `sh` to read (12.8).
pub(crate) fn fetch_installer() -> String {
    format!("curl -LsSf {REPOSITORY}/releases/latest/download/install.sh")
}

/// How to update a Forge that `install.sh` did not install, by the method the place of the executable shows (12.38):
/// `exe` with symbolic links resolved, `home` the person's; `None` for `install.sh`'s.
fn other_way(exe: &Path, home: Option<&Path>) -> Option<String> {
    let parts: Vec<&OsStr> = exe.iter().collect();
    if parts.windows(2).any(|w| w == ["node_modules", "@maximedepachtere"]) {
        return Some(
            "installed with npm; update it with: npm install -g @maximedepachtere/claude-forge@latest".to_owned(),
        );
    }
    let dir = exe.parent().unwrap_or(Path::new("/"));
    let root = dir.parent().filter(|_| dir.ends_with("bin"));
    if root.is_some_and(|r| r.join("pyvenv.cfg").is_file()) {
        return Some(format!(
            "installed from PyPI; update it with: uv tool upgrade {PROGRAM} (or pipx upgrade {PROGRAM})"
        ));
    }
    if root.is_some_and(|r| cargo_installed(&r.join(".crates.toml"))) {
        return Some(format!("built from source; update it with: cargo install --git {REPOSITORY} forge-cli"));
    }
    let default = home.and_then(|h| h.join(".local/bin").canonicalize().ok());
    let linked = std::fs::read_link(dir.join("forge")).is_ok_and(|to| to == Path::new(PROGRAM));
    if linked || default.as_deref() == Some(dir) {
        return None;
    }
    Some(format!(
        "cannot tell how {} was installed; replace it with a release: {} | FORGE_INSTALL_DIR={} sh",
        exe.display(),
        fetch_installer(),
        shell::quote(&dir.to_string_lossy())
    ))
}

/// Whether cargo's list of what it installed under a root holds Forge.
fn cargo_installed(list: &Path) -> bool {
    let list = std::fs::read_to_string(list).ok().and_then(|text| toml_doc::parse(&text).ok());
    let crates = list.as_ref().and_then(|l| l.get("v1")?.as_object());
    crates.is_some_and(|c| c.keys().any(|k| k.starts_with("forge-cli ")))
}

/// `forge self update`: exit 0 when replaced or already at the version (12.37); exit 1 when it refuses (an install
/// that is not `install.sh`'s, `FORGE_NO_DOWNLOAD`).
pub fn self_update(ctx: &Context<'_>, version: Option<&str>) -> Result<Exit, AppError> {
    let world = ctx.world;
    let installed = std::fs::canonicalize(ctx.exe).map_err(PathError::at(ctx.exe))?;
    if let Some(hint) = other_way(&installed, world.env.home_dir().as_deref()) {
        ctx.out.tell(&hint);
        return Ok(Exit::No);
    }
    if world.env.downloads() != Switch::On {
        ctx.out.tell("The download did not happen: downloads are turned off.");
        return Ok(Exit::No);
    }
    let version = match version {
        Some(v) => ReleaseVersion::parse(v).map_err(|e| AppError::Other(e.to_string()))?,
        None => latest_release(world).map_err(|e| AppError::Other(e.to_string()))?,
    };
    if version.as_str() == FORGE_VERSION {
        ctx.out.tell(&format!("{PROGRAM} {version} is up to date"));
        return Ok(Exit::Done);
    }
    let fetched = background_download(world, &version).map_err(|e| AppError::Other(e.to_string()))?;
    let Fetched::Installed(binary) = fetched else {
        return Err(AppError::Other(format!("another download of Forge {version} is running; try again")));
    };
    let bytes = std::fs::read(&binary).map_err(PathError::at(&binary))?;
    forge_core::fs::write_atomic(&installed, &bytes, forge_core::fs::Mode::Keep)?;
    ctx.out.tell(&format!("updated {PROGRAM} {FORGE_VERSION} to {version}"));
    Ok(Exit::Done)
}
