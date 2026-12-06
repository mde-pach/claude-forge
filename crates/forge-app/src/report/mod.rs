//! The one report model behind `forge status`, `forge explain` and `forge diff` (11.17–11.24): built once per
//! command ([`build`]), rendered as text or JSON from one list of sections ([`Section`]), so a section the text
//! shows the JSON holds under the same name, and the reverse (11.18).

pub(crate) mod build;
pub(crate) mod unified;

use std::fmt::Write as _;

use forge_core::output::Note;
use serde::Serialize;
use serde_json::{Map, Value};

/// `forge`: the version, the level, its base, and the Forge that applied it.
#[derive(Debug, Clone, Serialize)]
pub struct ForgeLine {
    /// This Forge's version.
    pub version: String,
    /// `project` or `user`.
    pub level: &'static str,
    /// The level's base directory.
    pub base: String,
    /// The version the shared record pins; `None`: not applied yet.
    pub applied_with: Option<String>,
}

/// `counts`.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Counts {
    /// Active rules.
    pub active: usize,
    /// Of them, enforced here (an enforcement in effect somewhere, its tools here).
    pub enforced: usize,
    /// Of them, not enforced here.
    pub not_enforced: usize,
}

/// One pack of `packs`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum PackLine {
    /// Active, and why.
    Active {
        /// The pack.
        id: String,
        /// Its causes.
        reasons: Vec<String>,
    },
    /// Not active, and why (removed by `forge.yaml`, or a child whose parent is active).
    Inactive {
        /// The pack.
        id: String,
        /// Why.
        why: String,
        /// An inactive bundled root pack: shown by `forge explain` only (168).
        #[serde(skip)]
        explain_only: bool,
    },
}

impl PackLine {
    fn id(&self) -> &str {
        match self {
            PackLine::Active { id, .. } | PackLine::Inactive { id, .. } => id,
        }
    }
}

/// One enforcement of a rule.
#[derive(Debug, Clone, Serialize)]
pub struct EnforcementLine {
    /// Its kind (`grep`, `tool ruff`, `run`, …).
    pub kind: String,
    /// Whether it is enforced here.
    pub enforced: bool,
    /// Why not, when not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Its audit, for a `tool` enforcement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<String>,
}

/// One rule or policy of `rules`.
#[derive(Debug, Clone, Serialize)]
pub struct RuleLine {
    /// Its id.
    pub id: String,
    /// `rule` or `policy`.
    pub kind: &'static str,
    /// `bundled` or `project`.
    pub origin: &'static str,
    /// Its decision as `forge.yaml` gives it (`project`, `undecided`, `personal`, `off`).
    pub decision: String,
    /// The units it is active in (`""`: the root).
    pub units: Vec<String>,
    /// Its enforcements.
    pub enforcements: Vec<EnforcementLine>,
    /// The items it replaces.
    pub replaces: Vec<String>,
    /// The items replacing it somewhere.
    pub replaced_by: Vec<String>,
    /// The project file overriding the bundled one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overridden_by: Option<String>,
    /// Its condition's atoms left to the run, and how this machine judges them (03.13, 03.34).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deferred: Option<String>,
}

/// One item of `personal`.
#[derive(Debug, Clone, Serialize)]
pub struct PersonalLine {
    /// The item.
    pub id: String,
    /// Whether this person takes it.
    pub taken: bool,
}

/// An item and a reason (`off`, `not_applicable`, inactive capabilities).
#[derive(Debug, Clone, Serialize)]
pub struct WhyLine {
    /// The item.
    pub id: String,
    /// Why.
    pub why: String,
}

/// One active capability of `capabilities`.
#[derive(Debug, Clone, Serialize)]
pub struct CapabilityLine {
    /// Its id.
    pub id: String,
    /// `inject` or `on-demand`.
    pub delivery: &'static str,
    /// Triggers it was selected at.
    pub selected: u64,
    /// Triggers the selector decided on it at.
    pub decided: u64,
    /// Loads by the agent.
    pub loaded: u64,
}

/// `capabilities` (left out when no capability is active, 11.19).
#[derive(Debug, Clone, Serialize)]
pub struct CapabilitiesSection {
    /// `on`, or why the selector is not asked here.
    pub selector: String,
    /// The active capabilities.
    pub active: Vec<CapabilityLine>,
    /// The inactive ones, with why.
    pub inactive: Vec<WhyLine>,
}

/// `setups`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SetupsSection {
    /// The open setups: `<id>: <what>`.
    pub open: Vec<WhyLine>,
    /// The `config` notes of declined include setups (05.90).
    pub notes: Vec<String>,
}

/// One effective pattern of a role.
#[derive(Debug, Clone, Serialize)]
pub struct RolePatternLine {
    /// The glob (with `!` when it removes).
    pub pattern: String,
    /// Where it comes from (`pack`, a tool config's path, `forge.yaml`).
    pub from: String,
}

/// One role of `roles`.
#[derive(Debug, Clone, Serialize)]
pub struct RoleLine {
    /// The role.
    pub role: String,
    /// Whether it matches no file here.
    pub empty: bool,
    /// What reading its config values said (a value outside the repository, 03.47).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Its effective patterns.
    pub patterns: Vec<RolePatternLine>,
}

/// One audited enforcement of `audits`.
#[derive(Debug, Clone, Serialize)]
pub struct AuditLine {
    /// The rule.
    pub rule: String,
    /// The tool.
    pub tool: String,
    /// `satisfied`, `unsatisfied`, `skipped` or `unavailable`.
    pub status: &'static str,
    /// Why, when not satisfied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// A tool missing here.
#[derive(Debug, Clone, Serialize)]
pub struct MissingTool {
    /// The tool.
    pub tool: String,
    /// The unit (`""`: the root).
    pub unit: String,
    /// Why.
    pub why: String,
}

/// A tool pin: what the lock records and what this Forge pins.
#[derive(Debug, Clone, Serialize)]
pub struct PinLine {
    /// The tool.
    pub tool: String,
    /// The version the lock records, if any.
    pub locked: Option<String>,
    /// The version this Forge pins, if any.
    pub forge: Option<String>,
}

/// `tools`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ToolsSection {
    /// Tools active enforcements need that are not here.
    pub missing: Vec<MissingTool>,
    /// What an installed release cannot do.
    pub versions: Vec<String>,
    /// Pins that differ between the lock and this Forge.
    pub pins: Vec<PinLine>,
    /// Bundled tools a project file replaces (186).
    pub replaced_tools: Vec<ReplacedTool>,
}

/// A bundled tool a project tool file replaces whole (02.24, 186).
#[derive(Debug, Clone, Serialize)]
pub struct ReplacedTool {
    /// The tool.
    pub tool: String,
    /// The project file replacing it.
    pub file: String,
}

/// One server of `servers`.
#[derive(Debug, Clone, Serialize)]
pub struct ServerLine {
    /// Its name.
    pub name: String,
    /// Its state (06.114).
    pub state: &'static str,
    /// Why, for a failed or given-up server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What its supervision said for the person (06.118).
    pub notes: Vec<Note>,
}

/// `commit_check`.
#[derive(Debug, Clone, Serialize)]
pub struct CommitCheck {
    /// Whether it is installed.
    pub installed: bool,
    /// Where, or why not and how to install it.
    pub state: String,
}

/// One change of `changes`.
#[derive(Debug, Clone, Serialize)]
pub struct ChangeLine {
    /// The file.
    pub path: String,
    /// What Forge may do there.
    pub ownership: &'static str,
    /// What the change does.
    pub kind: String,
    /// Its unified diff.
    pub diff: String,
}

/// One section of the report, in the order of 11's section table. Its JSON key is the variant's name; its text
/// heading is in [`Section::text`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// `forge`.
    Forge(ForgeLine),
    /// `counts`.
    Counts(Counts),
    /// `packs`.
    Packs(Vec<PackLine>),
    /// `rules`.
    Rules(Vec<RuleLine>),
    /// `undecided`.
    Undecided(Vec<String>),
    /// `personal`.
    Personal(Vec<PersonalLine>),
    /// `off`.
    Off(Vec<WhyLine>),
    /// `not_applicable`.
    NotApplicable(Vec<WhyLine>),
    /// `capabilities` (left out when no capability is active, 11.19).
    Capabilities(CapabilitiesSection),
    /// `setups`.
    Setups(SetupsSection),
    /// `roles`.
    Roles(Vec<RoleLine>),
    /// `audits`.
    Audits(Vec<AuditLine>),
    /// `tools`.
    Tools(ToolsSection),
    /// `servers`.
    Servers(Vec<ServerLine>),
    /// `commit_check`.
    CommitCheck(CommitCheck),
    /// `ci`.
    Ci(Vec<String>),
    /// `changes`.
    Changes(Vec<ChangeLine>),
    /// `drift`.
    Drift(Vec<String>),
    /// `notes`.
    Notes(Vec<Note>),
}

/// The report of one level (11.17): its sections in order.
#[derive(Debug, Clone)]
pub struct Report(pub Vec<Section>);

fn heading_list(out: &mut String, heading: &str, lines: impl IntoIterator<Item = String>) {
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

fn keep<T: Clone>(v: &[T], f: impl Fn(&T) -> bool) -> Vec<T> {
    v.iter().filter(|x| f(x)).cloned().collect()
}

impl Section {
    /// The section as text, under its heading.
    fn text(&self, out: &mut String) {
        match self {
            Section::Forge(f) => {
                let _ = writeln!(out, "forge {}: {} level, {}", f.version, f.level, f.base);
                match &f.applied_with {
                    Some(v) => {
                        let _ = writeln!(out, "applied with forge {v}");
                    }
                    None => out.push_str("not applied yet (run forge apply)\n"),
                }
            }
            Section::Counts(c) => {
                let _ = writeln!(
                    out,
                    "Rules: {} active, {} enforced here, {} not enforced here",
                    c.active, c.enforced, c.not_enforced
                );
            }
            Section::Packs(packs) => heading_list(
                out,
                "Packs",
                packs.iter().map(|p| match p {
                    PackLine::Active { id, reasons } => format!("{id} ({})", reasons.join("; ")),
                    PackLine::Inactive { id, why, .. } => format!("{id}: not active ({why})"),
                }),
            ),
            Section::Rules(rules) => heading_list(
                out,
                "Rules",
                rules.iter().map(|r| {
                    let mut s = format!("{} ({})", r.id, r.decision);
                    if let Some(by) = &r.overridden_by {
                        let _ = write!(s, ", overridden by {by}");
                    }
                    if !r.replaces.is_empty() {
                        let _ = write!(s, ", replaces {}", r.replaces.join(", "));
                    }
                    if !r.replaced_by.is_empty() {
                        let _ = write!(s, ", replaced by {}", r.replaced_by.join(", "));
                    }
                    if let Some(d) = &r.deferred {
                        let _ = write!(s, ", {d}");
                    }
                    for e in &r.enforcements {
                        match &e.why {
                            None => {
                                let _ = write!(s, "\n{}: enforced", e.kind);
                            }
                            Some(why) => {
                                let _ = write!(s, "\n{}: not enforced ({why})", e.kind);
                            }
                        }
                        if let Some(a) = &e.audit {
                            let _ = write!(s, "; audit {a}");
                        }
                    }
                    s
                }),
            ),
            Section::Undecided(ids) => heading_list(out, "Undecided", ids.iter().cloned()),
            Section::Personal(lines) => heading_list(
                out,
                "Personal",
                lines.iter().map(|p| if p.taken { format!("{} (taken)", p.id) } else { p.id.clone() }),
            ),
            Section::Off(lines) => heading_list(out, "Off", why_lines(lines)),
            Section::NotApplicable(lines) => heading_list(out, "Not applicable here", why_lines(lines)),
            Section::Capabilities(c) => {
                let lines = c
                    .active
                    .iter()
                    .map(|a| {
                        format!(
                            "{} ({}): selected {} of {}, loaded {}",
                            a.id, a.delivery, a.selected, a.decided, a.loaded
                        )
                    })
                    .chain(c.inactive.iter().map(|i| format!("{}: not active ({})", i.id, i.why)));
                heading_list(out, &format!("Capabilities ({})", c.selector), lines);
            }
            Section::Setups(s) if s.open.is_empty() && s.notes.is_empty() => out.push_str("Setups: complete\n"),
            Section::Setups(s) => heading_list(
                out,
                "Setups (forge apply proposes them)",
                why_lines(&s.open).chain(s.notes.iter().cloned()),
            ),
            Section::Roles(roles) => heading_list(
                out,
                "Roles",
                roles.iter().map(|r| {
                    let pats: Vec<String> = r.patterns.iter().map(|p| format!("{} ({})", p.pattern, p.from)).collect();
                    let empty = if r.empty { "; matches no file here" } else { "" };
                    let mut line = format!("{}: {}{empty}", r.role, pats.join(", "));
                    for n in &r.notes {
                        line.push_str(&format!("\n{n}"));
                    }
                    line
                }),
            ),
            Section::Audits(audits) => heading_list(
                out,
                "Audits",
                audits.iter().map(|a| match &a.why {
                    Some(w) => format!("{} ({}): {}: {w}", a.rule, a.tool, a.status),
                    None => format!("{} ({}): {}", a.rule, a.tool, a.status),
                }),
            ),
            Section::Tools(t) => {
                heading_list(
                    out,
                    "Missing tools",
                    t.missing.iter().map(|m| {
                        if m.unit.is_empty() {
                            format!("{}: {}", m.tool, m.why)
                        } else {
                            format!("{} in {}: {}", m.tool, m.unit, m.why)
                        }
                    }),
                );
                heading_list(out, "Tool versions", t.versions.iter().cloned());
                if t.pins.is_empty() {
                    out.push_str("Tool pins: as this Forge pins them\n");
                } else {
                    heading_list(
                        out,
                        "Tool pins",
                        t.pins.iter().map(|p| {
                            format!(
                                "{}: locked {}, this forge {}",
                                p.tool,
                                p.locked.as_deref().unwrap_or("none"),
                                p.forge.as_deref().unwrap_or("none")
                            )
                        }),
                    );
                }
                if !t.replaced_tools.is_empty() {
                    heading_list(
                        out,
                        "Replaced tools",
                        t.replaced_tools.iter().map(|r| format!("{}: replaced by {}", r.tool, r.file)),
                    );
                }
            }
            Section::Servers(servers) => heading_list(
                out,
                "Servers",
                servers.iter().map(|s| {
                    let mut line = match &s.why {
                        Some(w) => format!("{}: {} ({w})", s.name, s.state),
                        None => format!("{}: {}", s.name, s.state),
                    };
                    for n in &s.notes {
                        line.push_str(&format!("\n{n}"));
                    }
                    line
                }),
            ),
            Section::CommitCheck(c) => {
                let _ = writeln!(out, "Commit check: {}", c.state);
            }
            Section::Ci(lines) => heading_list(out, "CI", lines.iter().cloned()),
            Section::Changes(changes) => {
                let _ = writeln!(out, "{} file(s) differ from what apply would write (forge diff)", changes.len());
            }
            Section::Drift(drift) => out.push_str(&diff_text([], drift.iter().cloned())),
            Section::Notes(notes) => heading_list(out, "Notes", notes.iter().map(ToString::to_string)),
        }
    }

    /// Only its entries about an item (`is` says which ids are), for `forge explain` (11.21). `None`: the section is
    /// not about items, or has no entry about this one.
    fn about(&self, item: &str, is: impl Fn(&str) -> bool) -> Option<Section> {
        let s = match self {
            Section::Packs(v) => Section::Packs(keep(v, |p| is(p.id()) || item.starts_with(&format!("{}/", p.id())))),
            Section::Rules(v) => Section::Rules(keep(v, |x| is(&x.id))),
            Section::Undecided(v) => Section::Undecided(keep(v, |x| is(x))),
            Section::Personal(v) => Section::Personal(keep(v, |x| is(&x.id))),
            Section::Off(v) => Section::Off(keep(v, |x| is(&x.id))),
            Section::NotApplicable(v) => Section::NotApplicable(keep(v, |x| is(&x.id))),
            Section::Capabilities(c) => Section::Capabilities(CapabilitiesSection {
                selector: c.selector.clone(),
                active: keep(&c.active, |x| is(&x.id)),
                inactive: keep(&c.inactive, |x| is(&x.id)),
            }),
            Section::Setups(s) => Section::Setups(SetupsSection {
                open: keep(&s.open, |x| is(&x.id)),
                notes: keep(&s.notes, |x| x.starts_with(item)),
            }),
            Section::Audits(v) => Section::Audits(keep(v, |x| is(&x.rule))),
            Section::Notes(v) => Section::Notes(keep(v, |n| n.subject.as_ref().is_some_and(|s| is(s.as_str())))),
            _ => return None,
        };
        // Empty when every list in it is: its JSON holds no item.
        let json = serde_json::to_value(&s).unwrap_or_default();
        let lists = json.as_object().and_then(|m| m.values().next()).map(|v| match v {
            Value::Object(fields) => fields.values().filter_map(Value::as_array).all(Vec::is_empty),
            other => other.as_array().is_none_or(Vec::is_empty),
        });
        (lists == Some(false)).then_some(s)
    }
}

impl Report {
    /// The sections as text, each under its heading.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.0.iter().for_each(|s| s.text(&mut out));
        out
    }

    /// The sections as one JSON object, each under its key.
    pub fn json(&self) -> Map<String, Value> {
        let mut map = Map::new();
        for s in &self.0 {
            if let Ok(Value::Object(m)) = serde_json::to_value(s) {
                map.extend(m);
            }
        }
        map
    }

    /// Only `forge diff`'s sections, `changes` and `drift` (11.23).
    pub fn diff(self) -> Report {
        Report(self.0.into_iter().filter(|s| matches!(s, Section::Changes(_) | Section::Drift(_))).collect())
    }

    /// The whole report as `forge status` shows it: inactive bundled root packs left out (168).
    pub fn for_status(mut self) -> Report {
        for s in &mut self.0 {
            if let Section::Packs(packs) = s {
                packs.retain(|p| !matches!(p, PackLine::Inactive { explain_only: true, .. }));
            }
        }
        self
    }

    /// Only the entries about `item` (a pack, rule, policy, capability or setup id), sections without one left out:
    /// `forge explain` (11.21). A pack's entries include its items'.
    pub fn about(&self, item: &str) -> Report {
        let pack_prefix = format!("{item}/");
        let is = |id: &str| id == item || id.starts_with(&pack_prefix);
        Report(self.0.iter().filter_map(|s| s.about(item, is)).collect())
    }
}
