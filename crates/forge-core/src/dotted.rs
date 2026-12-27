//! Documents whose names join levels with dots, as Spring Boot reads them: `spring.jpa.show-sql` is `show-sql` in `jpa` in
//! `spring`, however the levels are written (spec 03.59).

use serde_json::{Map, Value};

/// The levels a name joins; a name with an empty part (`..`, `a.`) is one.
fn levels(name: &str) -> Vec<&str> {
    let parts: Vec<&str> = name.split('.').collect();
    if parts.contains(&"") { vec![name] } else { parts }
}

/// `doc` with a level for each part of its names. A name that has a value of its own beside levels below it keeps it
/// under the empty name.
pub fn nested(doc: Value) -> Value {
    match doc {
        Value::Object(map) => {
            let mut out = Map::new();
            for (name, value) in map {
                put(&mut out, &levels(&name), nested(value));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(nested).collect()),
        scalar => scalar,
    }
}

fn put(map: &mut Map<String, Value>, path: &[&str], value: Value) {
    let Some((name, below)) = path.split_first() else { return };
    if let ([], false) = (below, matches!(value, Value::Object(_))) {
        match map.get_mut(*name) {
            Some(Value::Object(level)) => level.insert(String::new(), value),
            _ => map.insert((*name).to_owned(), value),
        };
        return;
    }
    let level = map.entry(*name).or_insert_with(|| Value::Object(Map::new()));
    if !level.is_object() {
        *level = Value::Object(Map::from_iter([(String::new(), level.take())]));
    }
    let Value::Object(level) = level else { return };
    match value {
        Value::Object(more) if below.is_empty() => {
            for (name, value) in more {
                put(level, &[&name], value);
            }
        }
        value => put(level, below, value),
    }
}

/// Where the value at `path` of [`nested`]`(doc)` is in `doc`: its names as written there.
pub fn written(doc: &Value, path: &[String]) -> Option<Vec<String>> {
    let Some((first, below)) = path.split_first() else { return Some(Vec::new()) };
    let there = |name: &str, value: &Value, below: &[String]| {
        // a name's own value, beside levels below it
        let below = if matches!(below, [own] if own.is_empty()) && !value.is_object() { &[] } else { below };
        let mut names = written(value, below)?;
        names.insert(0, name.to_owned());
        Some(names)
    };
    match doc {
        Value::Object(map) => map.iter().find_map(|(name, value)| {
            let levels = levels(name);
            path.iter()
                .take(levels.len())
                .eq(levels.iter().copied())
                .then(|| there(name, value, &path[levels.len()..]))?
        }),
        Value::Array(items) => there(first, items.get(first.parse::<usize>().ok()?)?, below),
        _ => None,
    }
}
