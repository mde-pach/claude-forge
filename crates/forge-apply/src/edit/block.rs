//! The commit-time check's marked block in a hook manager's file (10.42, 10.49, 10.62): added between Forge's
//! markers, recorded with the hash of its lines, taken out by its markers; the rest of the file never changes.

use std::sync::LazyLock;

use forge_core::PROGRAM;
use forge_core::hash::Sha256Hex;
use forge_core::lines::splice;
use forge_core::yaml_edit::append;

use crate::artifact::BlockForm;

/// The line opening a block.
static BEGIN: LazyLock<String> = LazyLock::new(|| format!("# forge: begin ({PROGRAM} remove deletes this block)"));
/// The line closing a block.
const END: &str = "# forge: end";

/// A block found by its markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// The begin marker's line index.
    begin: usize,
    /// The end marker's line index.
    end: usize,
    /// The begin marker's indentation.
    indent: String,
    /// The hash of the lines between the markers, indentation removed.
    pub(crate) hash: Sha256Hex,
}

/// The hash of a block's lines, indentation removed (spec 10 record format).
pub(crate) fn hash<S: AsRef<str>>(lines: &[S]) -> Sha256Hex {
    let body: Vec<&str> = lines.iter().map(|l| l.as_ref().trim_start()).collect();
    Sha256Hex::of_bytes(body.join("\n").as_bytes())
}

/// The block in `text`, when both markers are there in order.
pub(crate) fn find(text: &str) -> Option<Found> {
    let lines: Vec<&str> = text.lines().collect();
    let begin = lines.iter().position(|l| l.trim() == *BEGIN)?;
    let end = begin + lines[begin..].iter().position(|l| l.trim() == END)?;
    let indent = lines[begin][..lines[begin].len() - lines[begin].trim_start().len()].to_owned();
    Some(Found { begin, end, indent, hash: hash(&lines[begin + 1..end]) })
}

/// The block's lines as written at `indent`, markers included.
fn render(form: &BlockForm, indent: &str, lines: &[String]) -> Vec<String> {
    let mut out = vec![format!("{indent}{}", *BEGIN)];
    for (i, l) in lines.iter().enumerate() {
        out.push(match form {
            BlockForm::YamlList { .. } if i == 0 => format!("{indent}- {l}"),
            BlockForm::YamlList { .. } => format!("{indent}  {l}"),
            BlockForm::Shell | BlockForm::YamlMap { .. } => format!("{indent}{l}"),
        });
    }
    out.push(format!("{indent}{END}"));
    out
}

/// The hash a block of `lines` gets once written in `form`.
pub(crate) fn written_hash(form: &BlockForm, lines: &[String]) -> Sha256Hex {
    let r = render(form, "", lines);
    hash(&r[1..r.len() - 1])
}

/// `text` (`None`: the file is absent) with the block added in `form`; `None` when a YAML file has no place for it: its
/// list or map is written on one line, or it is not YAML.
pub(crate) fn insert(text: Option<&str>, form: &BlockForm, lines: &[String]) -> Option<String> {
    let text = text.unwrap_or_default();
    let block = render(form, "", lines);
    match form {
        BlockForm::Shell => Some(splice(text, usize::MAX..usize::MAX, &block)),
        BlockForm::YamlList { list } => append(text, std::slice::from_ref(list), &block),
        BlockForm::YamlMap { map, unless } => {
            let docs = forge_core::yaml::parse_lenient(text).ok()?;
            let beside = |doc: &serde_json::Value| {
                let (_, parents) = map.split_last()?;
                let holder = parents.iter().try_fold(doc, |at, key| at.get(key))?;
                unless.iter().find(|key| holder.get(key).is_some()).cloned()
            };
            if docs.iter().any(|doc| beside(doc).is_some()) { None } else { append(text, map, &block) }
        }
    }
}

/// What a person adds to a manager's file Forge cannot edit: the block's lines and the key they go under.
pub(crate) fn by_hand(form: &BlockForm, lines: &[String]) -> String {
    let under = match form {
        BlockForm::Shell => String::new(),
        BlockForm::YamlList { list } => format!("under {list}, "),
        BlockForm::YamlMap { map, .. } => format!("under {}, ", map.join(".")),
    };
    let block = render(form, "", lines);
    format!("{under}\n  {}", block[1..block.len() - 1].join("\n  "))
}

/// `text` with the found block replaced by `lines`, at the block's indentation.
pub(crate) fn replace(text: &str, found: &Found, form: &BlockForm, lines: &[String]) -> String {
    splice(text, found.begin..found.end + 1, &render(form, &found.indent, lines))
}

/// `text` without the found block. In a YAML file whose list or map held only the block, that key holds an empty one: a
/// manager refuses a key without a value (10.62).
pub(crate) fn remove(text: &str, found: &Found, yaml: bool) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let left = splice::<&str>(text, found.begin..found.end + 1, &[]);
    let empty = match emptied(&lines, found).filter(|_| yaml) {
        Some(key) => {
            let holds = if lines[found.begin + 1].trim_start().starts_with('-') { " []" } else { " {}" };
            let colon = lines[key].find(':').unwrap_or(0) + 1;
            Some((key, format!("{}{holds}{}", &lines[key][..colon], &lines[key][colon..])))
        }
        None => None,
    };
    match empty {
        Some((key, line)) => splice(&left, key..key + 1, &[line]),
        None => left,
    }
}

/// The line of the key whose list or map holds the found block and nothing else.
fn emptied(lines: &[&str], found: &Found) -> Option<usize> {
    let says = |l: &&str| !l.trim().is_empty() && !l.trim_start().starts_with('#');
    let indent = |l: &str| l.len() - l.trim_start().len();
    let key = lines[..found.begin].iter().rposition(says)?;
    let opens = lines[key].split(" #").next()?.trim_end().ends_with(':');
    let column = indent(lines[key]);
    // what follows is in it when it is deeper than the key, or an item of its list written at its column
    let more = lines[found.end + 1..]
        .iter()
        .find(|l| says(l))
        .is_some_and(|next| indent(next) > column || indent(next) == column && next.trim_start().starts_with("- "));
    (opens && !more).then_some(key)
}
