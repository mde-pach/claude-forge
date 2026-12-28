//! The report as text (11.20): each section under its heading, a list one entry a line.

use std::fmt::Write as _;

use forge_core::output::Note;
use forge_core::{PROGRAM, use_command};

use super::{
    AcceptedLine, AuditLine, CapabilityLine, EnforcementLine, ForgeLine, MissingTool, MoveState, PackLine, PinLine,
    RoleLine, RuleLine, Section, ServerLine, ToolsSection, WhyLine,
};

pub(super) fn heading_list(out: &mut String, heading: &str, lines: impl IntoIterator<Item = String>) {
    let lines: Vec<String> = lines.into_iter().collect();
    if lines.is_empty() {
        let _ = writeln!(out, "{heading}: none");
    } else {
        let _ = writeln!(out, "{heading}:");
        for l in lines {
            for (i, part) in l.lines().enumerate() {
                let indent = if i == 0 { "  " } else { "    " };
                let _ = writeln!(out, "{indent}{part}");
            }
        }
    }
}

/// `forge diff`'s text (11.23): each change as a unified diff of its file, then `Drift: none`, or `Drift:` and one
/// line each.
pub(crate) fn diff_text(diffs: impl IntoIterator<Item = String>, drift: impl IntoIterator<Item = String>) -> String {
    let mut out: String = diffs.into_iter().collect();
    heading_list(&mut out, "Drift", drift);
    out
}

fn why_lines(lines: &[WhyLine]) -> impl Iterator<Item = String> + '_ {
    lines.iter().map(|o| format!("{}: {}", o.id, o.why))
}

/// A note as a report prints it (11.25, 11.40): `<about>: <text>`, then its next step on the line under it,
/// `  next: …`. The one form of a note in `forge check`, `forge status` and `forge explain`.
fn note_text(n: &Note) -> String {
    let next = n.next.as_ref().map(|step| format!("\n  {step}")).unwrap_or_default();
    format!("{n}{next}")
}

/// A note of a `Notes:` list, indented under it.
pub(crate) fn note_lines(out: &mut String, n: &Note) {
    note_text(n).lines().for_each(|l| {
        let _ = writeln!(out, "  {l}");
    });
}

/// `line`, then each of `under` below it.
fn with_lines(line: String, under: impl IntoIterator<Item = String>) -> String {
    under.into_iter().fold(line, |l, n| format!("{l}\n{n}"))
}

impl ForgeLine {
    fn text(&self, out: &mut String) {
        let _ = writeln!(out, "forge {}: {} level, {}", self.version, self.level, self.base);
        match &self.applied_with {
            Some(v) => {
                let _ = writeln!(out, "applied with forge {v}");
            }
            None => {
                let _ = writeln!(out, "not applied yet (run {PROGRAM} apply)");
            }
        }
    }
}

impl PackLine {
    fn text(&self) -> String {
        match self {
            PackLine::Active { id, reasons } => format!("{id} ({})", reasons.join("; ")),
            PackLine::Inactive { id, why, .. } => format!("{id}: not active ({why})"),
        }
    }
}

impl EnforcementLine {
    fn text(&self) -> String {
        let state = self.why.as_ref().map_or_else(|| "enforced".to_owned(), |why| format!("not enforced ({why})"));
        let audit = self.audit.as_ref().map(|a| format!("; audit {a}")).unwrap_or_default();
        format!("{}: {state}{audit}", self.kind)
    }
}

impl RuleLine {
    fn text(&self) -> String {
        let mut s = format!("{} ({})", self.id, self.decision);
        if let Some(by) = &self.overridden_by {
            let _ = write!(s, ", overridden by {by}");
        }
        if !self.replaces.is_empty() {
            let _ = write!(s, ", replaces {}", self.replaces.join(", "));
        }
        if !self.replaced_by.is_empty() {
            let _ = write!(s, ", replaced by {}", self.replaced_by.join(", "));
        }
        if let Some(d) = &self.deferred {
            let _ = write!(s, ", {d}");
        }
        with_lines(s, self.enforcements.iter().map(EnforcementLine::text))
    }
}

impl AcceptedLine {
    fn text(&self) -> String {
        let held = [&self.files, &self.text].into_iter().flatten().cloned().collect::<Vec<_>>().join(", ");
        format!("{} ({held}): {}", self.rule, self.reason)
    }
}

impl CapabilityLine {
    fn text(&self) -> String {
        format!(
            "{} ({}): selected {} of {}, loaded {}",
            self.id, self.delivery, self.selected, self.decided, self.loaded
        )
    }
}

impl RoleLine {
    fn text(&self) -> String {
        let pats: Vec<String> = self.patterns.iter().map(|p| format!("{} ({})", p.pattern, p.from)).collect();
        let empty = if self.empty { "; matches no file here" } else { "" };
        with_lines(format!("{}: {}{empty}", self.role, pats.join(", ")), self.notes.iter().map(note_text))
    }
}

impl AuditLine {
    fn text(&self) -> String {
        let why = self.status.why().map(|w| format!(": {w}")).unwrap_or_default();
        format!("{} ({}): {}{why}", self.rule, self.tool, self.status.word())
    }
}

impl MissingTool {
    fn text(&self) -> String {
        let unit = if self.unit.is_empty() { String::new() } else { format!(" in {}", self.unit) };
        format!("{}{unit}: {}", self.tool, self.why)
    }
}

impl PinLine {
    fn text(&self) -> String {
        let (locked, forge) = (self.locked.as_deref().unwrap_or("none"), self.forge.as_deref().unwrap_or("none"));
        format!("{}: locked {locked}, this forge {forge}", self.tool)
    }
}

impl ServerLine {
    fn text(&self) -> String {
        let why = self.why.as_ref().map(|w| format!(" ({w})")).unwrap_or_default();
        with_lines(format!("{}: {}{why}", self.name, self.state), self.notes.iter().map(note_text))
    }
}

impl ToolsSection {
    fn text(&self, out: &mut String) {
        heading_list(out, "Missing tools", self.missing.iter().map(MissingTool::text));
        heading_list(out, "Environments", self.environments.iter().cloned());
        heading_list(out, "Tool versions", self.versions.iter().cloned());
        if self.pins.is_empty() {
            out.push_str("Tool pins: as this Forge pins them\n");
        } else {
            heading_list(out, "Tool pins", self.pins.iter().map(PinLine::text));
        }
        if !self.replaced_tools.is_empty() {
            let replaced = self.replaced_tools.iter().map(|r| format!("{}: replaced by {}", r.tool, r.file));
            heading_list(out, "Replaced tools", replaced);
        }
    }
}

impl Section {
    /// The section as text, under its heading.
    pub(super) fn text(&self, out: &mut String) {
        match self {
            Section::Forge(f) => f.text(out),
            Section::Counts(c) => {
                let (a, e, n) = (c.active, c.enforced, c.not_enforced);
                let _ = writeln!(out, "Rules: {a} active, {e} enforced here, {n} not enforced here");
            }
            Section::Progress(states) => {
                let holding = states.iter().filter(|p| p.holds).count();
                let _ = writeln!(out, "Recommended setup: {holding} of {} hold", states.len());
                for p in states {
                    let _ = match &p.why {
                        None => writeln!(out, "  ✓ {}", p.state),
                        Some(why) => writeln!(out, "  ○ {}: {why}", p.state),
                    };
                }
            }
            Section::Moves(moves) => heading_list(
                out,
                "Moves",
                moves.iter().map(|m| match &m.state {
                    MoveState::Open { name } => format!("{} → {} ({})", m.from, m.to, use_command(name)),
                    MoveState::Declined { why } => format!("{} → {}: declined: {why}", m.from, m.to),
                }),
            ),
            Section::Packs(packs) => heading_list(out, "Packs", packs.iter().map(PackLine::text)),
            Section::Rules(rules) => heading_list(out, "Rules", rules.iter().map(RuleLine::text)),
            Section::Undecided(ids) => heading_list(out, "Undecided", ids.iter().cloned()),
            Section::Personal(lines) => heading_list(
                out,
                "Personal",
                lines.iter().map(|p| match &p.off {
                    Some(reason) => format!("{} (off: {reason})", p.id),
                    None if p.taken => format!("{} (taken)", p.id),
                    None => p.id.clone(),
                }),
            ),
            Section::Off(lines) => heading_list(out, "Off", why_lines(lines)),
            Section::Accepted(entries) => heading_list(out, "Accepted", entries.iter().map(AcceptedLine::text)),
            Section::NotApplicable(lines) => heading_list(out, "Not applicable here", why_lines(lines)),
            Section::Capabilities(c) => {
                let inactive = c.inactive.iter().map(|i| format!("{}: not active ({})", i.id, i.why));
                let lines = c.active.iter().map(CapabilityLine::text).chain(inactive);
                heading_list(out, &format!("Capabilities ({})", c.selector), lines);
            }
            Section::Catalogues(v) => heading_list(
                out,
                "Catalogues",
                v.iter().map(|c| format!("{} ({}): {} entries", c.id, c.reach, c.entries)),
            ),
            Section::Setups(s) if s.open.is_empty() && s.notes.is_empty() => out.push_str("Setups: complete\n"),
            Section::Setups(s) => heading_list(
                out,
                &format!("Setups ({PROGRAM} apply proposes them)"),
                why_lines(&s.open).chain(s.notes.iter().cloned()),
            ),
            Section::Roles(roles) => heading_list(out, "Roles", roles.iter().map(RoleLine::text)),
            Section::Audits(audits) => heading_list(out, "Audits", audits.iter().map(AuditLine::text)),
            Section::Tools(t) => t.text(out),
            Section::Servers(servers) => heading_list(out, "Servers", servers.iter().map(ServerLine::text)),
            Section::CommitCheck(c) => {
                let _ = writeln!(out, "Commit check: {}", c.state);
            }
            Section::Ci(lines) => heading_list(out, "CI", lines.iter().cloned()),
            Section::Changes(changes) => {
                let _ = writeln!(out, "{} file(s) differ from what apply would write ({PROGRAM} diff)", changes.len());
            }
            Section::Drift(drift) => out.push_str(&diff_text([], drift.iter().cloned())),
            Section::Notes(notes) if notes.is_empty() => out.push_str("Notes: none\n"),
            Section::Notes(notes) => {
                out.push_str("Notes:\n");
                notes.iter().for_each(|n| note_lines(out, n));
            }
        }
    }
}
