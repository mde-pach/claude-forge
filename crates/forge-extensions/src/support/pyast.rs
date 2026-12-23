//! Python syntax trees (tree-sitter, through ast-grep), read the way Python's `ast` reads them: module and class
//! bodies, definitions with their decorators, assignments with their targets, calls with positional and keyword
//! arguments, string constants.

use std::collections::VecDeque;

use ast_grep_core::tree_sitter::{LanguageExt, StrDoc};
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::Python;

/// A parsed module.
pub(crate) type Root = AstGrep<StrDoc<Python>>;
/// A node of a parsed module.
pub(crate) type N<'r> = Node<'r, StrDoc<Python>>;

/// The tree of a module; None when it has a syntax error (Python would not import it).
pub(crate) fn parse(text: &str) -> Option<Root> {
    let root = Python.ast_grep(text);
    let bad = root.root().dfs().any(|n| n.is_error() || n.is_missing());
    (!bad).then_some(root)
}

/// The line (from 1) a node starts on.
pub(crate) fn line(n: &N) -> u32 {
    forge_core::lines::number(n.start_pos().line())
}

/// Whether the definition `n` starts at `line`: its own, or its first decorator's.
pub(crate) fn starts_at(n: &N, line: u32) -> bool {
    let decorated = n.parent().filter(|p| p.kind() == "decorated_definition");
    self::line(n) == line || decorated.is_some_and(|p| self::line(&p) == line)
}

/// Whether a (dotted) name is private: a leading `_` in its last part, not a dunder.
pub(crate) fn is_private(name: &str) -> bool {
    let last = name.rsplit('.').next().unwrap_or(name);
    last.starts_with('_') && !(last.starts_with("__") && last.ends_with("__"))
}

/// Every node below `n` (itself included), breadth first as `ast.walk` visits them; named nodes
/// only.
pub(crate) fn walk<'r>(n: &N<'r>) -> Vec<N<'r>> {
    let mut out = Vec::new();
    let mut q = VecDeque::from([n.clone()]);
    while let Some(x) = q.pop_front() {
        q.extend(x.children().filter(|c| c.is_named()));
        out.push(x);
    }
    out
}

/// A statement of a body as Python sees it: a decorated definition is its definition, an
/// expression statement its expression.
pub(crate) fn stmt<'r>(n: N<'r>) -> N<'r> {
    match &*n.kind() {
        "decorated_definition" => n.field("definition").unwrap_or(n),
        "expression_statement" => {
            let expr = only(n.children().filter(|c| c.is_named()));
            expr.unwrap_or(n)
        }
        _ => n,
    }
}

/// The statements of a module or of a class or function body.
pub(crate) fn body<'r>(n: &N<'r>) -> Vec<N<'r>> {
    let block = if n.kind() == "module" { Some(n.clone()) } else { n.field("body") };
    block
        .map(|b| b.children().filter(|c| c.is_named() && c.kind() != "comment").map(stmt).collect())
        .unwrap_or_default()
}

/// Whether `n` is a function definition.
pub(crate) fn is_def(n: &N) -> bool {
    n.kind() == "function_definition"
}

/// Whether `n` is a class definition.
pub(crate) fn is_class(n: &N) -> bool {
    n.kind() == "class_definition"
}

/// Whether a definition is `async`.
pub(crate) fn is_async(n: &N) -> bool {
    n.children().any(|c| c.kind() == "async")
}

/// A definition's name (`""` without one).
pub(crate) fn name_of(n: &N) -> String {
    n.field("name").map(|x| x.text().into_owned()).unwrap_or_default()
}

/// The decorator expressions of a definition.
pub(crate) fn decorators<'r>(n: &N<'r>) -> Vec<N<'r>> {
    match n.parent() {
        Some(p) if p.kind() == "decorated_definition" => p
            .children()
            .filter(|c| c.kind() == "decorator")
            .filter_map(|d| d.children().find(|c| c.is_named() && c.kind() != "comment"))
            .collect(),
        _ => vec![],
    }
}

/// An assignment statement: its target expressions and value (None: an annotation alone);
/// `aug` for `+=` and the like.
pub(crate) struct Assign<'r> {
    pub(crate) targets: Vec<N<'r>>,
    pub(crate) value: Option<N<'r>>,
    pub(crate) aug: bool,
}

/// `n` as an assignment, when it is one.
pub(crate) fn assign<'r>(n: &N<'r>) -> Option<Assign<'r>> {
    match &*n.kind() {
        "assignment" => {
            let mut targets = vec![];
            let mut cur = n.clone();
            loop {
                targets.extend(cur.field("left"));
                match cur.field("right") {
                    Some(r) if r.kind() == "assignment" => cur = r,
                    r => {
                        return Some(Assign { targets, value: r, aug: false });
                    }
                }
            }
        }
        "augmented_assignment" => {
            Some(Assign { targets: n.field("left").into_iter().collect(), value: n.field("right"), aug: true })
        }
        _ => None,
    }
}

/// An identifier's name.
pub(crate) fn ident(n: &N) -> Option<String> {
    (n.kind() == "identifier").then(|| n.text().into_owned())
}

/// `a.b.c` for a chain of names and attributes.
pub(crate) fn dotted(n: &N) -> Option<String> {
    match &*n.kind() {
        "identifier" => Some(n.text().into_owned()),
        "attribute" => {
            let obj = dotted(&n.field("object")?)?;
            Some(format!("{obj}.{}", n.field("attribute")?.text()))
        }
        _ => None,
    }
}

/// The last name of a name, an attribute, a subscript or a call (`last_name` of the helpers).
pub(crate) fn last_name(n: &N) -> String {
    match &*n.kind() {
        "identifier" => n.text().into_owned(),
        "attribute" => n.field("attribute").map(|a| a.text().into_owned()).unwrap_or_default(),
        "subscript" => n.field("value").map(|v| last_name(&v)).unwrap_or_default(),
        "call" => n.field("function").map(|v| last_name(&v)).unwrap_or_default(),
        _ => String::new(),
    }
}

/// A call's positional arguments and keyword arguments (name, value).
pub(crate) struct Args<'r> {
    pub(crate) pos: Vec<N<'r>>,
    pub(crate) kw: Vec<(String, N<'r>)>,
}

/// A call's arguments.
pub(crate) fn args<'r>(call: &N<'r>) -> Args<'r> {
    let mut a = Args { pos: vec![], kw: vec![] };
    let Some(list) = call.field("arguments") else {
        return a;
    };
    if list.kind() == "generator_expression" {
        a.pos.push(list);
        return a;
    }
    for c in list.children().filter(|c| c.is_named()) {
        match &*c.kind() {
            "keyword_argument" => {
                a.kw.extend(c.field("name").zip(c.field("value")).map(|(k, v)| (k.text().into_owned(), v)))
            }
            "comment" | "dictionary_splat" => {}
            _ => a.pos.push(c),
        }
    }
    a
}

/// The positional bases of a class.
pub(crate) fn bases<'r>(cls: &N<'r>) -> Vec<N<'r>> {
    cls.field("superclasses")
        .map(|s| {
            s.children()
                .filter(|c| c.is_named() && !matches!(&*c.kind(), "keyword_argument" | "comment" | "dictionary_splat"))
                .collect()
        })
        .unwrap_or_default()
}

/// A string constant's value (not an f-string, not bytes); implicit concatenation included.
pub(crate) fn string(n: &N) -> Option<String> {
    text(n, &|n| literal(n, None))
}

/// A string's text where an f-string counts too, `{}` standing for each value it is filled with: what a text says
/// around the values (an SQL statement naming its table so).
pub(crate) fn template(n: &N) -> Option<String> {
    text(n, &|n| literal(n, Some("{}")))
}

/// A string expression's text, each of its literals read by `literal`.
fn text(n: &N, literal: &dyn Fn(&N) -> Option<String>) -> Option<String> {
    match &*n.kind() {
        "string" => literal(n),
        "concatenated_string" => n.children().filter(|c| c.is_named()).map(|c| text(&c, literal)).collect(),
        "parenthesized_expression" => text(&only(n.children().filter(|c| c.is_named()))?, literal),
        _ => None,
    }
}

/// One string literal's value, `filled` standing for each value of an f-string; `None` for an f-string without it, a
/// t-string or bytes.
fn literal(n: &N, filled: Option<&str>) -> Option<String> {
    let start = n.children().find(|c| c.kind() == "string_start")?;
    let prefix = start.text().to_lowercase();
    if prefix.contains(['b', 't']) || (prefix.contains('f') && filled.is_none()) {
        return None;
    }
    let raw = prefix.contains('r');
    n.children()
        .filter_map(|c| match &*c.kind() {
            "string_content" | "escape_sequence" => Some(Some(unescape(&c.text(), raw))),
            "interpolation" => Some(filled.map(str::to_owned)),
            _ => None,
        })
        .collect()
}

/// The one node of `nodes`; `None` when there are none or several.
fn only<'r>(mut nodes: impl Iterator<Item = N<'r>>) -> Option<N<'r>> {
    let first = nodes.next()?;
    nodes.next().is_none().then_some(first)
}

fn unescape(s: &str, raw: bool) -> String {
    if raw || !s.contains('\\') {
        return s.to_owned();
    }
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\n') => {}
            Some(x @ ('\\' | '\'' | '"')) => out.push(x),
            Some(x) => {
                out.push('\\');
                out.push(x);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The items of a list, tuple or set display (`a, b` without brackets is a tuple).
pub(crate) fn elements<'r>(n: &N<'r>) -> Option<Vec<N<'r>>> {
    match &*n.kind() {
        "list" | "tuple" | "set" | "expression_list" => {
            Some(n.children().filter(|c| c.is_named() && c.kind() != "comment").collect())
        }
        "parenthesized_expression" => elements(&only(n.children().filter(|c| c.is_named() && c.kind() != "comment"))?),
        _ => None,
    }
}

/// The string items of a list, tuple or set display, or None when one is not a string.
pub(crate) fn strings(n: &N) -> Option<Vec<String>> {
    elements(n)?.iter().map(string).collect()
}
