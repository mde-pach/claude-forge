//! The regular expressions a glob with a wildcard is matched by.

use super::Dialect;

/// The hidden-segment guard.
const GUARD: &str = r"(?!\.)";

/// The expressions of `pattern`: without the guards (exact for a path with no hidden segment), and with them when its
/// dialect skips hidden segments and it has a wildcard a guard applies to. `Err`: why it is no glob.
pub(super) fn of(pattern: &str, dialect: Dialect) -> Result<(String, Option<String>), String> {
    let chars: Vec<char> = pattern.chars().collect();
    let plain = format!("^{}$", Compiler { dialect: Dialect::Names, guards: false }.source(&chars, true)?);
    regex_syntax::ast::parse::Parser::new().parse(&plain).map_err(|e| e.kind().to_string())?;
    let guarded = Compiler { dialect, guards: true }.source(&chars, true)?;
    Ok((plain, guarded.contains(GUARD).then(|| format!("^{guarded}$"))))
}

struct Compiler {
    dialect: Dialect,
    /// Whether the regex may use lookaheads (the backtracking engine): else a class excludes `/` by intersection.
    guards: bool,
}

impl Compiler {
    /// [`GUARD`] before a wildcard that starts a segment, when hidden segments are skipped.
    fn guard(&self, seg_start: bool) -> &'static str {
        if seg_start && self.dialect == Dialect::Files { GUARD } else { "" }
    }

    /// A segment that is not hidden (when hidden segments are skipped), possibly empty.
    fn any_segment(&self) -> String {
        format!("{}[^/]*", self.guard(true))
    }

    /// Regex source for `g`; `seg_start` says whether `g` starts at the beginning of a path segment. A `[` or `{`
    /// that is not closed is an error: the text is a pattern (it has a wildcard), and not a valid one.
    fn source(&self, g: &[char], mut seg_start: bool) -> Result<String, String> {
        let mut out = String::new();
        let mut i = 0;
        while i < g.len() {
            let (regex, len, next_seg_start) = match g[i] {
                '*' => self.stars(g, i, seg_start),
                '?' => (format!("{}[^/]", self.guard(seg_start)), 1, false),
                '[' => self.class(g, i, seg_start).ok_or("a `[` that is not closed")?,
                '{' => self.alternatives(g, i, seg_start)?.ok_or("a `{` that is not closed")?,
                '/' => ("/".to_owned(), 1, true),
                other => literal(other),
            };
            out.push_str(&regex);
            i += len;
            seg_start = next_seg_start;
        }
        Ok(out)
    }

    /// The run of `*` at `i`: `**/` is zero or more directories, `**` any run crossing `/` (a segment it enters
    /// must not be hidden), `*` any run within the segment.
    fn stars(&self, g: &[char], i: usize, seg_start: bool) -> Piece {
        let n = g[i..].iter().take_while(|&&c| c == '*').count();
        if n >= 2 && seg_start && g.get(i + n) == Some(&'/') {
            return (format!("(?:{}/)*", self.any_segment()), n + 1, true);
        }
        let run = if n >= 2 { format!("(?:[^/]|/{})*", self.guard(true)) } else { "[^/]*".to_owned() };
        (format!("{}{run}", self.guard(seg_start)), n, false)
    }

    /// The `[…]` class at `i` (`!` or `^` negates), or `None` when it is not closed.
    fn class(&self, g: &[char], i: usize, seg_start: bool) -> Option<Piece> {
        let end = class_end(g, i)?;
        let body = &g[i + 1..end];
        let (negated, body) = match body.first() {
            Some('!' | '^') => ("^", &body[1..]),
            _ => ("", body),
        };
        let body: String = body
            .iter()
            .map(
                |&ch| if matches!(ch, '\\' | ']' | '^' | '[' | '&' | '~') { format!("\\{ch}") } else { ch.to_string() },
            )
            .collect();
        let class = if self.guards { format!("(?!/)[{negated}{body}]") } else { format!("[[{negated}{body}]&&[^/]]") };
        Some((format!("{}{class}", self.guard(seg_start)), end + 1 - i, false))
    }

    /// The `{a,b}` alternatives at `i` (nested braces kept whole), or `None` when it is not closed. The text after
    /// starts a segment when every alternative ends with `/`.
    fn alternatives(&self, g: &[char], i: usize, seg_start: bool) -> Result<Option<Piece>, String> {
        let mut alts = Vec::new();
        let mut depth = 0;
        let mut start = i + 1;
        let mut class = i;
        for (k, &c) in g.iter().enumerate().skip(i + 1) {
            match c {
                // A brace or comma inside a class is a character of it.
                _ if k <= class => {}
                '[' => class = class_end(g, k).unwrap_or(class),
                '{' => depth += 1,
                '}' if depth > 0 => depth -= 1,
                '}' => {
                    alts.push(&g[start..k]);
                    let parts: Vec<String> =
                        alts.iter().map(|a| self.source(a, seg_start)).collect::<Result<_, _>>()?;
                    let next_seg_start = alts.iter().all(|a| a.last() == Some(&'/'));
                    return Ok(Some((format!("(?:{})", parts.join("|")), k + 1 - i, next_seg_start)));
                }
                ',' if depth == 0 => {
                    alts.push(&g[start..k]);
                    start = k + 1;
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

/// A piece of regex source, the number of glob characters it stands for, and whether the text after it starts a
/// path segment.
type Piece = (String, usize, bool);

/// `c` matched as itself.
fn literal(c: char) -> Piece {
    let mut buf = [0u8; 4];
    (fancy_regex::escape(c.encode_utf8(&mut buf)).into_owned(), 1, false)
}

/// Where the class opened by the `[` at `i` closes, when it does: its first character is one of it, a `]` too.
pub(super) fn class_end(g: &[char], i: usize) -> Option<usize> {
    g.iter().skip(i + 2).position(|&x| x == ']').map(|n| n + i + 2)
}
