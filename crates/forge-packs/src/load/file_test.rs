//! What a file must hold, compiled ([`FileTest`]): its expressions, its keys, and the data entry a text is kept in.

use forge_core::keypath::KeyPath;

use super::cond::{At, Names, pattern};
use crate::issues::{Issues, RefusedEntry};
use crate::model::file_test::{Content, FileTest, KeyTest, Nearest, Scalar, ValueTest};
use crate::model::values::LiteralPath;
use crate::wire::OneOrMany;
use crate::wire::file_test as w;

/// `content`, `key`, `equals` and `matches`, as written.
pub(crate) type Written<'w> =
    (Option<&'w w::Content>, Option<&'w OneOrMany<String>>, Option<&'w Scalar>, Option<&'w String>);

/// The test written at `at`. `equals` and `matches` say more of a `key`.
pub(crate) fn compile<S: Copy>(
    (content, keys, equals, matches): Written<'_>,
    at: &At<'_, S>,
    names: &mut Names,
    issues: &mut Issues,
) -> Option<FileTest> {
    let tests = [("equals", equals.is_some()), ("matches", matches.is_some())];
    if let Some((name, _)) = tests.iter().find(|(_, given)| *given && keys.is_none()) {
        at.sub(name).refuse(format!("{name} is written beside key"), issues);
        return None;
    }
    // each read, so that what is refused is said at once
    let content = content.map(|written| text(written, &at.sub("content"), names, issues));
    let matches = matches.map(|written| pattern(written, &at.sub("matches"), issues));
    let keys = keys.map(|written| key_paths(written, &at.sub("key"), issues));
    let (content, matches, keys) = (all_read(content)?, all_read(matches)?, all_read(keys)?);
    let key = keys.map(|keys| KeyTest { keys, value: ValueTest { equals: equals.cloned(), matches } });
    Some(FileTest { content, key })
}

/// A field that may be left out: `None` when it is refused.
#[expect(clippy::option_option, reason = "left out, refused or read")]
fn all_read<T>(field: Option<Option<T>>) -> Option<Option<T>> {
    field.map_or(Some(None), |read| read.map(Some))
}

/// The key paths written at `at`.
pub(crate) fn key_paths<S: Copy>(
    written: &OneOrMany<String>,
    at: &At<'_, S>,
    issues: &mut Issues,
) -> Option<Vec<KeyPath>> {
    RefusedEntry::each(written.as_slice(), |key| KeyPath::parse(key))
        .map_err(|e| at.sub(e.index).refuse(e.why, issues))
        .ok()
}

/// What a text holds: an expression, the one a data entry holds (`data`), or one of its first lines.
pub(crate) fn text<S: Copy>(
    written: &w::Content,
    at: &At<'_, S>,
    names: &mut Names,
    issues: &mut Issues,
) -> Option<Content> {
    let (first_lines, matches, pointer) = match written {
        w::Content::Regex(matches) => (None, matches.clone(), at.pointer.clone()),
        w::Content::FirstLines(w) => (Some(w.first_lines), w.matches.clone(), at.sub("matches").pointer),
        w::Content::Data(d) => {
            let at = at.sub("data");
            let entry = names.data_entry(&d.data, at.file, at.pointer.clone(), issues)?;
            let serde_json::Value::String(matches) = &names.data[entry.data()][entry.key()] else {
                at.refuse(format!("the data entry {entry} is no pattern"), issues);
                return None;
            };
            (None, matches.clone(), at.pointer)
        }
    };
    Content::new(first_lines, &matches).map_err(|e| issues.error(at.file, pointer, e)).ok()
}

/// Refuses an entry of `files`, written at `at`, whose name has no format: a key is read in them (03.59).
pub(crate) fn with_format<S: Copy>(files: &[String], at: &At<'_, S>, names: &Names, issues: &mut Issues) -> Option<()> {
    let read = RefusedEntry::each(files, |file| names.engine.read_by_key(file));
    read.map(|_| ()).map_err(|e| at.sub(e.index).refuse(e.why, issues)).ok()
}

/// What one entry of `not`, or the fields beside `files`, say.
pub(crate) fn held<S: Copy>(w: &w::Held, at: &At<'_, S>, names: &mut Names, issues: &mut Issues) -> Option<FileTest> {
    compile((w.content.as_ref(), w.key.as_ref(), w.equals.as_ref(), w.matches.as_ref()), at, names, issues)
}

/// What a file must not hold, the `not` written at `at`: none of these.
pub(crate) fn none_of<S: Copy>(
    w: Option<&OneOrMany<w::Held>>,
    at: &At<'_, S>,
    names: &mut Names,
    issues: &mut Issues,
) -> Option<Vec<FileTest>> {
    let mut one = |w: &w::Held, at: At<'_, S>| {
        let test = held(w, &at, names, issues)?;
        if test.is_empty() {
            at.refuse("what the file must not hold is a `content` or a `key`", issues);
            return None;
        }
        Some(test)
    };
    let all: Vec<_> = match w {
        None => Vec::new(),
        Some(OneOrMany::One(w)) => vec![one(w, At { file: at.file, pointer: at.pointer.clone(), site: at.site })],
        Some(OneOrMany::Many(list)) => list.iter().enumerate().map(|(i, w)| one(w, at.sub(i))).collect(),
    };
    all.into_iter().collect()
}

/// The nearest file written at `at`.
pub(crate) fn nearest<S: Copy>(
    w: &w::Nearest,
    at: &At<'_, S>,
    names: &mut Names,
    issues: &mut Issues,
) -> Option<Nearest> {
    let holds = held(&w.held, at, names, issues);
    let not = none_of(w.not.as_ref(), &at.sub("not"), names, issues);
    let (holds, not) = (holds?, not?);
    let (list, at) = (w.files.as_slice(), at.sub("files"));
    if not.iter().chain([&holds]).any(|test| test.key.is_some()) {
        with_format(list, &at, names, issues)?;
    }
    let files = RefusedEntry::each(list, |f| LiteralPath::try_from(f.clone()));
    let files = files.map_err(|e| at.sub(e.index).refuse(e.why, issues)).ok()?;
    Some(Nearest { files, holds, not })
}
