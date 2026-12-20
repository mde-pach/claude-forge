//! `{name}` templates: the one reading and filling of every `{name}` a pack writes (an operation word, a message, a
//! script, a pattern, a path). `{name}` is a placeholder when `name` is not empty and holds no brace or whitespace;
//! a `{{…}}` span (a Go template's action) is literal text; any other brace is kept. A template is filled in one
//! pass: a value is never read for placeholders again, and a name the lookup does not know is kept as written.

/// A piece of a template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part<'a> {
    /// Literal text.
    Text(&'a str),
    /// A `{name}` placeholder, by name.
    Placeholder(&'a str),
}

/// The pieces of `template`, in order.
pub fn parts(template: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let (mut text_from, mut i) = (0, 0);
    while let Some(off) = template[i..].find('{') {
        let s = i + off;
        if template[s..].starts_with("{{") {
            i = template[s + 2..].find("}}").map_or(template.len(), |e| s + 2 + e + 2);
            continue;
        }
        let after = &template[s + 1..];
        match after.find(['}', '{', ' ', '\n', '\t']) {
            Some(end) if after.as_bytes()[end] == b'}' && end > 0 => {
                if s > text_from {
                    out.push(Part::Text(&template[text_from..s]));
                }
                out.push(Part::Placeholder(&after[..end]));
                text_from = s + 1 + end + 1;
                i = text_from;
            }
            _ => i = s + 1,
        }
    }
    if text_from < template.len() {
        out.push(Part::Text(&template[text_from..]));
    }
    out
}

/// The placeholder names of `template`, in order.
pub fn placeholders(template: &str) -> Vec<&str> {
    parts(template)
        .into_iter()
        .filter_map(|p| match p {
            Part::Placeholder(n) => Some(n),
            Part::Text(_) => None,
        })
        .collect()
}

/// `template` filled by `value`, which may fail; a placeholder it gives `None` for is kept as written.
pub fn try_render<E>(template: &str, mut value: impl FnMut(&str) -> Result<Option<String>, E>) -> Result<String, E> {
    let mut out = String::with_capacity(template.len());
    for part in parts(template) {
        match part {
            Part::Text(t) => out.push_str(t),
            Part::Placeholder(n) => match value(n)? {
                Some(v) => out.push_str(&v),
                None => {
                    out.push('{');
                    out.push_str(n);
                    out.push('}');
                }
            },
        }
    }
    Ok(out)
}

/// `template` filled by `value`; a placeholder it gives `None` for is kept as written.
pub fn render(template: &str, value: impl Fn(&str) -> Option<String>) -> String {
    match try_render(template, |n| Ok::<_, std::convert::Infallible>(value(n))) {
        Ok(s) => s,
        Err(never) => match never {},
    }
}

/// `template` with each placeholder of `vars` replaced by its value; others kept.
pub fn fill(template: &str, vars: &[(&str, &str)]) -> String {
    render(template, |n| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| (*v).to_owned()))
}

/// A glob template filled with `vars`, as glob text: an empty value is no path segment (`{dir}/**` with `dir` empty
/// is `**`), and the template's leading and trailing `/` are kept (a trailing `/` is a directory glob's).
pub fn fill_glob(template: &str, vars: &[(&str, &str)]) -> String {
    let filled = fill(template, vars);
    let body = filled.split('/').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/");
    let lead = if template.starts_with('/') { "/" } else { "" };
    let trail = if template.ends_with('/') && !body.is_empty() { "/" } else { "" };
    format!("{lead}{body}{trail}")
}

/// `template` with each line holding `{name}` repeated once per value, each copy with its value in place; the
/// other lines once.
pub fn per_value(template: &str, name: &str, values: &[String]) -> String {
    let mut out = String::new();
    for line in template.split_inclusive('\n') {
        if placeholders(line).contains(&name) {
            values.iter().for_each(|v| out.push_str(&fill(line, &[(name, v)])));
        } else {
            out.push_str(line);
        }
    }
    out
}
