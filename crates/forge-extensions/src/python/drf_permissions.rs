//! `drf-permissions` (pack `python/django/drf`): Django REST framework views declare who may call them.
//!
//! The default is read from the settings module Django runs with: the `DJANGO_SETTINGS_MODULE` that `manage.py`,
//! `wsgi.py` or `asgi.py` sets (star imports followed), else a `settings.py` or `settings/` package outside tests.
//! When it does not set `REST_FRAMEWORK["DEFAULT_PERMISSION_CLASSES"]` to a non-empty list without `AllowAny`
//! (DRF's default is `AllowAny`), each class that inherits a DRF `APIView`, generic view or viewset (directly or
//! through the project's own classes) must get a non-empty `permission_classes` (or `get_permissions`) from itself
//! or a project ancestor, and each `@api_view` function must have `@permission_classes`.

use std::collections::{HashMap, HashSet, VecDeque};

use forge_sdk::action::{ActionResponse, Attribution, Location, Nowhere};
use forge_sdk::{Registry, kind};

use super::public_api::python_files;
use crate::support::pyast::{
    self, N, Root, args, assign, bases, body, decorators, elements, ident, is_class, is_def, last_name, name_of,
    string, walk,
};
use crate::support::text::{dir_of, line_no};
use crate::support::{Answer, Call, candidate, regex, respond};

/// The role of test files: no views of the project's.
const TEST_FILES: &str = "test-files";

/// What the agent reads after the views that let anyone call them.
const HINT: &str = "Set permission_classes on the view (IsAuthenticated, or the project's permission), or a restrictive REST_FRAMEWORK DEFAULT_PERMISSION_CLASSES in settings; a public endpoint is the user's call";

/// Registers `drf-permissions`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("drf-permissions", |req, ports| respond(req, ports, check));
}

fn check(call: &Call<'_>) -> Answer {
    let tests = call.role(TEST_FILES)?;
    let is_test = |p: &str| tests.iter().any(|t| t == p) || regex!(r"(^|/)migrations/").is_match(p);
    let paths: Vec<&String> = call.files().iter().filter(|p| p.ends_with(".py") && !is_test(p)).collect();
    let mut found = Vec::new();
    if paths.is_empty() {
        return Ok(ActionResponse::ran(found, Attribution::ByFile));
    }
    let files = python_files(call.unit())?;
    let mut trees: HashMap<String, Root> = HashMap::new();
    for f in &files {
        if let Some(t) = call.read(f)?.and_then(|t| pyast::parse(&t)) {
            trees.insert(f.clone(), t);
        }
    }
    let parsed = Parsed { trees, is_test: &is_test };
    if default_is_restricted(&parsed, &files) {
        return Ok(ActionResponse::ran(found, Attribution::ByFile));
    }
    let classes = Classes::new(&parsed, &files);
    for p in paths {
        let Some(tree) = call.read(p)?.and_then(|t| pyast::parse(&t)) else {
            continue;
        };
        for node in walk(&tree.root()) {
            let line = line_no(pyast::line(&node).saturating_sub(1));
            if is_class(&node) {
                let r = classes.resolve(&node, &mut HashSet::new());
                if r.view == View::Drf && r.declared == Declared::No {
                    found.push(call.at_line(p, line, format!("{} gets no non-empty permission_classes, and the settings Django runs with set no DEFAULT_PERMISSION_CLASSES other than AllowAny, so DRF lets anyone call it", name_of(&node))));
                }
            } else if is_def(&node) {
                let decos: Vec<String> = decorators(&node).iter().map(last_name).collect();
                if decos.iter().any(|d| d == "api_view") && !decos.iter().any(|d| d == "permission_classes") {
                    found.push(call.at_line(p, line, format!("{} (@api_view) has no @permission_classes, and the settings Django runs with set no DEFAULT_PERMISSION_CLASSES other than AllowAny, so DRF lets anyone call it", name_of(&node))));
                }
            }
        }
    }
    if !found.is_empty() {
        found.push(candidate(Location::Nowhere(Nowhere::Nowhere), HINT, call.severity()));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The project's Python files, parsed once.
struct Parsed<'t> {
    trees: HashMap<String, Root>,
    is_test: &'t dyn Fn(&str) -> bool,
}

impl Parsed<'_> {
    fn get(&self, p: &str) -> Option<N<'_>> {
        self.trees.get(p).map(|t| t.root())
    }
}

/// Paths of the settings modules Django runs with.
fn settings_modules(parsed: &Parsed<'_>, files: &[String]) -> Vec<String> {
    let set: HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut found: Vec<String> = Vec::new();
    for path in files {
        if !regex!(r"(^|/)(manage|wsgi|asgi)\.py$").is_match(path) {
            continue;
        }
        let Some(tree) = parsed.get(path) else {
            continue;
        };
        let root = dir_of(path);
        for node in walk(&tree) {
            if node.kind() != "call" {
                continue;
            }
            let a = args(&node).pos;
            let (Some(key), Some(value)) = (a.first().and_then(string), a.get(1).and_then(string)) else {
                continue;
            };
            if key != "DJANGO_SETTINGS_MODULE" {
                continue;
            }
            let module = value.replace('.', "/");
            let root_src = if root.is_empty() { "src".to_owned() } else { format!("{root}/src") };
            let mut bases_: Vec<String> = Vec::new();
            for b in [root.to_owned(), String::new(), "src".to_owned(), root_src] {
                if !bases_.contains(&b) {
                    bases_.push(b);
                }
            }
            for base in bases_ {
                let prefix = if base.is_empty() { String::new() } else { format!("{base}/") };
                for cand in [format!("{prefix}{module}.py"), format!("{prefix}{module}/__init__.py")] {
                    if set.contains(cand.as_str()) && !found.contains(&cand) {
                        found.push(cand);
                    }
                }
            }
        }
    }
    if found.is_empty() {
        found = files
            .iter()
            .filter(|p| regex!(r"(^|/)settings(\.py$|/)").is_match(p) && !(parsed.is_test)(p))
            .cloned()
            .collect();
        found.sort();
    }
    found
}

/// The modules a settings module imports with `*`, as paths.
fn star_imports(path: &str, tree: &N, files: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let pkg = dir_of(path);
    for st in body(tree) {
        if st.kind() != "import_from_statement" || !st.children().any(|c| c.kind() == "wildcard_import") {
            continue;
        }
        let Some(m) = st.field("module_name") else {
            continue;
        };
        let cands: Vec<String> = if m.kind() == "relative_import" {
            let prefix = m
                .children()
                .find(|c| c.kind() == "import_prefix")
                .map_or(0, |p| p.text().chars().filter(|c| *c == '.').count());
            let module = m
                .children()
                .find(|c| c.kind() == "dotted_name")
                .map(|d| d.text().replace('.', "/"))
                .unwrap_or_default();
            let mut base = pkg;
            for _ in 0..prefix.saturating_sub(1) {
                base = dir_of(base);
            }
            let full = if base.is_empty() { module } else { format!("{base}/{module}") };
            vec![format!("{full}.py"), format!("{full}/__init__.py")]
        } else {
            let module = m.text().replace('.', "/");
            files
                .iter()
                .filter(|c| c.ends_with(&format!("{module}.py")) || c.ends_with(&format!("{module}/__init__.py")))
                .cloned()
                .collect()
        };
        out.extend(cands.into_iter().filter(|c| files.contains(c)));
    }
    out
}

/// Whether the settings Django runs with set `DEFAULT_PERMISSION_CLASSES` to something other than `AllowAny`.
fn default_is_restricted(parsed: &Parsed<'_>, files: &[String]) -> bool {
    let mut todo: VecDeque<String> = settings_modules(parsed, files).into();
    let mut seen = HashSet::new();
    while let Some(path) = todo.pop_front() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(tree) = parsed.get(&path) else {
            continue;
        };
        let mut value: Option<N> = None;
        for node in walk(&tree) {
            if node.kind() == "dictionary" {
                for pair in node.children().filter(|c| c.kind() == "pair") {
                    if pair.field("key").and_then(|k| string(&k)).as_deref() == Some("DEFAULT_PERMISSION_CLASSES") {
                        value = pair.field("value");
                    }
                }
            }
            if let Some(a) = assign(&node)
                && !a.aug
                && let Some(t) = a.targets.first()
                && t.kind() == "subscript"
                && t.field("subscript").and_then(|s| string(&s)).as_deref() == Some("DEFAULT_PERMISSION_CLASSES")
                && let Some(v) = a.value
            {
                value = Some(v);
            }
        }
        if let Some(v) = value {
            return restricted(&v);
        }
        todo.extend(star_imports(&path, &tree, files));
    }
    false
}

/// Whether a `DEFAULT_PERMISSION_CLASSES` value restricts: a non-empty list without `AllowAny`; a computed value is
/// the project's to judge.
fn restricted(v: &N) -> bool {
    if matches!(&*v.kind(), "list" | "tuple")
        && let Some(elts) = elements(v)
    {
        let names: Vec<String> = elts.iter().filter_map(string).collect();
        if names.len() != elts.len() {
            return true;
        }
        return !names.is_empty() && !names.iter().any(|n| n.ends_with("AllowAny"));
    }
    true
}

/// Whether a class is a DRF view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// It inherits a DRF view, directly or through the project's classes.
    Drf,
    /// It does not.
    Other,
}

/// Whether a class gets permissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Declared {
    /// A non-empty `permission_classes` or a `get_permissions`, its own or a project ancestor's.
    Yes,
    /// None.
    No,
}

/// What a class resolves to.
#[derive(Debug, Clone, Copy)]
struct Resolved {
    view: View,
    declared: Declared,
}

/// What the class itself says of its permissions: `Some(Yes)` for a non-empty `permission_classes` or a
/// `get_permissions`, `Some(No)` for an empty one, `None` for neither.
fn declares(cls: &N) -> Option<Declared> {
    for st in body(cls) {
        if let Some(a) = assign(&st)
            && !a.aug
            && a.targets.iter().any(|t| ident(t).as_deref() == Some("permission_classes"))
        {
            let empty = a
                .value
                .as_ref()
                .is_some_and(|v| matches!(&*v.kind(), "list" | "tuple") && elements(v).is_some_and(|e| e.is_empty()));
            return Some(if empty { Declared::No } else { Declared::Yes });
        }
        if is_def(&st) && name_of(&st) == "get_permissions" {
            return Some(Declared::Yes);
        }
    }
    None
}

/// The project's classes by name, to follow inheritance through its own bases.
struct Classes<'p> {
    by_name: HashMap<String, Vec<N<'p>>>,
}

impl<'p> Classes<'p> {
    fn new(parsed: &'p Parsed<'_>, files: &[String]) -> Classes<'p> {
        let mut by_name: HashMap<String, Vec<N<'p>>> = HashMap::new();
        for path in files {
            if (parsed.is_test)(path) {
                continue;
            }
            let Some(tree) = parsed.get(path) else {
                continue;
            };
            for node in walk(&tree) {
                if is_class(&node) {
                    by_name.entry(name_of(&node)).or_default().push(node);
                }
            }
        }
        Classes { by_name }
    }

    /// Whether the class is a DRF view and gets permissions, following the project's bases.
    fn resolve(&self, cls: &N, seen: &mut HashSet<(usize, usize)>) -> Resolved {
        let id = (std::ptr::from_ref(cls.get_doc()).addr(), cls.node_id());
        let mut r = Resolved { view: View::Other, declared: Declared::No };
        if !seen.insert(id) {
            return r;
        }
        let own = declares(cls);
        if own == Some(Declared::Yes) {
            r.declared = Declared::Yes;
        }
        let drf_base = regex!(
            r"^(APIView|GenericAPIView|(List|Create|Retrieve|Update|Destroy|ListCreate|RetrieveUpdate|RetrieveDestroy|RetrieveUpdateDestroy)APIView|ViewSet|GenericViewSet|ModelViewSet|ReadOnlyModelViewSet|ViewSetMixin)$"
        );
        for b in bases(cls) {
            let name = last_name(&b);
            if drf_base.is_match(&name) {
                r.view = View::Drf;
                continue;
            }
            for parent in self.by_name.get(&name).into_iter().flatten() {
                let p = self.resolve(parent, seen);
                if p.view == View::Drf {
                    r.view = View::Drf;
                }
                if own.is_none() && p.declared == Declared::Yes {
                    r.declared = Declared::Yes;
                }
            }
        }
        r
    }
}
