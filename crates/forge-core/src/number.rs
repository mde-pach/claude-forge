//! The number a configuration file or a pack writes, as JSON: `1.0` is `1`, whichever format it is read from, so a
//! value a pack writes equals the file's.

use serde_json::{Number, Value};

/// Every whole number up to this one (2^53) is a float of its own.
const SAFE: f64 = 9_007_199_254_740_992.0;

/// A float as JSON: a whole one as an integer, a non-finite one as null.
pub fn float(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() <= SAFE {
        return Value::Number((f as i64).into());
    }
    Number::from_f64(f).map_or(Value::Null, Value::Number)
}

/// `v`, read as JSON writes it, with each of its numbers as [`float`] gives it.
pub fn normal(v: Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => n.as_f64().map_or(Value::Null, float),
        Value::Array(items) => Value::Array(items.into_iter().map(normal).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, normal(v))).collect()),
        v => v,
    }
}
