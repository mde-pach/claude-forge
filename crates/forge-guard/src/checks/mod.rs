//! The built-in checks: each reads the whole parsed command line.

pub mod discard;
pub mod ephemeral;
pub mod package;

use crate::ctx::GuardCtx;
use crate::parse::{Parsed, SimpleCommand};
use crate::rule::Check;

/// What a check found: the detail shown after the reason ("Here: …"), and a reason of its own
/// when the check words it (package-manager).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub reason: Option<String>,
    pub detail: String,
}

/// Runs `check` on the command line; `fact`: the target's (package-manager); `matched`: the
/// simple commands the target's `command` matched (empty without one).
pub fn run(
    check: Check,
    fact: Option<&str>,
    parsed: &Parsed,
    matched: &[&SimpleCommand],
    raw: &str,
    ctx: &GuardCtx,
) -> Option<Hit> {
    match check {
        Check::PreTurnChanges => discard::check(matched, ctx).map(|detail| Hit {
            reason: None,
            detail,
        }),
        Check::EphemeralExec => ephemeral::check(parsed, raw, ctx).map(|detail| Hit {
            reason: None,
            detail,
        }),
        Check::PackageAdd => package::package_add(parsed, ctx).map(|detail| Hit {
            reason: None,
            detail,
        }),
        Check::PackageManager => {
            package::package_manager(parsed, ctx, fact?).map(|(reason, detail)| Hit {
                reason: Some(reason),
                detail,
            })
        }
    }
}
