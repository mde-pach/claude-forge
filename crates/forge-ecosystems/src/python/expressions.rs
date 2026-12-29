//! The types of a file's expressions, as `ty server` tells them: a name's, asked where it is in the file; any other's,
//! asked of a fresh name it is bound to in a copy shown in memory only.

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use forge_sdk::position::Pos;
use forge_sdk::types::ServerError;

use super::imports::line_end;
use super::types::Python;
use crate::lsp::{Later, Loc, Protocol};
use crate::type_server::{Overlay, TypeService, overlay};

/// Each range's type definitions.
type Types = HashMap<usize, Vec<Loc>>;

/// The type definitions of each of `ranges` of `text`, which `path` is shown as, and still is after; `None`: the range
/// cannot be checked.
pub(super) fn types_of(
    s: &mut TypeService<Python>,
    path: &Path,
    text: &str,
    ranges: &[(usize, usize)],
) -> Result<Vec<Option<Vec<Loc>>>, ServerError> {
    let named = ranges.iter().enumerate().filter_map(|(n, &(a, b))| Some((n, last_name(text, a, b)?)));
    let mut types = types_at(s, path, text, named)()?;
    let rest: Vec<usize> = (0..ranges.len()).filter(|n| !types.contains_key(n)).collect();
    if !rest.is_empty() {
        let mut copies = Copies { s, path, text, ranges, own_errors: None };
        let (bound, unbound) = copies.bound(rest)?;
        types.extend(bound);
        copies.s.server.show(path, text);
        if !unbound.is_empty() {
            types.extend(copies.probed(unbound)?);
            copies.s.server.show(path, text);
        }
    }
    Ok((0..ranges.len()).map(|n| types.remove(&n)).collect())
}

/// Asks the type definition at each of `places` (a range, and where to ask in `text`, which `path` is shown as), all at
/// once: the answers, waited for when called.
fn types_at(
    s: &TypeService<Python>,
    path: &Path,
    text: &str,
    places: impl Iterator<Item = (usize, usize)>,
) -> Later<Types> {
    let waits: Vec<_> =
        places.map(|(n, at)| (n, s.server.locations("typeDefinition", path, Pos::of(text, at)))).collect();
    Box::new(move || waits.into_iter().map(|(n, w)| Ok((n, w()?.into_iter().map(|l| l.0).collect()))).collect())
}

/// The copies of a file shown to the server in its place, some of its expressions rewritten.
struct Copies<'a> {
    s: &'a mut TypeService<Python>,
    path: &'a Path,
    text: &'a str,
    ranges: &'a [(usize, usize)],
    /// Where the file's own syntax errors are, once asked.
    own_errors: Option<Vec<usize>>,
}

impl Copies<'_> {
    /// Shows `copy` and asks the type definition at each of `places`, in one go: where its syntax errors are, and the
    /// answers.
    fn ask(
        &mut self,
        copy: &str,
        places: impl Iterator<Item = (usize, usize)>,
    ) -> Result<(Vec<usize>, Types), ServerError> {
        self.s.server.show(self.path, copy);
        let syntax = self.s.syntax_errors(self.path);
        let types = types_at(self.s, self.path, copy, places);
        let errors = syntax()?.into_iter().map(|p| p.index(copy)).collect();
        Ok((errors, types()?))
    }

    /// Where the syntax errors of `copy` are.
    fn errors_of(&mut self, copy: &str) -> Result<Vec<usize>, ServerError> {
        self.s.server.show(self.path, copy);
        Ok(self.s.syntax_errors(self.path)()?.into_iter().map(|p| p.index(copy)).collect())
    }

    /// Where the file's own syntax errors are.
    fn own_errors(&mut self) -> Result<Vec<usize>, ServerError> {
        if self.own_errors.is_none() {
            self.own_errors = Some(self.errors_of(self.text)?);
        }
        Ok(self.own_errors.clone().unwrap_or_default())
    }

    /// The types of the `ns` expressions, each bound in place to a fresh name, and those it cannot be asked of. Code that
    /// is not an expression (a parameter's or a keyword argument's name) makes its binding unparsable.
    fn bound(&mut self, mut ns: Vec<usize>) -> Result<(Types, Vec<usize>), ServerError> {
        let mut unbound = Vec::new();
        while !ns.is_empty() {
            let copy = bind(self.text, self.ranges, |n| ns.contains(&n));
            let (errors, types) = self.ask(&copy.text, ns.iter().filter_map(|&n| Some((n, copy.opens[n]? + 3))))?;
            let unparsable = if errors.is_empty() { Vec::new() } else { self.unparsable(&copy, &errors, &ns)? };
            if unparsable.is_empty() {
                // the errors, if any, are not one binding's: what was found is the answer
                return Ok((types, unbound));
            }
            ns.retain(|n| !unparsable.contains(n));
            unbound.extend(unparsable);
        }
        Ok((Types::new(), unbound))
    }

    /// The `ns` whose binding makes the `errors` of `copy` beyond the file's own: those an error falls in (one of the
    /// file's own excepted), else those that alone have more errors than the file.
    fn unparsable(&mut self, copy: &Overlay, errors: &[usize], ns: &[usize]) -> Result<Vec<usize>, ServerError> {
        let own = self.own_errors()?;
        if errors.len() <= own.len() {
            return Ok(Vec::new());
        }
        let within =
            |n: usize, at: usize| copy.opens[n].zip(copy.closes[n]).is_some_and(|(o, c)| o <= at && at < c + 2);
        let is_own = |n: usize| own.iter().any(|&e| self.ranges[n].0 <= e && e < self.ranges[n].1);
        let blamed = ns.iter().copied().filter(|&n| errors.iter().any(|&e| within(n, e)) && !is_own(n));
        let mut found: Vec<usize> = blamed.collect();
        if found.is_empty() {
            for &n in ns {
                if self.errors_of(&bind(self.text, self.ranges, |m| m == n).text)?.len() > own.len() {
                    found.push(n);
                }
            }
        }
        Ok(found)
    }

    /// The types of the `ns` expressions that could not be bound in place (a comprehension's iterable, an annotation),
    /// each bound instead to a probe name on a line of its own just before its statement (`__forge_h<n> = (<expr>)`,
    /// above its decorators, at its indentation), as the enclosing scope evaluates it: all at once, less those a syntax
    /// error beyond the file's own falls in; each alone when the errors fall in none.
    fn probed(&mut self, mut ns: Vec<usize>) -> Result<Types, ServerError> {
        ns.sort_unstable();
        while !ns.is_empty() {
            let Asked { fine, blamed, types } = self.probe(&ns)?;
            if fine {
                return Ok(types);
            }
            if blamed.is_empty() {
                return self.probed_alone(&ns);
            }
            ns.retain(|n| !blamed.contains(n));
        }
        Ok(Types::new())
    }

    /// The types of those of `ns` that a probe of its own adds no syntax error for.
    fn probed_alone(&mut self, ns: &[usize]) -> Result<Types, ServerError> {
        let mut found = Types::new();
        for &n in ns {
            let alone = self.probe(&[n])?;
            found.extend(alone.types.into_iter().filter(|_| alone.fine));
        }
        Ok(found)
    }

    /// Asks the types of `ns` in a copy with a probe for each.
    fn probe(&mut self, ns: &[usize]) -> Result<Asked, ServerError> {
        let (copy, probes) = probe(self.text, self.ranges, ns);
        let (errors, types) = self.ask(&copy, probes.iter().map(|p| (p.n, p.name)))?;
        let fine = errors.len() <= self.own_errors()?.len();
        let blamed = probes.iter().filter(|p| errors.iter().any(|e| p.line.contains(e))).map(|p| p.n).collect();
        Ok(Asked { fine, blamed, types })
    }
}

/// What a copy with probes said.
struct Asked {
    /// It has no more syntax errors than the file.
    fine: bool,
    /// The probes an error falls in.
    blamed: Vec<usize>,
    types: Types,
}

/// An expression bound on a line of its own.
struct Probe {
    /// Its range.
    n: usize,
    /// Where its name is.
    name: usize,
    /// Its line.
    line: Range<usize>,
}

/// `text` with each of `ns`'s expressions bound to a probe name before its statement, and the probes.
fn probe(text: &str, ranges: &[(usize, usize)], ns: &[usize]) -> (String, Vec<Probe>) {
    let b = text.as_bytes();
    let mut starts = Vec::new();
    let mut i = 0;
    while i < b.len() {
        starts.push(i);
        i = line_end(b, i, false) + 1;
    }
    let indent = |at: usize| text[at..].len() - text[at..].trim_start_matches([' ', '\t']).len();
    let mut inserts: Vec<(usize, usize, usize, String)> = ns
        .iter()
        .map(|&n| {
            let (a, e) = ranges[n];
            let mut k = starts.partition_point(|&st| st <= a).saturating_sub(1);
            while k > 0 && text[starts[k - 1] + indent(starts[k - 1])..].starts_with('@') {
                k -= 1;
            }
            let at = starts.get(k).copied().unwrap_or(0);
            let pad = indent(at);
            (at, n, pad, format!("{}__forge_h{n} = ({})\n", &text[at..at + pad], &text[a..e]))
        })
        .collect();
    inserts.sort();
    let (mut out, mut probes, mut last) = (String::new(), Vec::new(), 0);
    for (at, n, pad, line) in inserts {
        out.push_str(&text[last..at]);
        probes.push(Probe { n, name: out.len() + pad, line: out.len()..out.len() + line.len() });
        out.push_str(&line);
        last = at;
    }
    out.push_str(&text[last..]);
    (out, probes)
}

/// The text with the expressions of the ranges `active` takes each bound to a fresh name
/// (`(__forge_t<n> := (<expr>))`).
fn bind(text: &str, ranges: &[(usize, usize)], active: impl Fn(usize) -> bool) -> Overlay {
    overlay(text, ranges, active, |n| (format!("(__forge_t{n} := ("), "))".to_owned()))
}

/// Where the last name of `text[start..end]` starts, when that range is a name or a dotted name used as an
/// expression (`log`, `self.logger`, `pydantic.TypeAdapter`): not a target or a keyword argument (`= …` after it),
/// an annotated name (`: …` after it), nor a name a statement declares (`def`, `class`, `import`, `as`, `for` …
/// before it).
fn last_name(text: &str, start: usize, end: usize) -> Option<usize> {
    let range = text.get(start..end)?;
    let names = range.split('.').collect::<Vec<_>>();
    let is_name = |w: &str| {
        let mut c = w.chars();
        c.next().is_some_and(|f| f.is_alphabetic() || f == '_') && c.all(|ch| ch.is_alphanumeric() || ch == '_')
    };
    if !names.iter().all(|w| is_name(w)) {
        return None;
    }
    let after = text[end..].trim_start_matches([' ', '\t']);
    if (after.starts_with('=') && !after.starts_with("==")) || after.starts_with(':') {
        return None;
    }
    let before = text[..start].trim_end_matches([' ', '\t']);
    let word = before.rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("");
    if ["def", "class", "import", "from", "as", "for", "global", "nonlocal", "lambda"].contains(&word) {
        return None;
    }
    Some(end - names.last().map_or(0, |w| w.len()))
}
