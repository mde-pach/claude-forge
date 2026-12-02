//! A JSON report read as findings (§16.5 `format: json`, §11.2 an audit's report): the
//! output's document, its items, each item's fields as the reader names them. The paths are
//! keys separated by `.`; `name[]` (or `[]` alone) takes each element of a list, `*` each
//! value of an object.

use std::collections::BTreeMap;

use forge_packs::reader::{FieldSpec, JsonRead, LinePattern};
use serde_json::Value;

/// One item's fields: each a text, a list field's values also kept apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    pub fields: BTreeMap<String, String>,
    pub lists: BTreeMap<String, Vec<String>>,
}

/// The values a path gives from `v`.
pub fn values<'a>(v: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut cur: Vec<&Value> = vec![v];
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        let (key, each) = match seg.strip_suffix("[]") {
            Some(k) => (k, true),
            None => (seg, false),
        };
        let mut next: Vec<&Value> = Vec::new();
        for c in cur {
            let at: Vec<&Value> = match key {
                "" => vec![c],
                "*" => match c {
                    Value::Object(m) => m.values().collect(),
                    _ => Vec::new(),
                },
                k => c.get(k).into_iter().collect(),
            };
            for a in at {
                if each {
                    next.extend(a.as_array().into_iter().flatten());
                } else {
                    next.push(a);
                }
            }
        }
        cur = next;
    }
    cur
}

/// A scalar's text: a string, a number, a boolean; None for null, a list, an object.
pub fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Whether `doc` has the shape of the items path's first step: a list for `[]`, else an
/// object with its key.
fn holds(doc: &Value, items: &str) -> bool {
    let first = items.split('.').find(|s| !s.is_empty()).unwrap_or("");
    match first.strip_suffix("[]") {
        _ if first.is_empty() => true,
        Some("") => doc.is_array(),
        Some(k) => doc.get(k).is_some_and(Value::is_array),
        None if first == "*" => doc.is_object(),
        None => doc.get(first).is_some(),
    }
}

/// The output's document: the first JSON value that begins at the output's first `[` or `{`,
/// or at a line beginning with one, and holds the items.
pub fn document(output: &str, items: &str) -> Result<Value, String> {
    let mut starts: Vec<usize> = Vec::new();
    if let Some(i) = output.find(['[', '{']) {
        starts.push(i);
    }
    let mut at = 0;
    for l in output.split_inclusive('\n') {
        let t = l.trim_start();
        if t.starts_with(['[', '{']) {
            let i = at + (l.len() - t.len());
            if !starts.contains(&i) {
                starts.push(i);
            }
        }
        at += l.len();
    }
    let mut first_error: Option<String> = None;
    for s in starts {
        let mut de = serde_json::Deserializer::from_str(&output[s..]).into_iter::<Value>();
        match de.next() {
            Some(Ok(v)) if holds(&v, items) => return Ok(v),
            Some(Ok(_)) => {
                first_error.get_or_insert_with(|| format!("it holds no {items}"));
            }
            Some(Err(e)) => {
                first_error.get_or_insert_with(|| format!("it is not JSON ({e})"));
            }
            None => {}
        }
    }
    Err(first_error.unwrap_or_else(|| "it holds no JSON".into()))
}

/// The items of `doc` with their fields, each value as `clean` makes it (a path relative to
/// the repository). `line_of(path, needle)`: the line of the file at `path` that first holds
/// `needle` in quotes.
pub fn items(
    doc: &Value,
    spec: &JsonRead,
    clean: &dyn Fn(&str) -> String,
    line_of: &dyn Fn(&str, &str) -> Option<u32>,
) -> Vec<Item> {
    let mut out = Vec::new();
    for v in values(doc, &spec.items) {
        let mut item = Item::default();
        for (name, f) in &spec.fields {
            read_field(doc, v, name, &f.spec(), &mut item, clean, line_of);
        }
        out.push(item);
    }
    out
}

fn read_field(
    doc: &Value,
    v: &Value,
    name: &str,
    s: &FieldSpec,
    item: &mut Item,
    clean: &dyn Fn(&str) -> String,
    line_of: &dyn Fn(&str, &str) -> Option<u32>,
) {
    let mut vals: Vec<String> = Vec::new();
    if let Some(q) = &s.quoted {
        if let (Some(p), Some(needle)) = (item.fields.get("path"), item.fields.get(q))
            && !needle.is_empty()
            && let Some(n) = line_of(p, needle)
        {
            vals.push(n.to_string());
        }
    } else if let Some(l) = &s.lookup {
        let want = item.fields.get(&l.is).cloned().unwrap_or_default();
        if let Some(e) = values(doc, &l.list)
            .into_iter()
            .find(|e| e.get(&l.by).and_then(text).as_deref() == Some(want.as_str()))
        {
            vals.extend(e.get(&l.take).and_then(text));
        }
    } else {
        for p in &s.at {
            vals = values(v, p)
                .into_iter()
                .filter_map(text)
                .map(|t| clean(&t))
                .collect();
            if !vals.is_empty() {
                break;
            }
        }
    }
    if let Some(other) = &s.except
        && vals.len() == 1
        && item.fields.get(other) == Some(&vals[0])
    {
        vals.clear();
    }
    if vals.is_empty() {
        return;
    }
    let joined = vals.join(s.join.as_deref().unwrap_or(", "));
    if vals.len() > 1 || s.join.is_some() {
        item.lists.insert(name.to_string(), vals);
    }
    item.fields.insert(name.to_string(), joined);
}

/// A text with the fields as `{name}` (a field it lacks: empty).
pub fn render(template: &str, fields: &BTreeMap<String, String>) -> String {
    let mut s = template.to_string();
    for p in forge_packs::reader::placeholders(template) {
        s = s.replace(
            &format!("{{{p}}}"),
            fields.get(&p).map(String::as_str).unwrap_or(""),
        );
    }
    s
}

/// `read`'s patterns on a JSON item: each `adds` pattern that matches its `on` text adds the
/// fields it captures or sets that the item lacks; the first other pattern that matches gives
/// the finding (its fields, the pattern). None: no pattern takes it.
pub fn matched<'p>(
    patterns: &'p [(regex::Regex, &'p LinePattern)],
    mut fields: BTreeMap<String, String>,
) -> Option<(BTreeMap<String, String>, &'p LinePattern)> {
    for (re, p) in patterns {
        let on = render(p.on.as_deref().unwrap_or("{message}"), &fields);
        let Some(c) = re.captures(&on) else { continue };
        let mut got: BTreeMap<String, String> = BTreeMap::new();
        for name in re.capture_names().flatten() {
            if let Some(m) = c.name(name) {
                got.insert(name.to_string(), m.as_str().to_string());
            }
        }
        let mut both = fields.clone();
        both.extend(got.clone());
        for (k, t) in &p.sets {
            got.insert(k.clone(), render(t, &both));
        }
        if p.adds {
            for (k, v) in got {
                fields.entry(k).or_insert(v);
            }
            continue;
        }
        fields.extend(got);
        return Some((fields, p));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_packs::reader::JsonField;

    fn spec(items: &str, fields: &[(&str, JsonField)]) -> JsonRead {
        JsonRead {
            items: items.into(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
        }
    }

    #[test]
    fn paths_lists_and_lookups() {
        let doc: Value = serde_json::from_str(
            r#"{"summary":{"violations":[{"from":"a.ts","to":"a.ts","rule":{"name":"r"},"cycle":[{"name":"b.ts"},{"name":"a.ts"}]}],
            "ruleSetUsed":{"forbidden":[{"name":"r","comment":"why"}]}}}"#,
        )
        .unwrap();
        let s = spec(
            "summary.violations[]",
            &[
                ("path", JsonField::Path("from".into())),
                (
                    "to",
                    JsonField::Spec(FieldSpec {
                        at: vec!["to".into()],
                        except: Some("path".into()),
                        ..Default::default()
                    }),
                ),
                ("rule", JsonField::Path("rule.name".into())),
                (
                    "through",
                    JsonField::Spec(FieldSpec {
                        at: vec!["cycle[].name".into(), "cycle[]".into()],
                        join: Some(" -> ".into()),
                        ..Default::default()
                    }),
                ),
                (
                    "comment",
                    JsonField::Spec(FieldSpec {
                        lookup: Some(forge_packs::reader::Lookup {
                            list: "summary.ruleSetUsed.*[]".into(),
                            by: "name".into(),
                            is: "rule".into(),
                            take: "comment".into(),
                        }),
                        ..Default::default()
                    }),
                ),
            ],
        );
        let got = items(&doc, &s, &|t| t.to_string(), &|_, _| None);
        assert_eq!(got.len(), 1);
        let f = &got[0].fields;
        assert_eq!(f["path"], "a.ts");
        assert!(!f.contains_key("to"));
        assert_eq!(f["through"], "b.ts -> a.ts");
        assert_eq!(got[0].lists["through"], ["b.ts", "a.ts"]);
        assert_eq!(f["comment"], "why");
    }

    #[test]
    fn the_document_is_found_after_other_output() {
        let out = "progress 1/2\n[{\"code\":\"F401\"}]\n";
        let d = document(out, "[]").unwrap();
        assert_eq!(values(&d, "[]").len(), 1);
        let out = "Done in 1s {ok}\n{\n  \"summary\": {\"violations\": []}\n}\n";
        assert!(document(out, "summary.violations[]").is_ok());
        assert!(document("Unknown option", "[]").is_err());
        let nested: Value =
            serde_json::from_str(r#"[{"messages":[{"ruleId":"x","severity":2}]}]"#).unwrap();
        assert_eq!(values(&nested, "[].messages[]").len(), 1);
        assert_eq!(
            text(&values(&nested, "[].messages[].severity")[0].clone()).unwrap(),
            "2"
        );
    }
}
