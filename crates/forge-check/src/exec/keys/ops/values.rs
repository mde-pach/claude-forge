//! The comparisons of values (04.52): `stays-on`, `stays-off`, `unchanged`, `no-loosen`.

use forge_packs::model::keys::{KeyAssert, KeyWord, Loosen, Order, Stricter, Switch};
use serde_json::Value;

use forge_core::keypath::{KeyPath, inherited, text};

use forge_core::keypath::is_on;

use super::super::doc::{number, show};
use super::{Hit, Loaded, pairs, read};

/// Whether a value is on: equal to `value`, set to anything but `unless`, or true.
fn on(a: &KeyAssert, sw: &Switch, v: Option<&Value>) -> bool {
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
    a: &KeyAssert,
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
        out.push(
            h.var(KeyWord::Before, show(vb.map(|v| read(a, v)))).var(KeyWord::After, show(vn.map(|v| read(a, v)))),
        );
    }
    out
}

/// `unchanged`: a value differing from the base's.
pub(crate) fn unchanged(a: &KeyAssert, (b, n): (&Value, &Value), (bl, nl): (&Loaded, &Loaded)) -> Vec<Hit> {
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
        out.push(h.var(KeyWord::Before, show(vb)).var(KeyWord::After, show(vn)));
    }
    out
}

/// Whether a value went below the base's in `order` (`None`: unset).
fn lowered(order: &Order, before: Option<&Value>, now: Option<&Value>) -> bool {
    match order {
        Order::Levels { levels, unset } => {
            let level = |v: Option<&Value>| match v.map(text) {
                Some(t) => levels.iter().position(|l| l.contains(&t)),
                None => *unset,
            };
            level(before).zip(level(now)).is_some_and(|(before, now)| now < before)
        }
        Order::Number(stricter) => {
            let now = now.and_then(number);
            before.and_then(number).is_some_and(|before| match stricter {
                Stricter::Higher => now.is_none_or(|now| now < before),
                Stricter::Lower => before > 0.0 && now.is_none_or(|now| now <= 0.0 || now > before),
            })
        }
    }
}

/// `no-loosen`: a value lower than the base's.
pub(crate) fn loosened(a: &KeyAssert, lo: &Loosen, (b, n): (&Value, &Value), (bl, nl): (&Loaded, &Loaded)) -> Vec<Hit> {
    let mut out = Vec::new();
    for (bm, nm) in pairs(a, b, n) {
        let vb = bm.as_ref().map(|m| read(a, &m.value).clone());
        let vn = match (&nm, &bm) {
            (Some(m), _) => Some(read(a, &m.value).clone()),
            (None, Some(m)) if lo.inherit => inherited(n, &m.keys).map(|v| read(a, &v).clone()),
            _ => None,
        };
        if !lowered(&lo.order, vb.as_ref(), vn.as_ref()) {
            continue;
        }
        let h = match (&bm, &nm) {
            (Some(m), _) => Hit::of(m, bl),
            (None, Some(m)) => Hit::of(m, nl),
            _ => continue,
        };
        out.push(h.var(KeyWord::Before, show(vb.as_ref())).var(KeyWord::After, show(vn.as_ref())));
    }
    out
}
