//! The comparisons of values (04.52): `stays-on`, `stays-off`, `unchanged`, `no-loosen`.

use forge_packs::model::keys::{Loosen, Stricter, Switch};
use serde_json::Value;

use forge_core::keypath::{KeyPath, inherited, text};

use forge_core::keypath::is_on;

use super::super::doc::{number, show};
use super::{Assertion, Hit, Loaded, pairs, read};

/// Whether a value is on: equal to `value`, set to anything but `unless`, or true.
fn on(a: &Assertion<'_>, sw: &Switch, v: Option<&Value>) -> bool {
    let Some(v) = v.map(|v| read(a, v)) else {
        return false;
    };
    if v.is_null() {
        return false;
    }
    if let Some(want) = &sw.value {
        return text(v).eq_ignore_ascii_case(&text(want));
    }
    if let Some(off) = &sw.unless {
        return !text(v).eq_ignore_ascii_case(&text(off));
    }
    is_on(v)
}

/// Which way `stays-on` / `stays-off` watch a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// `stays-on`: a value turned off.
    StaysOn,
    /// `stays-off`: a value turned on.
    StaysOff,
}

/// `stays-on` and `stays-off`.
pub(crate) fn switched(
    a: &Assertion<'_>,
    sw: &Switch,
    (b, n): (&Value, &Value),
    (bl, nl): (&Loaded, &Loaded),
    way: Way,
) -> Vec<Hit> {
    let mut out = Vec::new();
    for (bm, nm) in pairs(a, b, n) {
        let (vb, vn) = (bm.as_ref().map(|m| &m.value), nm.as_ref().map(|m| &m.value));
        let hit = match way {
            Way::StaysOff => on(a, sw, vn) && !on(a, sw, vb),
            Way::StaysOn => on(a, sw, vb) && !on(a, sw, vn),
        };
        if !hit {
            continue;
        }
        let h = match (&nm, &bm) {
            (Some(m), _) => Hit::of(m, nl),
            (None, Some(m)) => Hit::of(m, bl),
            _ => continue,
        };
        out.push(h.var("before", show(vb.map(|v| read(a, v)))).var("after", show(vn.map(|v| read(a, v)))));
    }
    out
}

/// `unchanged`: a value differing from the base's.
pub(crate) fn unchanged(a: &Assertion<'_>, (b, n): (&Value, &Value), (bl, nl): (&Loaded, &Loaded)) -> Vec<Hit> {
    let wild = a.keys.iter().any(KeyPath::ends_wild);
    let mut out = Vec::new();
    for (bm, nm) in pairs(a, b, n) {
        // over a wildcard, what was removed is not a change of a value
        if wild && nm.is_none() {
            continue;
        }
        let (vb, vn) = (bm.as_ref().map(|m| &m.value), nm.as_ref().map(|m| &m.value));
        if vb == vn {
            continue;
        }
        let h = match (&nm, &bm) {
            (Some(m), _) => Hit::of(m, nl),
            (None, Some(m)) => Hit::of(m, bl),
            _ => continue,
        };
        out.push(h.var("before", show(vb)).var("after", show(vn)));
    }
    out
}

/// A value's rank on the assertion's levels (or its number).
fn rank(lo: &Loosen, v: &Value) -> Option<f64> {
    if lo.stricter.is_some() {
        return number(v);
    }
    let t = text(v);
    lo.levels.iter().position(|l| l.contains(&t)).and_then(|i| u32::try_from(i).ok()).map(f64::from)
}

/// `no-loosen`: a value lower than the base's.
pub(crate) fn loosened(
    a: &Assertion<'_>,
    lo: &Loosen,
    (b, n): (&Value, &Value),
    (bl, nl): (&Loaded, &Loaded),
) -> Vec<Hit> {
    let mut out = Vec::new();
    let unset = match lo.unset.as_deref() {
        Some("ignore") => None,
        Some(level) => rank(lo, &Value::String(level.to_owned())),
        None => Some(0.0),
    };
    for (bm, nm) in pairs(a, b, n) {
        let vb = bm.as_ref().map(|m| read(a, &m.value).clone());
        let vn = match (&nm, &bm) {
            (Some(m), _) => Some(read(a, &m.value).clone()),
            (None, Some(m)) if lo.inherit => inherited(n, &m.keys).map(|v| read(a, &v).clone()),
            _ => None,
        };
        let lowered = match lo.stricter {
            Some(Stricter::Higher) => {
                let Some(x) = vb.as_ref().and_then(number) else {
                    continue;
                };
                vn.as_ref().and_then(number).is_none_or(|y| y < x)
            }
            Some(Stricter::Lower) => {
                let Some(x) = vb.as_ref().and_then(number).filter(|x| *x > 0.0) else {
                    continue;
                };
                vn.as_ref().and_then(number).is_none_or(|y| y <= 0.0 || y > x)
            }
            None => {
                let rb = vb.as_ref().map_or(unset, |v| rank(lo, v));
                let rn = vn.as_ref().map_or(unset, |v| rank(lo, v));
                matches!((rb, rn), (Some(x), Some(y)) if y < x)
            }
        };
        if !lowered {
            continue;
        }
        let h = match (&bm, &nm) {
            (Some(m), _) => Hit::of(m, bl),
            (None, Some(m)) => Hit::of(m, nl),
            _ => continue,
        };
        out.push(h.var("before", show(vb.as_ref())).var("after", show(vn.as_ref())));
    }
    out
}
