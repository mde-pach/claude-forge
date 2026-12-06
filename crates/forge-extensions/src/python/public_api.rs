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
use forge_sdk::files::FileView;
use forge_sdk::{Registry, kind};

use crate::support::pyast::{
    self, N, Root, args, assign, bases, body, decorators, dotted, ident, is_class, is_def, name_of, string, strings,
};
use crate::support::walk::walk;
use crate::support::{Answer, Call, ExtError, regex, respond};

/// The role of test files: no module's API.
const TEST_FILES: &str = "test-files";

/// What the person may do about a removal.
const MAJOR: &str = "if the removal is intended for a major version, ask the user to accept this change";

/// The standard deprecation warning classes.
const CATEGORIES: &[&str] = &["DeprecationWarning", "FutureWarning", "PendingDeprecationWarning"];

/// Registers `public-api-py`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("public-api-py", |req, ports| respond(req, ports, check));
}

fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    let (Some(change), Some(base)) = (call.change(), call.base()) else {
        return Ok(ActionResponse::ran(found, Attribution::SelfAttributed));
    };
    let tests = call.role(TEST_FILES)?;
    let mut index: Option<Index> = None;
    for path in &change.changed {
        if !path.ends_with(".py") || tests.contains(path) || regex!(r"(^|/)migrations/").is_match(path) {
            continue;
        }
        let Some(base_tree) = base.read_text(path)?.and_then(|t| pyast::parse(&t)) else {
            continue;
        };
        let Some(base_all) = dunder_all(&base_tree.root()).filter(|a| !a.is_empty()) else {
            continue;
        };
        let Some(text) = call.read(path)? else {
            found.extend(deleted(call, path, &base_all));
            continue;
        };
        let Some(tree) = pyast::parse(&text) else {
            continue;
        };
        let Some(now_all) = dunder_all(&tree.root()) else {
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
    for p in python_files(call.unit())? {
        if let Some(t) = call.read(&p)?.and_then(|t| pyast::parse(&t)) {
            trees.push(t);
        }
    }
    Ok(trees)
}

/// The literal names of `__all__` (assignments, `+=`, `.extend`, `.append`), or `None`.
fn dunder_all(tree: &N) -> Option<BTreeSet<String>> {
    let mut names: Vec<String> = Vec::new();
    let mut seen = false;
    for st in body(tree) {
        if let Some(a) = assign(&st) {
            if a.targets.iter().any(|t| ident(t).as_deref() == Some("__all__")) {
                let vals = strings(a.value.as_ref()?)?;
                if !a.aug {
                    names.clear();
                }
                names.extend(vals);
                seen = true;
            }
        } else if st.kind() == "call"
            && let Some(f) = st.field("function")
            && f.kind() == "attribute"
            && f.field("object").and_then(|o| ident(&o)).as_deref() == Some("__all__")
        {
            let a = args(&st).pos;
            let Some(arg) = a.first() else { continue };
            match f.field("attribute").map(|x| x.text().into_owned()).as_deref() {
                Some("append") => names.extend(string(arg)),
                Some("extend") => names.extend(strings(arg).unwrap_or_default()),
                _ => {}
            }
        }
    }
    seen.then(|| names.into_iter().collect())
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
        loop {
            let mut changed = false;
            for c in &classes {
                let name = name_of(c);
                if !ix.categories.contains(&name) && bases(c).iter().any(|b| ix.categories.contains(&last_of(b))) {
                    ix.categories.insert(name);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        loop {
            let mut changed = false;
            for d in &defs {
                let name = name_of(d);
                if !ix.warners.contains(&name) && ix.warns(d) {
                    ix.warners.insert(name);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        ix
    }

    /// Whether `node` names a deprecation category, or a parameter of `func` whose default is one.
    fn category(&self, node: &N, func: Option<&N>) -> bool {
        if self.categories.contains(&last_of(node)) {
            return true;
        }
        let (Some(func), Some(id)) = (func, ident(node)) else {
            return false;
        };
        let Some(params) = func.field("parameters") else {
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
        if node.kind() != "call" {
            return false;
        }
        let Some(f) = node.field("function") else {
            return false;
        };
        let name = dotted(&f).unwrap_or_default();
        if matches!(name.as_str(), "warnings.warn" | "warn" | "warnings.warn_explicit" | "warn_explicit") {
            let a = args(node);
            let mut cat = a.pos.get(1).cloned();
            for (k, v) in &a.kw {
                if k == "category" {
                    cat = Some(v.clone());
                }
            }
            // warn(DeprecationWarning("...")): the category is the message's class
            if cat.is_none()
                && let Some(msg) = a.pos.first()
                && msg.kind() == "call"
                && msg.field("function").is_some_and(|mf| self.category(&mf, func))
            {
                return true;
            }
            return cat.is_some_and(|c| self.category(&c, func));
        }
        if self.warners.contains(name.rsplit('.').next().unwrap_or_default()) {
            return true;
        }
        // deprecated("...")(target): an alias wrapped by the decorator
        f.kind() == "call" && self.is_deprecated_decorator(&f)
    }

    /// Whether the node (a def, a class, an expression) warns with a deprecation category.
    fn warns(&self, node: &N) -> bool {
        /// The hooks that run when a class is created or subclassed.
        const HOOKS: &[&str] = &["__init__", "__new__", "__init_subclass__", "__post_init__"];
        let func = is_def(node).then_some(node);
        if (is_def(node) || is_class(node)) && decorators(node).iter().any(|d| self.is_deprecated_decorator(d)) {
            return true;
        }
        if is_class(node) {
            return body(node).iter().any(|m| is_def(m) && HOOKS.contains(&name_of(m).as_str()) && self.warns(m));
        }
        let start = node.node_id();
        node.dfs().filter(|sub| sub.is_named()).any(|sub| {
            let inner = if is_def(&sub) { Some(&sub) } else { func };
            ((is_def(&sub) || is_class(&sub))
                && sub.node_id() != start
                && decorators(&sub).iter().any(|d| self.is_deprecated_decorator(d)))
                || self.warn_call(&sub, inner)
        })
    }
}

/// Whether a string constant below `node` is `name`.
fn names_string(node: &N, name: &str) -> bool {
    node.dfs().any(|n| n.kind() == "string" && string(&n).as_deref() == Some(name))
}

/// Whether the module keeps `name` importable with a deprecation warning.
fn shimmed(ix: &Index, tree: &N, name: &str) -> bool {
    let top = body(tree);
    for st in &top {
        if (is_def(st) || is_class(st)) && name_of(st) == name && ix.warns(st) {
            return true;
        }
        if let Some(a) = assign(st)
            && !a.aug
            && a.targets.iter().any(|t| ident(t).as_deref() == Some(name))
            && let Some(v) = &a.value
            && ix.warns(v)
        {
            return true;
        }
    }
    top.iter().filter(|st| is_def(st) && !pyast::is_async(st) && name_of(st) == "__getattr__" && ix.warns(st)).any(
        |st| {
            // the name is in __getattr__ itself, or in a module-level table it reads
            if names_string(st, name) {
                return true;
            }
            let read: HashSet<String> = st.dfs().filter_map(|n| ident(&n)).collect();
            top.iter().any(|other| {
                assign(other).is_some_and(|a| {
                    !a.aug
                        && a.targets.iter().any(|t| ident(t).is_some_and(|i| read.contains(&i)))
                        && a.value.as_ref().is_some_and(|v| names_string(v, name))
                })
            })
        },
    )
}

/// The unit's Python files, by path (the project's own: [`walk`]).
pub(super) fn python_files(unit: &FileView) -> Result<Vec<String>, ExtError> {
    walk(unit, &[], |p| p.ends_with(".py"))
}
