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
        .retain(|f| is_hint(f) || !accepts(&ctx.accepted, &f.agent_text()));
    // the hint is for accepting something that is still reported
    if report.findings.iter().all(is_hint) {
        report.findings.clear();
    }
    report
}

/// Whether an accepted change covers a finding's text. An accept entry holds the finding as it
/// was reported, and may hold it in an older form: `path:0 message` for a finding about a file
/// as a whole, the acceptance sentence of the earlier helpers; it was matched as a part of the
/// entry, which stays true.
pub fn accepts(accepted: &[String], text: &str) -> bool {
    accepted.iter().any(|a| {
        a == text || a.contains(text) || {
            let n = regex::Regex::new(r"^(\S+):0 ")
                .map(|re| re.replace(a, "$1 ").into_owned())
                .unwrap_or_else(|_| a.clone())
                .replace(
                    "; a removal intended for a major version is accepted in forge.yaml (accept)",
                    "; if the removal is intended for a major version, ask the user to accept this change",
                );
            n == text
        }
    })
}
