//! The `read`s of an `ecosystem.yaml` (03.77): the format of the files each is of, and its words with its code.

use forge_core::glob::Glob;

use super::EcoFile;
use crate::fields::OneOrMany;
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::Owner;
use crate::model::code::{CodeRef, kind};
use crate::model::package_read::PackageRead;
use crate::model::values::DataFormat;

/// The format of the files a `read` is of (03.59): the one of their `names`, at `at`, the same for all; a text when it
/// reads no key.
pub(super) fn read_format(
    read: Option<&OneOrMany<PackageRead<String>>>,
    names: &[Glob],
    file: &FileRef,
    (p, at): (&str, &str),
    ctx: &mut Ctx<'_>,
) -> Option<DataFormat> {
    let read = read.map_or(&[][..], OneOrMany::as_slice);
    let keyed = read.iter().filter(|r| !r.key.is_empty()).count();
    if keyed == 0 {
        return Some(DataFormat::Text);
    }
    if keyed < read.len() {
        let why = "a file is read by its keys or as a whole text, not both: write one source for each";
        ctx.issues.error(file, ptr(p, "read"), why);
        return None;
    }
    format_of(names, file, (p, at), ctx)
}

/// The one format of the files `names` (03.59), written at `at` of `p`.
pub(super) fn format_of(
    names: &[Glob],
    file: &FileRef,
    (p, at): (&str, &str),
    ctx: &mut Ctx<'_>,
) -> Option<DataFormat> {
    let mut formats =
        names.iter().map(|name| ctx.format(name.as_str(), file, ptr(p, at))).collect::<Option<Vec<_>>>()?;
    formats.dedup();
    if formats.len() > 1 {
        ctx.issues.error(file, ptr(p, at), "these files are of two formats: write one source for each (03.59)");
        return None;
    }
    formats.pop()
}

/// A `read` at `p` (03.77): its words go together, its code is of the file's pack.
pub(super) fn package_reads(
    read: Option<&OneOrMany<PackageRead<String>>>,
    f: &EcoFile,
    p: &str,
    ctx: &mut Ctx<'_>,
) -> Vec<PackageRead<CodeRef<kind::Form>>> {
    let (owner, file) = (&Owner::Pack(f.pack.clone()), &f.file);
    let one = |(at, r): (String, &PackageRead<String>)| {
        for (word, why) in r.problems() {
            ctx.issues.error(file, format!("{at}{word}"), format!("{why} (03.77)"));
        }
        let code = match &r.read_by {
            Some(name) => Some(ctx.code_ref::<kind::Form>(name, owner, file, ptr(&at, "read_by"))?),
            None => None,
        };
        let mut read = r.clone().with_code(code);
        for refers in &mut read.refers {
            if refers.lines.is_some() {
                refers.format = Some(DataFormat::Text);
            } else if !refers.files.is_empty() {
                refers.format = format_of(&refers.files, file, (&at, "refers"), ctx);
            }
        }
        Some(read)
    };
    read.into_iter().flat_map(|read| read.placed(ptr(p, "read"))).filter_map(one).collect()
}
