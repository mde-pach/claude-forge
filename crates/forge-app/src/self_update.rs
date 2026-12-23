//! `forge self update [--version <v>]` (12.36–12.39): replaces the installed binary with a release, verified as the
//! launcher verifies its downloads, through a temporary file and a rename. It never touches a repository's pin.

use std::ffi::OsStr;
use std::path::Path;

use forge_core::ids::ReleaseVersion;
use forge_core::world::env::Switch;
use forge_core::{FORGE_VERSION, PROGRAM, shell, toml_doc};
use forge_launcher::{Fetched, background_download, latest_release};

use crate::context::Context;
use crate::exit::{AppError, Exit};

/// The `cargo install` line of 12.4.
const CARGO_INSTALL: &str = "cargo install --git https://github.com/mde-pach/claude-forge forge-cli";
/// What prints `install.sh`, for `sh` to read (12.8).
pub(crate) const FETCH_INSTALLER: &str =
    "curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh";

/// How this Forge was installed (12.38).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Install {
    Npm,
    Pypi,
    Cargo,
    /// `install.sh`.
    Script,
    Unknown,
}

impl Install {
    /// The method the place of the executable shows: `exe` with symbolic links resolved, `home` the person's.
    fn of(exe: &Path, home: Option<&Path>) -> Install {
        let parts: Vec<&OsStr> = exe.iter().collect();
        if parts.windows(2).any(|w| w == ["node_modules", "@maximedepachtere"]) {
            return Install::Npm;
        }
        let Some(dir) = exe.parent() else {
            return Install::Unknown;
        };
        let root = dir.parent().filter(|_| dir.ends_with("bin"));
        if root.is_some_and(|r| r.join("pyvenv.cfg").is_file()) {
            return Install::Pypi;
        }
        if root.is_some_and(|r| cargo_installed(&r.join(".crates.toml"))) {
            return Install::Cargo;
        }
        let default = home.and_then(|h| h.join(".local/bin").canonicalize().ok());
        let linked = std::fs::read_link(dir.join("forge")).is_ok_and(|to| to == Path::new(PROGRAM));
        if linked || default.as_deref() == Some(dir) { Install::Script } else { Install::Unknown }
    }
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
    let installed = std::fs::canonicalize(ctx.exe).map_err(|e| AppError::io(ctx.exe, e))?;
    let hint = match Install::of(&installed, world.env.home_dir().as_deref()) {
        Install::Script => None,
        Install::Npm => {
            Some("installed with npm; update it with: npm install -g @maximedepachtere/claude-forge@latest".to_owned())
        }
        Install::Pypi => Some(
            "installed from PyPI; update it with: uv tool upgrade claude-forge (or pipx upgrade claude-forge)"
                .to_owned(),
        ),
        Install::Cargo => Some(format!("built from source; update it with: {CARGO_INSTALL}")),
        Install::Unknown => {
            let dir = installed.parent().unwrap_or(Path::new("/")).to_string_lossy();
            Some(format!(
                "cannot tell how {} was installed; replace it with a release: {FETCH_INSTALLER} | FORGE_INSTALL_DIR={} sh",
                installed.display(),
                shell::quote(&dir)
            ))
        }
    };
    if let Some(hint) = hint {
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
    let bytes = std::fs::read(&binary).map_err(|e| AppError::io(&binary, e))?;
    forge_core::fs::write_atomic(&installed, &bytes, forge_core::fs::Mode::Keep)
        .map_err(|e| AppError::io(&e.path, e.source))?;
    ctx.out.tell(&format!("updated {PROGRAM} {FORGE_VERSION} to {version}"));
    Ok(Exit::Done)
}
