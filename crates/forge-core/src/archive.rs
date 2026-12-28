//! Taking executables out of a verified release asset: a `.zip`, a tarball or an executable, bare or compressed
//! (`.gz`, `.xz`, `.zst`).
//!
//! Only regular files whose last path component is one of the wanted names are read, and each is written to
//! `<dest>/<name>` under that fixed name, so an archive's own paths (`../`, absolute, symbolic links) never decide
//! where anything lands.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use ruzstd::decoding::StreamingDecoder;
use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};

/// The form of a release asset.
#[derive(Debug, Clone, Copy)]
enum Form {
    /// A zip file.
    Zip,
    /// A tarball.
    Tar(Compression),
    /// The executable itself.
    Alone(Compression),
}

/// What an asset is compressed with.
#[derive(Debug, Clone, Copy)]
enum Compression {
    No,
    Gz,
    Xz,
    Zstd,
}

/// The form an asset's file name says, by its first ending here.
const FORMS: [(&str, Form); 11] = [
    (".zip", Form::Zip),
    (".tar", Form::Tar(Compression::No)),
    (".tar.gz", Form::Tar(Compression::Gz)),
    (".tgz", Form::Tar(Compression::Gz)),
    (".tar.xz", Form::Tar(Compression::Xz)),
    (".txz", Form::Tar(Compression::Xz)),
    (".tar.zst", Form::Tar(Compression::Zstd)),
    (".tzst", Form::Tar(Compression::Zstd)),
    (".gz", Form::Alone(Compression::Gz)),
    (".xz", Form::Alone(Compression::Xz)),
    (".zst", Form::Alone(Compression::Zstd)),
];

/// The endings of archives that are not unpacked: a file named so is no executable.
const NOT_UNPACKED: [&str; 8] = [".bz2", ".tbz", ".tbz2", ".lz", ".lz4", ".lzma", ".7z", ".rar"];

/// The form of the asset named `name`, an executable as it is where its name says no other; `None`: an archive that
/// is not unpacked.
fn form_of(name: &str) -> Option<Form> {
    match FORMS.iter().find(|(ending, _)| name.ends_with(ending)) {
        Some((_, form)) => Some(*form),
        None => (!NOT_UNPACKED.iter().any(|ending| name.ends_with(ending))).then_some(Form::Alone(Compression::No)),
    }
}

/// Whether the asset named `name` is one [`extract`] reads.
pub fn is_read(name: &str) -> bool {
    form_of(name).is_some()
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
    /// Its name says an archive of another form.
    #[error("{0} is an archive of a form that is not unpacked")]
    Form(String),
    /// An asset that is no archive is one executable, but several (or none) were wanted.
    #[error("an asset that is no archive holds exactly one executable, {0} were wanted")]
    NotAnArchive(usize),
}

/// Writes each of `names` found in `asset`, whose file name is `name`, to `<dest>/<name>`, executable; every one must
/// be found.
pub fn extract(asset: &Path, name: &str, names: &[&str], dest: &Path) -> Result<(), ArchiveError> {
    let mut found = BTreeSet::new();
    // A regular file whose last path component is `base`: written if it is a wanted name not seen yet.
    let mut keep = |base: &str, r: &mut dyn Read| match names.iter().find(|n| **n == base) {
        Some(name) if found.insert(*name) => write_member(r, &dest.join(name)),
        _ => Ok(()),
    };
    match form_of(name).ok_or_else(|| ArchiveError::Form(name.to_owned()))? {
        Form::Zip => zip_files(asset, &mut keep)?,
        Form::Tar(by) => tar_files(decompressed(asset, by)?, &mut keep)?,
        Form::Alone(by) => {
            let [name] = names else {
                return Err(ArchiveError::NotAnArchive(names.len()));
            };
            keep(name, &mut decompressed(asset, by)?)?;
        }
    }
    for n in names {
        if !found.contains(n) {
            return Err(ArchiveError::Missing((*n).to_owned()));
        }
        fs::set_permissions(dest.join(n), fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// What `asset` holds, every part of it where several were compressed one after the other.
fn decompressed(asset: &Path, by: Compression) -> io::Result<Box<dyn Read>> {
    let file = File::open(asset)?;
    Ok(match by {
        Compression::No => Box::new(file),
        Compression::Gz => Box::new(flate2::read::MultiGzDecoder::new(file)),
        Compression::Xz => Box::new(lzma_rust2::XzReader::new(BufReader::new(file), true)),
        Compression::Zstd => Box::new(io::Cursor::new(zstd(&fs::read(asset)?)?)),
    })
}

/// What `packed` holds: its frames, one after the other, as `pzstd` and `zstd -T` write them.
fn zstd(mut packed: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    while !packed.is_empty() {
        match StreamingDecoder::new(&mut packed) {
            Ok(mut frame) => {
                frame.read_to_end(&mut out)?;
                let (said, is) = (frame.decoder.get_checksum_from_data(), frame.decoder.get_calculated_checksum());
                if said.is_some() && said != is {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "its content is not what its checksum says",
                    ));
                }
            }
            Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame { length, .. })) => {
                packed = usize::try_from(length).ok().and_then(|n| packed.get(n..)).unwrap_or_default();
            }
            Err(e) => return Err(io::Error::other(e)),
        }
    }
    Ok(out)
}

/// Takes a regular file of an archive by its last path component.
type Keep<'a> = dyn FnMut(&str, &mut dyn Read) -> io::Result<()> + 'a;

fn tar_files(mut read: impl Read, keep: &mut Keep<'_>) -> Result<(), ArchiveError> {
    let mut tar = tar::Archive::new(&mut read);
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
    // the archive ends before its file does, whose last bytes say that it is whole
    io::copy(&mut read, &mut io::sink())?;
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
