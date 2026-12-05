//! The accepted changes of the extensions ported from the engine's helpers (`new_deps`,
//! `public_api`, `drf_permissions`): their findings are dropped when the user accepted them, in
//! the forms accept entries were written in before.

use forge_core::Report;
use forge_core::builtin::BuiltinCtx;

/// What the agent reads after a change the user may accept (a loosened setting, an approved
/// install script).
pub const ACCEPT_HINT: &str = "Restore it, or ask the user to accept this change.";

/// `report` without the findings the user accepted; a hint left alone (`hints`: the lines that
/// say what to do about the findings above them) goes too.
pub fn filter(ctx: &BuiltinCtx, mut report: Report, hints: &[&str]) -> Report {
    let is_hint = |f: &forge_core::Finding| {
        f.path.is_none() && (f.message == ACCEPT_HINT || hints.contains(&f.message.as_str()))
    };
    report
        .findings
        .retain(|f| is_hint(f) || !accepts(&ctx.accepted, f));
    // the hint is for accepting something that is still reported
    if report.findings.iter().all(is_hint) {
        report.findings.clear();
    }
    report
}

/// Whether an accepted change covers a finding ([`forge_core::builtin::accepts`]): an entry
/// holding its text too, and the public-API helpers' earlier acceptance sentence, as the helpers
/// these extensions were ported from accepted them.
pub fn accepts(accepted: &[String], f: &forge_core::Finding) -> bool {
    let text = f.agent_text();
    let loose = forge_core::builtin::Loose {
        message: false,
        contains: true,
    };
    accepted.iter().any(|a| {
        let a = a.replace(
            "; a removal intended for a major version is accepted in forge.yaml (accept)",
            "; if the removal is intended for a major version, ask the user to accept this change",
        );
        forge_core::builtin::accepts(&a, &text, &f.message, f.path.as_deref(), loose)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::Finding;

    fn holds(entry: &str, f: &Finding) -> bool {
        accepts(&[entry.to_owned()], f)
    }

    #[test]
    fn earlier_accept_forms_still_hold() {
        let f = Finding::error("x/new-deps", "adds left-pad").at("package.json", Some(4));
        for a in [
            "package.json:4 adds left-pad",
            "package.json: adds left-pad",
            "package.json:0 adds left-pad",
            "accepted: package.json:4 adds left-pad (reviewed)",
        ] {
            assert!(holds(a, &f), "{a}");
        }
        let whole = Finding::error("x/new-deps", "adds left-pad").at("package.json", None);
        assert!(holds("package.json:0 adds left-pad", &whole));
        let api = Finding::error(
            "x/public-api",
            "removes f; if the removal is intended for a major version, ask the user to accept this change",
        );
        assert!(holds(
            "removes f; a removal intended for a major version is accepted in forge.yaml (accept)",
            &api
        ));
    }

    #[test]
    fn the_bare_message_does_not_hold() {
        let f = Finding::error("x/new-deps", "adds left-pad").at("package.json", Some(4));
        for a in [
            "adds left-pad",
            "web/package.json: adds left-pad",
            "web/package.json:0 adds left-pad",
        ] {
            assert!(!holds(a, &f), "{a}");
        }
    }
}
