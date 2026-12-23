//! The names of the norms files apply writes (05.3): `.claude/rules/forge-<pack>.md`, and `forge-<pack>-<hash>.md` for
//! the norms of a pack that hold in some of its units only. A name says whose it is: the loader refuses two packs whose
//! files could share one (02.70).

use forge_core::hash::Sha256Hex;

/// Claude Code's rules directory, where norms files go.
pub const RULES_DIR: &str = ".claude/rules";
/// What every norms file is named.
pub const ALL: &str = "forge-*.md";

/// The hex digits of a narrower unit set's hash in its file's name.
const SET_HASH: usize = 8;

/// The name of the file of `pack`'s norms: those that hold in all of its units, or in the ones at `dirs`.
pub fn name(pack: &str, dirs: Option<&[String]>) -> String {
    let pack = pack.replace('/', "-");
    let Some(dirs) = dirs else { return format!("forge-{pack}.md") };
    let lines: String = dirs.iter().map(|d| format!("{d}\n")).collect();
    format!("forge-{pack}-{}.md", &Sha256Hex::of_bytes(lines.as_bytes()).as_str()[..SET_HASH])
}

/// Whether the file `file` of the rules directory is one of `pack`'s.
pub fn is_of(file: &str, pack: &str) -> bool {
    let own = name(pack, None);
    let is_hash = |h: &str| h.len() == SET_HASH && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    file == own
        || (own.strip_suffix(".md").and_then(|own| file.strip_prefix(own)))
            .and_then(|rest| rest.strip_prefix('-')?.strip_suffix(".md"))
            .is_some_and(is_hash)
}
