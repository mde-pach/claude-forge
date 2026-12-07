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

use super::public_api::python_files;
use crate::support::pyast::{
    self, N, Root, args, assign, bases, body, decorators, elements, ident, is_class, is_def, last_name, name_of,
    string, walk,
};
use crate::support::text::{dir_of, line_no};
use crate::support::{Answer, Call, ExtError, candidate, regex};

/// The role of test files: no views of the project's.
const TEST_FILES: &str = "test-files";

/// What the agent reads after the views that let anyone call them.
const HINT: &str = "Set permission_classes on the view (IsAuthenticated, or the project's permission), or a restrictive REST_FRAMEWORK DEFAULT_PERMISSION_CLASSES in settings; a public endpoint is the user's call";

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let tests = call.role(TEST_FILES)?;
    let is_test = |p: &str| tests.iter().any(|t| t == p) || regex!(r"(^|/)migrations/").is_match(p);
    let paths: Vec<&String> = call.files().iter().filter(|p| p.ends_with(".py") && !is_test(p)).collect();
    let mut found = Vec::new();
    if paths.is_empty() {
        return Ok(ActionResponse::ran(found, Attribution::ByFile));
    }
    let files = python_files(call);
    let parsed = Parsed::read(call, &files, &is_test)?;
    if default_is_restricted(&parsed, &files) {
        return Ok(ActionResponse::ran(found, Attribution::ByFile));
    }
    let classes = Classes::new(&parsed, &files);
    for p in paths {
        let Some(tree) = call.read(p)?.and_then(|t| pyast::parse(&t)) else {
            continue;
        };
        for node in walk(&tree.root()) {
            if let Some(message) = unguarded(&classes, &node) {
                found.push(call.at_line(p, line_no(pyast::line(&node).saturating_sub(1)), message));
            }
        }
    }
    if !found.is_empty() {
        found.push(candidate(Location::Nowhere(Nowhere::Nowhere), HINT, call.severity()));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// What a DRF view class or `@api_view` function lacks, as the finding's message; `None` when it is guarded.
fn unguarded(classes: &Classes<'_>, node: &N) -> Option<String> {
    const OPEN: &str = "and the settings Django runs with set no DEFAULT_PERMISSION_CLASSES other than AllowAny, so DRF lets anyone call it";
    if is_class(node) {
        let r = classes.resolve(node, &mut HashSet::new());
        return (r.drf && !r.declared)
            .then(|| format!("{} gets no non-empty permission_classes, {OPEN}", name_of(node)));
    }
    let decos: Vec<String> = if is_def(node) { decorators(node).iter().map(last_name).collect() } else { Vec::new() };
    let open = decos.iter().any(|d| d == "api_view") && !decos.iter().any(|d| d == "permission_classes");
    open.then(|| format!("{} (@api_view) has no @permission_classes, {OPEN}", name_of(node)))
}

/// The project's Python files, parsed once.
struct Parsed<'t> {
    trees: HashMap<String, Root>,
    is_test: &'t dyn Fn(&str) -> bool,
}

impl<'t> Parsed<'t> {
    fn read(call: &Call<'_>, files: &[String], is_test: &'t dyn Fn(&str) -> bool) -> Result<Parsed<'t>, ExtError> {
        let mut trees: HashMap<String, Root> = HashMap::new();
        for f in files {
            if let Some(t) = call.read(f)?.and_then(|t| pyast::parse(&t)) {
                trees.insert(f.clone(), t);
            }
        }
        Ok(Parsed { trees, is_test })
    }

    fn get(&self, p: &str) -> Option<N<'_>> {
        self.trees.get(p).map(|t| t.root())
    }
}

/// Paths of the settings modules Django runs with.
fn settings_modules(parsed: &Parsed<'_>, files: &[String]) -> Vec<String> {
    let set: HashSet<&str> = files.iter().map(String::as_str).collect();
    let entries = files.iter().filter(|p| regex!(r"(^|/)(manage|wsgi|asgi)\.py$").is_match(p));
    let mut found: Vec<String> = Vec::new();
    for cand in entries.flat_map(|p| entry_settings(parsed, p)) {
        if set.contains(cand.as_str()) && !found.contains(&cand) {
            found.push(cand);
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

/// The files the settings module an entry point (`manage.py`, …) sets may be: under its directory, the top, `src`
/// or its directory's `src`.
fn entry_settings(parsed: &Parsed<'_>, path: &str) -> Vec<String> {
    let Some(tree) = parsed.get(path) else {
        return Vec::new();
    };
    let root = dir_of(path);
    let root_src = if root.is_empty() { "src".to_owned() } else { format!("{root}/src") };
    let bases = [root, "", "src", &root_src];
    walk(&tree).iter().filter_map(settings_module).flat_map(|m| bases.map(|b| module_files(b, &m))).flatten().collect()
}

/// The module a `…("DJANGO_SETTINGS_MODULE", "<module>")` call sets, as a slash-separated path.
fn settings_module(node: &N) -> Option<String> {
    if node.kind() != "call" {
        return None;
    }
    let a = args(node).pos;
    let (key, value) = (a.first().and_then(string)?, a.get(1).and_then(string)?);
    (key == "DJANGO_SETTINGS_MODULE").then(|| value.replace('.', "/"))
}

/// The files module `module` (slash-separated) is under `base`: `module.py` or `module/__init__.py`.
fn module_files(base: &str, module: &str) -> [String; 2] {
    let full = if base.is_empty() { module.to_owned() } else { format!("{base}/{module}") };
    [format!("{full}.py"), format!("{full}/__init__.py")]
}

/// The modules a settings module imports with `*`, as paths.
fn star_imports(path: &str, tree: &N, files: &[String]) -> Vec<String> {
    let star = |st: &N| st.kind() == "import_from_statement" && st.children().any(|c| c.kind() == "wildcard_import");
    body(tree)
        .iter()
        .filter(|st| star(st))
        .filter_map(|st| st.field("module_name"))
        .flat_map(|m| imported(dir_of(path), &m, files))
        .filter(|c| files.contains(c))
        .collect()
}

/// The files `from <m> import *` may read, `pkg` being the importing module's package.
fn imported(pkg: &str, m: &N, files: &[String]) -> Vec<String> {
    if m.kind() != "relative_import" {
        let module = m.text().replace('.', "/");
        let ends = module_files("", &module);
        return files.iter().filter(|c| ends.iter().any(|e| c.ends_with(e.as_str()))).cloned().collect();
    }
    let dots = m
        .children()
        .find(|c| c.kind() == "import_prefix")
        .map_or(0, |p| p.text().chars().filter(|c| *c == '.').count());
    let module =
        m.children().find(|c| c.kind() == "dotted_name").map(|d| d.text().replace('.', "/")).unwrap_or_default();
    let base = (1..dots).fold(pkg, |b, _| dir_of(b));
    module_files(base, &module).into()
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
        if let Some(v) = walk(&tree).iter().flat_map(permission_values).last() {
            return restricted(&v);
        }
        todo.extend(star_imports(&path, &tree, files));
    }
    false
}

/// The `DEFAULT_PERMISSION_CLASSES` values a node sets: a dictionary's pairs, or an assignment to a subscript.
fn permission_values<'a>(node: &N<'a>) -> Vec<N<'a>> {
    let named = |n: Option<N>| n.and_then(|n| string(&n)).as_deref() == Some("DEFAULT_PERMISSION_CLASSES");
    if node.kind() == "dictionary" {
        let pairs = node.children().filter(|c| c.kind() == "pair" && named(c.field("key")));
        return pairs.filter_map(|p| p.field("value")).collect();
    }
    let Some(a) = assign(node).filter(|a| !a.aug) else {
        return Vec::new();
    };
    let subscript = a.targets.first().is_some_and(|t| t.kind() == "subscript" && named(t.field("subscript")));
    a.value.filter(|_| subscript).into_iter().collect()
}

/// Whether a `DEFAULT_PERMISSION_CLASSES` value restricts: a non-empty list without `AllowAny`; a computed value is
/// the project's to judge.
fn restricted(v: &N) -> bool {
    let Some(elts) = list(v) else {
        return true;
    };
    let names: Vec<String> = elts.iter().filter_map(string).collect();
    let open = names.is_empty() || names.iter().any(|n| n.ends_with("AllowAny"));
    names.len() != elts.len() || !open
}

/// The items of a list or tuple display.
fn list<'a>(v: &N<'a>) -> Option<Vec<N<'a>>> {
    elements(v).filter(|_| matches!(&*v.kind(), "list" | "tuple"))
}

/// What a class resolves to: whether it is a DRF view (it inherits one, directly or through the project's
/// classes), and whether it gets permissions (a non-empty `permission_classes` or a `get_permissions`, its own or a
/// project ancestor's).
#[derive(Debug, Clone, Copy)]
struct Resolved {
    drf: bool,
    declared: bool,
}

/// What the class itself says of its permissions: `Some(true)` for a non-empty `permission_classes` or a
/// `get_permissions`, `Some(false)` for an empty one, `None` for neither.
fn declares(cls: &N) -> Option<bool> {
    let permission_classes = |t: &N| ident(t).as_deref() == Some("permission_classes");
    body(cls).iter().find_map(|st| {
        if is_def(st) && name_of(st) == "get_permissions" {
            return Some(true);
        }
        let a = assign(st).filter(|a| !a.aug && a.targets.iter().any(permission_classes))?;
        Some(!a.value.as_ref().and_then(list).is_some_and(|e| e.is_empty()))
    })
}

/// The project's classes by name, to follow inheritance through its own bases.
struct Classes<'p> {
    by_name: HashMap<String, Vec<N<'p>>>,
}

impl<'p> Classes<'p> {
    fn new(parsed: &'p Parsed<'_>, files: &[String]) -> Classes<'p> {
        let mut by_name: HashMap<String, Vec<N<'p>>> = HashMap::new();
        for path in files.iter().filter(|p| !(parsed.is_test)(p)) {
            let Some(tree) = parsed.get(path) else {
                continue;
            };
            for node in walk(&tree).into_iter().filter(is_class) {
                by_name.entry(name_of(&node)).or_default().push(node);
            }
        }
        Classes { by_name }
    }

    /// Whether the class is a DRF view and gets permissions, following the project's bases.
    fn resolve(&self, cls: &N, seen: &mut HashSet<(usize, usize)>) -> Resolved {
        let id = (std::ptr::from_ref(cls.get_doc()).addr(), cls.node_id());
        if !seen.insert(id) {
            return Resolved { drf: false, declared: false };
        }
        let own = declares(cls);
        let drf_base = regex!(
            r"^(APIView|GenericAPIView|(List|Create|Retrieve|Update|Destroy|ListCreate|RetrieveUpdate|RetrieveDestroy|RetrieveUpdateDestroy)APIView|ViewSet|GenericViewSet|ModelViewSet|ReadOnlyModelViewSet|ViewSetMixin)$"
        );
        let names: Vec<String> = bases(cls).iter().map(last_name).collect();
        let parents: Vec<Resolved> = names
            .iter()
            .filter(|n| !drf_base.is_match(n))
            .flat_map(|n| self.by_name.get(n).into_iter().flatten())
            .map(|p| self.resolve(p, seen))
            .collect();
        let drf = names.iter().any(|n| drf_base.is_match(n)) || parents.iter().any(|p| p.drf);
        Resolved { drf, declared: own.unwrap_or_else(|| parents.iter().any(|p| p.declared)) }
    }
}
