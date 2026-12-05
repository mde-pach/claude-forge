//! `forge self update [--version <v>]` (12.36–12.39): replaces the installed binary with a release, verified as the
//! launcher verifies its downloads, through a temporary file and a rename. It never touches a repository's pin.

use std::path::Path;

use forge_core::FORGE_VERSION;
use forge_core::world::env::Downloads;
use forge_launcher::{Fetched, background_download};

use crate::context::Context;
use crate::exit::{AppError, Exit};

/// The `cargo install` line of 12.4.
const CARGO_INSTALL: &str = "cargo install --git https://github.com/mde-pach/claude-forge forge-cli";
/// The largest `SHA256SUMS` read to find the latest release.
const SUMS_LIMIT: u64 = 64 * 1024;

/// How the install was made (`<state>/install.toml`'s `method`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Script,
    Npm,
    Pypi,
    Cargo,
}

fn method(marker: &Path) -> Option<Method> {
    let text = std::fs::read_to_string(marker).ok()?;
    let value: toml::Value = toml::from_str(&text).ok()?;
    match value.get("method")?.as_str()? {
        "script" => Some(Method::Script),
        "npm" => Some(Method::Npm),
        "pypi" => Some(Method::Pypi),
        "cargo" => Some(Method::Cargo),
        _ => None,
    }
}

/// The latest release's version: the version its `SHA256SUMS` names in its archives (`claude-forge-<v>-…`).
fn latest(ctx: &Context<'_>) -> Result<String, AppError> {
    let url = ctx.world.env.download_url();
    let base = match url.strip_suffix("/download") {
        Some(releases) => format!("{releases}/latest/download"),
        None => format!("{url}/latest"),
    };
    let sums = ctx
        .world
        .http
        .get_bytes(&format!("{base}/SHA256SUMS"), SUMS_LIMIT)
        .map_err(|e| AppError::Other(format!("cannot find the latest release: {e}")))?;
    String::from_utf8_lossy(&sums)
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .find_map(|name| {
            let rest = name.trim_start_matches('*').strip_prefix("claude-forge-")?;
            rest.split('-').next().map(str::to_owned)
        })
        .ok_or_else(|| AppError::Other("cannot find the latest release: its SHA256SUMS names no archive".to_owned()))
}

/// `forge self update`: exit 0 when replaced or already at the version (12.37); exit 1 when it refuses (an npm,
/// PyPI or cargo install, no marker, `FORGE_NO_DOWNLOAD`).
pub fn self_update(ctx: &Context<'_>, version: Option<&str>) -> Result<Exit, AppError> {
    let world = ctx.world;
    match method(&world.home.install_marker()) {
        Some(Method::Script) => {}
        Some(Method::Npm) => {
            ctx.out.tell("installed with npm; update it with: npm install -g @maximedepachtere/claude-forge@latest");
            return Ok(Exit::No);
        }
        Some(Method::Pypi) => {
            ctx.out.tell("installed from PyPI; update it with: uv tool upgrade claude-forge (or pipx upgrade claude-forge)");
            return Ok(Exit::No);
        }
        Some(Method::Cargo) | None => {
            ctx.out.tell(&format!("built from source; update it with: {CARGO_INSTALL}"));
            return Ok(Exit::No);
        }
    }
    if world.env.downloads() != Downloads::Allowed {
        ctx.out.tell("The download did not happen: downloads are turned off.");
        return Ok(Exit::No);
    }
    let version = match version {
        Some(v) => v.to_owned(),
        None => latest(ctx)?,
    };
    if version == FORGE_VERSION {
        ctx.out.tell(&format!("claude-forge {version} is up to date"));
        return Ok(Exit::Done);
    }
    let fetched = background_download(world, &version).map_err(|e| AppError::Other(e.to_string()))?;
    let Fetched::Installed(binary) = fetched else {
        return Err(AppError::Other(format!("another download of Forge {version} is running; try again")));
    };
    let installed = std::fs::canonicalize(ctx.exe).map_err(|e| AppError::io(ctx.exe, e))?;
    let temp = installed.with_extension("update");
    std::fs::copy(&binary, &temp).map_err(|e| AppError::io(&temp, e))?;
    std::fs::rename(&temp, &installed).map_err(|e| AppError::io(&installed, e))?;
    ctx.out.tell(&format!("updated claude-forge {FORGE_VERSION} to {version}"));
    Ok(Exit::Done)
}
