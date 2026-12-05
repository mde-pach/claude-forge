//! Taking executables out of a verified release asset (`.tar.gz`, `.tgz`, `.zip`, or a bare executable).
//!
//! Only regular files whose last path component is one of the wanted names are read, and each is written to
//! `<dest>/<name>` under that fixed name, so an archive's own paths (`../`, absolute, symbolic links) never decide
//! where anything lands.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// The form of a release asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    /// A gzipped tarball.
    TarGz,
    /// A zip file.
    Zip,
    /// The executable itself.
    Raw,
}

impl ArchiveKind {
    /// The kind an asset's file name says (`.tar.gz`/`.tgz`, `.zip`, else raw).
    pub fn of(asset_name: &str) -> ArchiveKind {
        if asset_name.ends_with(".tar.gz") || asset_name.ends_with(".tgz") {
            ArchiveKind::TarGz
        } else if asset_name.ends_with(".zip") {
            ArchiveKind::Zip
        } else {
            ArchiveKind::Raw
        }
    }
}

/// Extraction failed.
#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    /// Reading the asset or writing an executable failed.
    #[error("cannot extract: {0}")]
    Io(#[from] io::Error),
    /// The zip file is malformed.
    #[error("not a valid zip file: {0}")]
    Zip(String),
    /// A wanted executable is not in the asset.
    #[error("the archive holds no {0}")]
    Missing(String),
    /// A raw asset is one executable, but several (or none) were wanted.
    #[error("a raw asset holds exactly one executable, {0} were wanted")]
    RawNeedsOne(usize),
}

/// Writes each of `names` found in `asset` to `<dest>/<name>`, executable; every name must be found.
pub fn extract(asset: &Path, kind: ArchiveKind, names: &[&str], dest: &Path) -> Result<(), ArchiveError> {
    let mut found = BTreeSet::new();
    match kind {
        ArchiveKind::Raw => {
            let [name] = names else {
                return Err(ArchiveError::RawNeedsOne(names.len()));
            };
            fs::copy(asset, dest.join(name))?;
            found.insert(*name);
        }
        ArchiveKind::TarGz => {
            let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(File::open(asset)?));
            for entry in tar.entries()? {
                let mut entry = entry?;
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let path = entry.path()?.into_owned();
                let Some(base) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if let Some(name) = names.iter().find(|n| **n == base)
                    && found.insert(*name)
                {
                    write_member(&mut entry, &dest.join(name))?;
                }
            }
        }
        ArchiveKind::Zip => {
            let zip_err = |e: zip::result::ZipError| ArchiveError::Zip(e.to_string());
            let mut zip = zip::ZipArchive::new(File::open(asset)?).map_err(zip_err)?;
            for i in 0..zip.len() {
                let mut file = zip.by_index(i).map_err(zip_err)?;
                if !file.is_file() {
                    continue;
                }
                let Ok(raw) = file.name().map(std::borrow::Cow::into_owned) else {
                    continue;
                };
                let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
                if let Some(name) = names.iter().find(|n| **n == base)
                    && found.insert(*name)
                {
                    write_member(&mut file, &dest.join(name))?;
                }
            }
        }
    }
    for n in names {
        if !found.contains(n) {
            return Err(ArchiveError::Missing((*n).to_owned()));
        }
        fs::set_permissions(dest.join(n), fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn write_member(r: &mut impl Read, to: &Path) -> io::Result<()> {
    let mut out = File::create(to)?;
    io::copy(r, &mut out)?;
    out.sync_all()
}
