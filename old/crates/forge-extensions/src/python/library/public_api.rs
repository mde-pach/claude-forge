//! Public names of a Python library are not removed without a deprecation (the npm half:
//! `crate::typescript::library`).
//!
//! Python: for each changed module whose base copy has a literal `__all__`, a name that left
//! `__all__` (or whose module was deleted) must still be importable with a warning, read from
//! the syntax tree: a def/class of that name decorated with `@deprecated` or whose body calls
//! `warnings.warn(..., DeprecationWarning | FutureWarning | PendingDeprecationWarning or a
//! subclass)`; an alias wrapped in `deprecated(...)(...)`; or a module `__getattr__` that names
//! it and warns that way. A project function that warns that way counts when the shim calls it
//! or decorates with it. A word in a docstring or a comment does not count.
//!
//! npm: names exported by the package's entry points (package.json exports, main, module,
//! types) in the base are still exported; a name that became an alias of another export carries
//! a `/** @deprecated */` JSDoc comment.

use std::collections::{BTreeSet, HashSet};

use forge_core::Report;
use forge_core::builtin::BuiltinCtx;

use crate::support::pyast::{
    self, N, Root, args, assign, bases, body, decorators, dotted, ident, is_class, is_def, name_of,
    string, strings,
};
use forge_check::scope::GlobList;
use forge_helpers::util::{Change, at, regex_static};

/// `forge_public_api_py`: names that left a module's `__all__` keep a deprecation shim.
pub fn public_api(ctx: &BuiltinCtx, tests: &GlobList) -> Report {
    let ch = Change::new(ctx);
    let mut r = Report::default();
    python(&ch, &ctx.rule, &mut r, tests);
    r
}

const MAJOR: &str =
    "if the removal is intended for a major version, ask the user to accept this change";

// ---------------------------------------------------------------- Python

const CATEGORIES: &[&str] = &[
    "DeprecationWarning",
    "FutureWarning",
    "PendingDeprecationWarning",
];

/// Test files (the role `test-files`) and migrations are no module's API.
fn skip_py(tests: &GlobList, path: &str) -> bool {
    tests.matches(path) || regex_static(r"(^|/)migrations/").is_match(path)
}

/// The literal names of `__all__` (assignments, `+=`, `.extend`, `.append`), or None.
fn dunder_all(tree: &N) -> Option<BTreeSet<String>> {
    let mut names: Vec<String> = vec![];
    let mut seen = false;
    for st in body(tree) {
        if let Some(a) = assign(&st) {
            if a.targets
                .iter()
                .any(|t| ident(t).as_deref() == Some("__all__"))
            {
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
            let attr = f.field("attribute").map(|x| x.text().into_owned());
            match attr.as_deref() {
                Some("append") => names.extend(string(arg)),
                Some("extend") => names.extend(strings(arg).unwrap_or_default()),
                _ => {}
            }
        }
    }
    seen.then(|| names.into_iter().collect())
}

fn last_of(n: &N) -> String {
    dotted(n)
        .map(|d| d.rsplit('.').next().unwrap_or_default().to_owned())
        .unwrap_or_default()
}

/// What warns in the project: deprecation warning classes, functions that warn.
struct Index {
    categories: HashSet<String>,
    warners: HashSet<String>,
}

impl Index {
    fn new(trees: &[Root]) -> Self {
        let mut ix = Index {
            categories: CATEGORIES.iter().map(|s| (*s).to_owned()).collect(),
            warners: HashSet::new(),
        };
        let all: Vec<N> = trees
            .iter()
            .flat_map(|t| t.root().dfs().collect::<Vec<_>>())
            .collect();
        let classes: Vec<&N> = all.iter().filter(|n| is_class(n)).collect();
        let defs: Vec<&N> = all.iter().filter(|n| is_def(n)).collect();
        loop {
            let mut changed = false;
            for c in &classes {
                let name = name_of(c);
                if !ix.categories.contains(&name)
                    && bases(c).iter().any(|b| ix.categories.contains(&last_of(b)))
                {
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

    fn category(&self, node: &N, func: Option<&N>) -> bool {
        if self.categories.contains(&last_of(node)) {
            return true;
        }
        // a parameter of the enclosing function whose default is a deprecation category
        if let (Some(func), Some(id)) = (func, ident(node))
            && let Some(params) = func.field("parameters")
        {
            for p in params.children() {
                if matches!(&*p.kind(), "default_parameter" | "typed_default_parameter")
                    && p.field("name").map(|n| n.text().into_owned()).as_deref() == Some(&id)
                    && p.field("value")
                        .is_some_and(|d| self.categories.contains(&last_of(&d)))
                {
                    return true;
                }
            }
        }
        false
    }

    fn is_deprecated_decorator(&self, node: &N) -> bool {
        let target = if node.kind() == "call" {
            node.field("function")
        } else {
            Some(node.clone())
        };
        let name = target.and_then(|t| dotted(&t)).unwrap_or_default();
        if matches!(
            name.as_str(),
            "deprecated"
                | "typing_extensions.deprecated"
                | "warnings.deprecated"
                | "deprecation.deprecated"
        ) {
            return true;
        }
        self.warners
            .contains(name.rsplit('.').next().unwrap_or_default())
    }

    fn warn_call(&self, node: &N, func: Option<&N>) -> bool {
        if node.kind() != "call" {
            return false;
        }
        let Some(f) = node.field("function") else {
            return false;
        };
        let name = dotted(&f).unwrap_or_default();
        if matches!(
            name.as_str(),
            "warnings.warn" | "warn" | "warnings.warn_explicit" | "warn_explicit"
        ) {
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
                && msg
                    .field("function")
                    .is_some_and(|mf| self.category(&mf, func))
            {
                return true;
            }
            return cat.is_some_and(|c| self.category(&c, func));
        }
        if self
            .warners
            .contains(name.rsplit('.').next().unwrap_or_default())
        {
            return true;
        }
        // deprecated("...")(target): an alias wrapped by the decorator
        f.kind() == "call" && self.is_deprecated_decorator(&f)
    }

    /// The node (a def, a class, an expression) warns with a deprecation category.
    fn warns(&self, node: &N) -> bool {
        let func = is_def(node).then_some(node);
        if (is_def(node) || is_class(node))
            && decorators(node)
                .iter()
                .any(|d| self.is_deprecated_decorator(d))
        {
            return true;
        }
        if is_class(node) {
            // a class warns when it is created or subclassed
            const HOOKS: &[&str] = &["__init__", "__new__", "__init_subclass__", "__post_init__"];
            return body(node)
                .iter()
                .any(|m| is_def(m) && HOOKS.contains(&name_of(m).as_str()) && self.warns(m));
        }
        let start = node.node_id();
        for sub in node.dfs() {
            if !sub.is_named() {
                continue;
            }
            let inner = if is_def(&sub) { Some(&sub) } else { func };
            if (is_def(&sub) || is_class(&sub))
                && sub.node_id() != start
                && decorators(&sub)
                    .iter()
                    .any(|d| self.is_deprecated_decorator(d))
            {
                return true;
            }
            if self.warn_call(&sub, inner) {
                return true;
            }
        }
        false
    }
}

fn names_string(node: &N, name: &str) -> bool {
    node.dfs()
        .any(|n| n.kind() == "string" && string(&n).as_deref() == Some(name))
}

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
    for st in &top {
        if is_def(st) && !pyast::is_async(st) && name_of(st) == "__getattr__" && ix.warns(st) {
            // the name is in __getattr__ itself, or in a module-level table it reads
            if names_string(st, name) {
                return true;
            }
            let read: HashSet<String> = st.dfs().filter_map(|n| ident(&n)).collect();
            for other in &top {
                if let Some(a) = assign(other)
                    && !a.aug
                    && a.targets
                        .iter()
                        .any(|t| ident(t).is_some_and(|i| read.contains(&i)))
                    && a.value.as_ref().is_some_and(|v| names_string(v, name))
                {
                    return true;
                }
            }
        }
    }
    false
}

fn python(ch: &Change, rule: &str, r: &mut Report, tests: &GlobList) {
    let mut index: Option<Index> = None;
    let mut project: Option<Vec<Root>> = None;
    for path in ch.changed {
        if !path.ends_with(".py") || skip_py(tests, path) || !ch.in_base(path) {
            continue;
        }
        let Some(base_tree) = ch.base_copy(path).and_then(|t| pyast::parse(&t)) else {
            continue;
        };
        let Some(base_all) = dunder_all(&base_tree.root()).filter(|a| !a.is_empty()) else {
            continue;
        };
        let Some(text) = ch.now(path) else {
            let gone: Vec<&str> = base_all
                .iter()
                .filter(|n| !n.starts_with('_'))
                .map(String::as_str)
                .collect();
            if !gone.is_empty() {
                r.findings.push(at(rule, path, 0, format!(
                    "the module was deleted, with public names {} in its __all__: keep it, re-exporting them with a DeprecationWarning; {MAJOR}",
                    gone.join(", ")
                )));
            }
            continue;
        };
        let Some(tree) = pyast::parse(&text) else {
            continue;
        };
        let Some(now_all) = dunder_all(&tree.root()) else {
            continue;
        };
        for name in base_all.difference(&now_all) {
            let ix = index.get_or_insert_with(|| {
                let trees = project.get_or_insert_with(|| {
                    ch.ls_files(&["*.py"])
                        .unwrap_or_default()
                        .iter()
                        .take(5000)
                        .filter_map(|p| pyast::parse(&ch.now(p)?))
                        .collect()
                });
                Index::new(trees)
            });
            if !shimmed(ix, &tree.root(), name) {
                r.findings.push(at(rule, path, 0, format!(
                    "{name} left __all__ without a deprecation: keep it importable with warnings.warn(..., DeprecationWarning, stacklevel=2) (a module __getattr__, or @typing_extensions.deprecated on a wrapper); {MAJOR}"
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_a_module() {
        let t =
            pyast::parse("__all__ = ['a', 'b']\n__all__ += ['c']\n__all__.append('d')\n").unwrap();
        let a = dunder_all(&t.root()).unwrap();
        assert_eq!(a.into_iter().collect::<Vec<_>>(), ["a", "b", "c", "d"]);
        let t = pyast::parse("__all__ = [x for x in y]\n").unwrap();
        assert!(dunder_all(&t.root()).is_none());
    }

    #[test]
    fn shims() {
        let src = "import warnings\n__all__ = ['new']\ndef new(): pass\ndef old():\n    warnings.warn('x', DeprecationWarning, stacklevel=2)\n    return new()\n";
        let t = pyast::parse(src).unwrap();
        let ix = Index::new(std::slice::from_ref(&t));
        assert!(shimmed(&ix, &t.root(), "old"));
        let src = "__all__ = ['new']\ndef old():\n    \"\"\"deprecated, DeprecationWarning\"\"\"\n";
        let t = pyast::parse(src).unwrap();
        let ix = Index::new(std::slice::from_ref(&t));
        assert!(!shimmed(&ix, &t.root(), "old"));
    }
}
