//! `public-api-py` (pack `python/library`): names that leave a module's `__all__` keep working with a deprecation.
//!
//! For each changed module whose base copy has a literal `__all__`, a name that left it (or whose module was
//! deleted) must still be importable with a warning, read from the syntax tree: a def or class of that name
//! decorated with `@deprecated` or whose body calls `warnings.warn(..., DeprecationWarning | FutureWarning |
//! PendingDeprecationWarning or a subclass)`; an alias wrapped in `deprecated(...)(...)`; or a module `__getattr__`
//! that names it and warns that way. A project function that warns that way counts when the shim calls it or
//! decorates with it. A word in a docstring or a comment does not count. The code compares with the base itself.

use std::collections::{BTreeSet, HashSet};

use forge_sdk::action::{ActionResponse, Attribution, Candidate};

use crate::support::pyast::{
    self, N, Root, args, assign, bases, body, decorators, dotted, ident, is_class, is_def, name_of, string, strings,
};
use crate::support::{Answer, Call, ExtError, regex};

/// The role of test files: no module's API.
const TEST_FILES: &str = "test-files";

/// What the person may do about a removal.
const MAJOR: &str = "if the removal is intended for a major version, ask the user to accept this change";

/// The standard deprecation warning classes.
const CATEGORIES: &[&str] = &["DeprecationWarning", "FutureWarning", "PendingDeprecationWarning"];

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    let (Some(change), Some(base)) = (call.change(), call.base()) else {
        return Ok(ActionResponse::ran(found, Attribution::SelfAttributed));
    };
    let tests = call.role(TEST_FILES)?;
    let mut index: Option<Index> = None;
    let modules = change.changed.iter().filter(|p| p.ends_with(".py") && !tests.contains(*p));
    for path in modules.filter(|p| !regex!(r"(^|/)migrations/").is_match(p)) {
        let Some((_, base_all)) = base.read_text(path)?.as_deref().and_then(with_all).filter(|(_, a)| !a.is_empty())
        else {
            continue;
        };
        let Some(text) = call.read(path)? else {
            found.extend(deleted(call, path, &base_all));
            continue;
        };
        let Some((tree, now_all)) = with_all(&text) else {
            continue;
        };
        for name in base_all.difference(&now_all) {
            let ix = match &index {
                Some(ix) => ix,
                None => index.insert(Index::new(&project_trees(call)?)),
            };
            if !shimmed(ix, &tree.root(), name) {
                found.push(call.at_file(
                    path,
                    format!(
                        "{name} left __all__ without a deprecation: keep it importable with warnings.warn(..., DeprecationWarning, stacklevel=2) (a module __getattr__, or @typing_extensions.deprecated on a wrapper); {MAJOR}"
                    ),
                ));
            }
        }
    }
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}

/// The finding of a deleted module whose `__all__` had public names.
fn deleted(call: &Call<'_>, path: &str, base_all: &BTreeSet<String>) -> Option<Candidate> {
    let gone: Vec<&str> = base_all.iter().filter(|n| !n.starts_with('_')).map(String::as_str).collect();
    (!gone.is_empty()).then(|| {
        call.at_file(
            path,
            format!(
                "the module was deleted, with public names {} in its __all__: keep it, re-exporting them with a DeprecationWarning; {MAJOR}",
                gone.join(", ")
            ),
        )
    })
}

/// The unit's Python files, parsed.
fn project_trees(call: &Call<'_>) -> Result<Vec<Root>, ExtError> {
    let mut trees = Vec::new();
    for p in python_files(call) {
        if let Some(t) = call.read(&p)?.and_then(|t| pyast::parse(&t)) {
            trees.push(t);
        }
    }
    Ok(trees)
}

/// A module's tree and the names of its `__all__`, when it parses and has one.
fn with_all(text: &str) -> Option<(Root, BTreeSet<String>)> {
    let tree = pyast::parse(text)?;
    let all = dunder_all(&tree.root())?;
    Some((tree, all))
}

/// The literal names of `__all__` (assignments, `+=`, `.extend`, `.append`), or `None`.
fn dunder_all(tree: &N) -> Option<BTreeSet<String>> {
    let mut names: Vec<String> = Vec::new();
    let mut seen = false;
    for st in body(tree) {
        let Some(a) = assign(&st).filter(|a| a.targets.iter().any(|t| ident(t).as_deref() == Some("__all__"))) else {
            names.extend(all_call(&st));
            continue;
        };
        let vals = strings(a.value.as_ref()?)?;
        if !a.aug {
            names.clear();
        }
        names.extend(vals);
        seen = true;
    }
    seen.then(|| names.into_iter().collect())
}

/// The literal names a statement `__all__.append(...)` or `__all__.extend(...)` adds.
fn all_call(st: &N) -> Vec<String> {
    let on_all =
        |f: &N| f.kind() == "attribute" && f.field("object").and_then(|o| ident(&o)).as_deref() == Some("__all__");
    let Some(f) = st.field("function").filter(|f| st.kind() == "call" && on_all(f)) else {
        return Vec::new();
    };
    let Some(arg) = args(st).pos.into_iter().next() else {
        return Vec::new();
    };
    match f.field("attribute").map(|x| x.text().into_owned()).as_deref() {
        Some("append") => string(&arg).into_iter().collect(),
        Some("extend") => strings(&arg).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The last segment of a dotted name (`""` for anything else).
fn last_of(n: &N) -> String {
    dotted(n).map(|d| d.rsplit('.').next().unwrap_or_default().to_owned()).unwrap_or_default()
}

/// What warns in the project: deprecation warning classes, functions that warn.
struct Index {
    categories: HashSet<String>,
    warners: HashSet<String>,
}

impl Index {
    fn new(trees: &[Root]) -> Index {
        let mut ix =
            Index { categories: CATEGORIES.iter().map(|s| (*s).to_owned()).collect(), warners: HashSet::new() };
        let all: Vec<N> = trees.iter().flat_map(|t| t.root().dfs().collect::<Vec<_>>()).collect();
        let classes: Vec<&N> = all.iter().filter(|n| is_class(n)).collect();
        let defs: Vec<&N> = all.iter().filter(|n| is_def(n)).collect();
        let new_category = |ix: &Index, c: &N| {
            !ix.categories.contains(&name_of(c)) && bases(c).iter().any(|b| ix.categories.contains(&last_of(b)))
        };
        while let Some(c) = classes.iter().find(|c| new_category(&ix, c)) {
            ix.categories.insert(name_of(c));
        }
        while let Some(d) = defs.iter().find(|d| !ix.warners.contains(&name_of(d)) && ix.warns(d)) {
            ix.warners.insert(name_of(d));
        }
        ix
    }

    /// Whether `node` names a deprecation category, or a parameter of `func` whose default is one.
    fn category(&self, node: &N, func: Option<&N>) -> bool {
        if self.categories.contains(&last_of(node)) {
            return true;
        }
        let (Some(params), Some(id)) = (func.and_then(|f| f.field("parameters")), ident(node)) else {
            return false;
        };
        params.children().any(|p| {
            matches!(&*p.kind(), "default_parameter" | "typed_default_parameter")
                && p.field("name").map(|n| n.text().into_owned()).as_deref() == Some(&id)
                && p.field("value").is_some_and(|d| self.categories.contains(&last_of(&d)))
        })
    }

    fn is_deprecated_decorator(&self, node: &N) -> bool {
        let target = if node.kind() == "call" { node.field("function") } else { Some(node.clone()) };
        let name = target.and_then(|t| dotted(&t)).unwrap_or_default();
        matches!(
            name.as_str(),
            "deprecated" | "typing_extensions.deprecated" | "warnings.deprecated" | "deprecation.deprecated"
        ) || self.warners.contains(name.rsplit('.').next().unwrap_or_default())
    }

    fn warn_call(&self, node: &N, func: Option<&N>) -> bool {
        let Some(f) = node.field("function").filter(|_| node.kind() == "call") else {
            return false;
        };
        let name = dotted(&f).unwrap_or_default();
        if matches!(name.as_str(), "warnings.warn" | "warn" | "warnings.warn_explicit" | "warn_explicit") {
            return self.warns_deprecation(node, func);
        }
        // deprecated("...")(target): an alias wrapped by the decorator
        self.warners.contains(name.rsplit('.').next().unwrap_or_default())
            || (f.kind() == "call" && self.is_deprecated_decorator(&f))
    }

    /// Whether a `warn(...)` call's category (its second argument or `category=`) is a deprecation.
    fn warns_deprecation(&self, node: &N, func: Option<&N>) -> bool {
        let a = args(node);
        let category = a.kw.iter().rev().find(|(k, _)| k == "category").map(|(_, v)| v).or(a.pos.get(1));
        match category {
            Some(c) => self.category(c, func),
            // warn(DeprecationWarning("...")): the category is the message's class
            None => a
                .pos
                .first()
                .filter(|m| m.kind() == "call")
                .and_then(|m| m.field("function"))
                .is_some_and(|mf| self.category(&mf, func)),
        }
    }

    /// Whether the node (a def, a class, an expression) warns with a deprecation category.
    fn warns(&self, node: &N) -> bool {
        /// The hooks that run when a class is created or subclassed.
        const HOOKS: &[&str] = &["__init__", "__new__", "__init_subclass__", "__post_init__"];
        let func = is_def(node).then_some(node);
        if self.decorated(node) {
            return true;
        }
        if is_class(node) {
            return body(node).iter().any(|m| is_def(m) && HOOKS.contains(&name_of(m).as_str()) && self.warns(m));
        }
        let start = node.node_id();
        node.dfs().filter(|sub| sub.is_named()).any(|sub| {
            let inner = if is_def(&sub) { Some(&sub) } else { func };
            (sub.node_id() != start && self.decorated(&sub)) || self.warn_call(&sub, inner)
        })
    }

    /// Whether a def or class is decorated with a deprecation.
    fn decorated(&self, node: &N) -> bool {
        (is_def(node) || is_class(node)) && decorators(node).iter().any(|d| self.is_deprecated_decorator(d))
    }
}

/// Whether a string constant below `node` is `name`.
fn names_string(node: &N, name: &str) -> bool {
    node.dfs().any(|n| n.kind() == "string" && string(&n).as_deref() == Some(name))
}

/// Whether the module keeps `name` importable with a deprecation warning.
fn shimmed(ix: &Index, tree: &N, name: &str) -> bool {
    let top = body(tree);
    let defined = |st: &N| (is_def(st) || is_class(st)) && name_of(st) == name && ix.warns(st);
    let aliased = |st: &N| assigned(st, |t| t == name).is_some_and(|v| ix.warns(&v));
    if top.iter().any(|st| defined(st) || aliased(st)) {
        return true;
    }
    let getattr = |st: &&N| is_def(st) && !pyast::is_async(st) && name_of(st) == "__getattr__" && ix.warns(st);
    top.iter().filter(getattr).any(|st| {
        // the name is in __getattr__ itself, or in a module-level table it reads
        let read: HashSet<String> = st.dfs().filter_map(|n| ident(&n)).collect();
        names_string(st, name)
            || top.iter().any(|other| assigned(other, |t| read.contains(t)).is_some_and(|v| names_string(&v, name)))
    })
}

/// The value of a plain assignment (not `+=`) to a name `target` accepts.
fn assigned<'r>(st: &N<'r>, target: impl Fn(&str) -> bool) -> Option<N<'r>> {
    let a = assign(st).filter(|a| !a.aug && a.targets.iter().any(|t| ident(t).is_some_and(|i| target(&i))))?;
    a.value
}

/// The unit's Python files, by path.
pub(super) fn python_files(call: &Call<'_>) -> Vec<String> {
    call.listed_where(&[], |p| p.ends_with(".py"))
}
