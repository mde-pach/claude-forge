//! A duration, a text with its unit wherever a file gives one: `90s`, `1500ms`, `3d` (spec 04 Formats).

use std::time::Duration;

use serde::{Deserialize, Deserializer, de::Error};

use crate::pattern::{self, Fixed};

/// The seconds of an hour.
pub const HOUR: u64 = 3600;
/// The seconds of a day.
pub const DAY: u64 = 86_400;

/// `3d`, `1.5h`, `500ms`; `7 days`, `36 hours`.
static AMOUNT: Fixed =
    pattern::fixed(r"^([0-9]+(?:\.[0-9]+)?)(ms|[smhdw])$|^([0-9]+)[ \t]*(week|day|hour|minute|second)s?$");
/// ISO 8601: `P1W`, `P3D`, `PT72H`.
static ISO: Fixed = pattern::fixed(r"^p(?:([0-9]+)w)?(?:([0-9]+)d)?(?:t(?:([0-9]+)h)?(?:([0-9]+)m)?(?:([0-9]+)s)?)?$");

/// The duration a text gives: `3d`, `72h`, `90s`, `500ms`, `2w`, `5m`; `7 days`, `36 hours`, `2 weeks`;
/// ISO 8601's `P1W`, `P3D`, `PT72H`.
pub fn parse(text: &str) -> Option<Duration> {
    let text = text.trim().to_lowercase();
    #[expect(clippy::cast_precision_loss, reason = "the seconds of a unit")]
    let of = |number: &str, unit: &str| {
        let seconds = match unit {
            "ms" => 0.001,
            "s" | "second" => 1.0,
            "m" | "minute" => 60.0,
            "h" | "hour" => HOUR as f64,
            "d" | "day" => DAY as f64,
            _ => (7 * DAY) as f64,
        };
        number.parse::<f64>().ok().map(|n| n * seconds)
    };
    if let Some(c) = AMOUNT.captures(&text) {
        let (number, unit) = c.get(1).zip(c.get(2)).or_else(|| c.get(3).zip(c.get(4)))?;
        return Duration::try_from_secs_f64(of(number.as_str(), unit.as_str())?).ok();
    }
    let c = ISO.captures(&text).filter(|_| text.len() > 1 && !text.ends_with('t'))?;
    let part = |(i, unit): (usize, &str)| c.get(i).and_then(|m| of(m.as_str(), unit));
    let seconds = [(1, "w"), (2, "d"), (3, "h"), (4, "m"), (5, "s")].into_iter().filter_map(part).sum();
    Duration::try_from_secs_f64(seconds).ok()
}

/// Reads a field that is a duration (`deserialize_with`).
///
/// # Errors
///
/// The value is no text, or no duration.
pub fn read<'de, D: Deserializer<'de>>(value: D) -> Result<Duration, D::Error> {
    let text = String::deserialize(value)?;
    parse(&text).ok_or_else(|| D::Error::custom(format!("{text} is no duration (1500ms, 90s, 5m, 3d)")))
}
