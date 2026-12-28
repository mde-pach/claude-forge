//! Taking executables out of a verified release asset (`.tar.gz`, `.tgz`, `.tar.xz`, `.tar.zst`,
//! `.zip`, or an executable, bare or in `.gz`).
//!
//! Only regular files whose last path component is one of the wanted names are read, and each is written to
//! `<dest>/<name>` under that fixed name, so an archive's own paths (`../`, absolute, symbolic links) never decide
//! where anything lands.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// The form of a release asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    /// A gzipped tarball.
    TarGz,
    /// A tarball compressed with xz.
    TarXz,
    /// A tarball compressed with zstd.
    TarZst,
    /// A zip file.
    Zip,
    /// The executable itself, gzipped.
    Gz,
    /// The executable itself.
    Raw,
}

impl ArchiveKind {
    /// The kind an asset's file name says (`.tar.gz`/`.tgz`, `.tar.xz`, `.tar.zst`, `.zip`, `.gz`, else raw).
    pub fn of(asset_name: &str) -> ArchiveKind {
        if asset_name.ends_with(".tar.gz") || asset_name.ends_with(".tgz") {
            ArchiveKind::TarGz
        } else if asset_name.ends_with(".tar.xz") {
            ArchiveKind::TarXz
        } else if asset_name.ends_with(".tar.zst") {
            ArchiveKind::TarZst
        } else if asset_name.ends_with(".zip") {
            ArchiveKind::Zip
        } else if asset_name.ends_with(".gz") {
            ArchiveKind::Gz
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
    /// An asset that is no archive is one executable, but several (or none) were wanted.
    #[error("an asset that is no archive holds exactly one executable, {0} were wanted")]
    NotAnArchive(usize),
}

/// Writes each of `names` found in `asset` to `<dest>/<name>`, executable; every name must be found.
pub fn extract(asset: &Path, kind: ArchiveKind, names: &[&str], dest: &Path) -> Result<(), ArchiveError> {
    let mut found = BTreeSet::new();
    // A regular file whose last path component is `base`: written if it is a wanted name not seen yet.
    let mut keep = |base: &str, r: &mut dyn Read| match names.iter().find(|n| **n == base) {
        Some(name) if found.insert(*name) => write_member(r, &dest.join(name)),
        _ => Ok(()),
    };
    match kind {
        ArchiveKind::Raw | ArchiveKind::Gz => {
            let [name] = names else {
                return Err(ArchiveError::NotAnArchive(names.len()));
            };
            let file = File::open(asset)?;
            match kind {
                ArchiveKind::Gz => keep(name, &mut flate2::read::GzDecoder::new(file))?,
                _ => keep(name, &mut { file })?,
            }
        }
        ArchiveKind::TarGz => tar_files(flate2::read::GzDecoder::new(File::open(asset)?), &mut keep)?,
        ArchiveKind::TarXz => {
            tar_files(lzma_rust2::XzReader::new(BufReader::new(File::open(asset)?), true), &mut keep)?
        }
        ArchiveKind::TarZst => {
            let read = ruzstd::decoding::StreamingDecoder::new(BufReader::new(File::open(asset)?));
            tar_files(read.map_err(io::Error::other)?, &mut keep)?;
        }
        ArchiveKind::Zip => zip_files(asset, &mut keep)?,
    }
    for n in names {
        if !found.contains(n) {
            return Err(ArchiveError::Missing((*n).to_owned()));
        }
        fs::set_permissions(dest.join(n), fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Takes a regular file of an archive by its last path component.
type Keep<'a> = dyn FnMut(&str, &mut dyn Read) -> io::Result<()> + 'a;

fn tar_files(read: impl Read, keep: &mut Keep<'_>) -> Result<(), ArchiveError> {
    let mut tar = tar::Archive::new(read);
    for entry in tar.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.into_owned();
        if let Some(base) = path.file_name().and_then(|n| n.to_str()) {
            keep(base, &mut entry)?;
        }
    }
    Ok(())
}

fn zip_files(asset: &Path, keep: &mut Keep<'_>) -> Result<(), ArchiveError> {
    let zip_err = |e: zip::result::ZipError| ArchiveError::Zip(e.to_string());
    let mut zip = zip::ZipArchive::new(File::open(asset)?).map_err(zip_err)?;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(zip_err)?;
        if let (true, Ok(raw)) = (file.is_file(), file.name().map(std::borrow::Cow::into_owned)) {
            keep(raw.rsplit(['/', '\\']).next().unwrap_or(""), &mut file)?;
        }
    }
    Ok(())
}

fn write_member(r: &mut dyn Read, to: &Path) -> io::Result<()> {
    let mut out = File::create(to)?;
    io::copy(r, &mut out)?;
    out.sync_all()
}
