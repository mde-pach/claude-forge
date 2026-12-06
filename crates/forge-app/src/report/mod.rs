//! The one report model behind `forge status`, `forge explain` and `forge diff` (11.17–11.24): built once per
//! command ([`build`]), rendered as text or JSON from one table of sections ([`SectionKey`]), so a section the text
//! shows the JSON holds under the same name, and the reverse (11.18).

pub(crate) mod build;
pub(crate) mod unified;

use std::fmt::Write as _;

use forge_core::output::Note;
use serde::Serialize;
use serde_json::{Map, Value};

/// The report's sections, in the order of 11's section table: the text heading and the JSON key of each come from
/// here alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SectionKey {
    /// `forge`.
    Forge,
    /// `counts`.
    Counts,
    /// `packs`.
    Packs,
    /// `rules`.
    Rules,
    /// `undecided`.
    Undecided,
    /// `personal`.
    Personal,
    /// `off`.
    Off,
    /// `not_applicable`.
    NotApplicable,
    /// `capabilities`.
    Capabilities,
    /// `setups`.
    Setups,
    /// `roles`.
    Roles,
    /// `audits`.
    Audits,
    /// `tools`.
    Tools,
    /// `servers`.
    Servers,
    /// `commit_check`.
    CommitCheck,
    /// `ci`.
    Ci,
    /// `changes`.
    Changes,
    /// `drift`.
    Drift,
    /// `notes`.
    Notes,
}

impl SectionKey {
    /// Every section, in report order (11.19).
    pub const ALL: [SectionKey; 19] = [
        SectionKey::Forge,
        SectionKey::Counts,
        SectionKey::Packs,
        SectionKey::Rules,
        SectionKey::Undecided,
        SectionKey::Personal,
        SectionKey::Off,
        SectionKey::NotApplicable,
        SectionKey::Capabilities,
        SectionKey::Setups,
        SectionKey::Roles,
        SectionKey::Audits,
        SectionKey::Tools,
        SectionKey::Servers,
        SectionKey::CommitCheck,
        SectionKey::Ci,
        SectionKey::Changes,
        SectionKey::Drift,
        SectionKey::Notes,
    ];

    /// The sections `forge diff` renders (11.23).
    pub const DIFF: [SectionKey; 2] = [SectionKey::Changes, SectionKey::Drift];

    /// Its JSON key.
    pub fn key(self) -> &'static str {
        match self {
            SectionKey::Forge => "forge",
            SectionKey::Counts => "counts",
            SectionKey::Packs => "packs",
            SectionKey::Rules => "rules",
            SectionKey::Undecided => "undecided",
            SectionKey::Personal => "personal",
            SectionKey::Off => "off",
            SectionKey::NotApplicable => "not_applicable",
            SectionKey::Capabilities => "capabilities",
            SectionKey::Setups => "setups",
            SectionKey::Roles => "roles",
            SectionKey::Audits => "audits",
            SectionKey::Tools => "tools",
            SectionKey::Servers => "servers",
            SectionKey::CommitCheck => "commit_check",
            SectionKey::Ci => "ci",
            SectionKey::Changes => "changes",
            SectionKey::Drift => "drift",
            SectionKey::Notes => "notes",
        }
    }
}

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
    /// `available`, or why not.
    pub available: String,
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

/// The report of one level (11.17).
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    /// `forge`.
    pub forge: ForgeLine,
    /// `counts`.
    pub counts: Counts,
    /// `packs`.
    pub packs: Vec<PackLine>,
    /// `rules`.
    pub rules: Vec<RuleLine>,
    /// `undecided`.
    pub undecided: Vec<String>,
    /// `personal`.
    pub personal: Vec<PersonalLine>,
    /// `off`.
    pub off: Vec<WhyLine>,
    /// `not_applicable`.
    pub not_applicable: Vec<WhyLine>,
    /// `capabilities`.
    pub capabilities: Option<CapabilitiesSection>,
    /// `setups`.
    pub setups: SetupsSection,
    /// `roles`.
    pub roles: Vec<RoleLine>,
    /// `audits`.
    pub audits: Vec<AuditLine>,
    /// `tools`.
    pub tools: ToolsSection,
    /// `servers`.
    pub servers: Vec<ServerLine>,
    /// `commit_check`.
    pub commit_check: CommitCheck,
    /// `ci`.
    pub ci: Vec<String>,
    /// `changes`.
    pub changes: Vec<ChangeLine>,
    /// `drift`.
    pub drift: Vec<String>,
    /// `notes`.
    pub notes: Vec<Note>,
}

fn val<T: Serialize + ?Sized>(x: &T) -> Value {
    serde_json::to_value(x).unwrap_or(Value::Null)
}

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

/// The `drift` section's text: `Drift: none`, or `Drift:` and one line each.
pub(crate) fn drift_text(drift: &[String]) -> String {
    let mut out = String::new();
    heading_list(&mut out, "Drift", drift.iter().cloned());
    out
}

impl Report {
    /// Whether the report holds `key`: `capabilities` is left out when no capability is active (11.19).
    pub fn holds(&self, key: SectionKey) -> bool {
        key != SectionKey::Capabilities || self.capabilities.is_some()
    }

    /// Whether `key` has nothing to say (what `forge explain` leaves out).
    pub fn is_empty(&self, key: SectionKey) -> bool {
        match key {
            SectionKey::Forge | SectionKey::Counts | SectionKey::CommitCheck | SectionKey::Ci => {
                false
            }
            SectionKey::Packs => self.packs.is_empty(),
            SectionKey::Rules => self.rules.is_empty(),
            SectionKey::Undecided => self.undecided.is_empty(),
            SectionKey::Personal => self.personal.is_empty(),
            SectionKey::Off => self.off.is_empty(),
            SectionKey::NotApplicable => self.not_applicable.is_empty(),
            SectionKey::Capabilities => self
                .capabilities
                .as_ref()
                .is_none_or(|c| c.active.is_empty() && c.inactive.is_empty()),
            SectionKey::Setups => self.setups.open.is_empty() && self.setups.notes.is_empty(),
            SectionKey::Roles => self.roles.is_empty(),
            SectionKey::Audits => self.audits.is_empty(),
            SectionKey::Tools => {
                self.tools.missing.is_empty()
                    && self.tools.versions.is_empty()
                    && self.tools.pins.is_empty()
                    && self.tools.replaced_tools.is_empty()
            }
            SectionKey::Servers => self.servers.is_empty(),
            SectionKey::Changes => self.changes.is_empty(),
            SectionKey::Drift => self.drift.is_empty(),
            SectionKey::Notes => self.notes.is_empty(),
        }
    }

    /// One section as JSON.
    fn json_of(&self, key: SectionKey) -> Value {
        match key {
            SectionKey::Forge => val(&self.forge),
            SectionKey::Counts => val(&self.counts),
            SectionKey::Packs => val(&self.packs),
            SectionKey::Rules => val(&self.rules),
            SectionKey::Undecided => val(&self.undecided),
            SectionKey::Personal => val(&self.personal),
            SectionKey::Off => val(&self.off),
            SectionKey::NotApplicable => val(&self.not_applicable),
            SectionKey::Capabilities => val(&self.capabilities),
            SectionKey::Setups => val(&self.setups),
            SectionKey::Roles => val(&self.roles),
            SectionKey::Audits => val(&self.audits),
            SectionKey::Tools => val(&self.tools),
            SectionKey::Servers => val(&self.servers),
            SectionKey::CommitCheck => val(&self.commit_check),
            SectionKey::Ci => val(&self.ci),
            SectionKey::Changes => val(&self.changes),
            SectionKey::Drift => val(&self.drift),
            SectionKey::Notes => val(&self.notes),
        }
    }

    /// One section as text, under its heading.
    fn text_of(&self, key: SectionKey, out: &mut String) {
        match key {
            SectionKey::Forge => {
                let f = &self.forge;
                let _ = writeln!(out, "forge {}: {} level, {}", f.version, f.level, f.base);
                match &f.applied_with {
                    Some(v) => {
                        let _ = writeln!(out, "applied with forge {v}");
                    }
                    None => out.push_str("not applied yet (run forge apply)\n"),
                }
            }
            SectionKey::Counts => {
                let c = &self.counts;
                let _ = writeln!(
                    out,
                    "Rules: {} active, {} enforced here, {} not enforced here",
                    c.active, c.enforced, c.not_enforced
                );
            }
            SectionKey::Packs => heading_list(
                out,
                "Packs",
                self.packs.iter().map(|p| match p {
                    PackLine::Active { id, reasons } => format!("{id} ({})", reasons.join("; ")),
                    PackLine::Inactive { id, why, .. } => format!("{id}: not active ({why})"),
                }),
            ),
            SectionKey::Rules => heading_list(
                out,
                "Rules",
                self.rules.iter().map(|r| {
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
            SectionKey::Undecided => heading_list(out, "Undecided", self.undecided.iter().cloned()),
            SectionKey::Personal => heading_list(
                out,
                "Personal",
                self.personal.iter().map(|p| {
                    if p.taken {
                        format!("{} (taken)", p.id)
                    } else {
                        p.id.clone()
                    }
                }),
            ),
            SectionKey::Off => heading_list(
                out,
                "Off",
                self.off.iter().map(|o| format!("{}: {}", o.id, o.why)),
            ),
            SectionKey::NotApplicable => heading_list(
                out,
                "Not applicable here",
                self.not_applicable
                    .iter()
                    .map(|o| format!("{}: {}", o.id, o.why)),
            ),
            SectionKey::Capabilities => {
                if let Some(c) = &self.capabilities {
                    let lines = c
                        .active
                        .iter()
                        .map(|a| {
                            format!(
                                "{} ({}, {}): selected {} of {}, loaded {}",
                                a.id, a.delivery, a.available, a.selected, a.decided, a.loaded
                            )
                        })
                        .chain(
                            c.inactive
                                .iter()
                                .map(|i| format!("{}: not active ({})", i.id, i.why)),
                        );
                    heading_list(out, &format!("Capabilities ({})", c.selector), lines);
                }
            }
            SectionKey::Setups => {
                if self.setups.open.is_empty() && self.setups.notes.is_empty() {
                    out.push_str("Setups: complete\n");
                } else {
                    heading_list(
                        out,
                        "Setups (forge apply proposes them)",
                        self.setups
                            .open
                            .iter()
                            .map(|s| format!("{}: {}", s.id, s.why))
                            .chain(self.setups.notes.iter().cloned()),
                    );
                }
            }
            SectionKey::Roles => heading_list(
                out,
                "Roles",
                self.roles.iter().map(|r| {
                    let pats: Vec<String> = r
                        .patterns
                        .iter()
                        .map(|p| format!("{} ({})", p.pattern, p.from))
                        .collect();
                    let empty = if r.empty {
                        "; matches no file here"
                    } else {
                        ""
                    };
                    let mut line = format!("{}: {}{empty}", r.role, pats.join(", "));
                    for n in &r.notes {
                        line.push_str(&format!("\n{n}"));
                    }
                    line
                }),
            ),
            SectionKey::Audits => heading_list(
                out,
                "Audits",
                self.audits.iter().map(|a| match &a.why {
                    Some(w) => format!("{} ({}): {}: {w}", a.rule, a.tool, a.status),
                    None => format!("{} ({}): {}", a.rule, a.tool, a.status),
                }),
            ),
            SectionKey::Tools => {
                let t = &self.tools;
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
                        t.replaced_tools
                            .iter()
                            .map(|r| format!("{}: replaced by {}", r.tool, r.file)),
                    );
                }
            }
            SectionKey::Servers => heading_list(
                out,
                "Servers",
                self.servers.iter().map(|s| {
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
            SectionKey::CommitCheck => {
                let _ = writeln!(out, "Commit check: {}", self.commit_check.state);
            }
            SectionKey::Ci => heading_list(out, "CI", self.ci.iter().cloned()),
            SectionKey::Changes => {
                let n = self.changes.len();
                let _ = writeln!(
                    out,
                    "{n} file(s) differ from what apply would write (forge diff)"
                );
            }
            SectionKey::Drift => out.push_str(&drift_text(&self.drift)),
            SectionKey::Notes => {
                heading_list(out, "Notes", self.notes.iter().map(ToString::to_string))
            }
        }
    }

    /// The sections `keys` as text, each under its heading (those the report does not hold left out).
    pub fn text(&self, keys: &[SectionKey]) -> String {
        let mut out = String::new();
        for k in keys.iter().copied().filter(|k| self.holds(*k)) {
            self.text_of(k, &mut out);
        }
        out
    }

    /// The sections `keys` as one JSON object, each under its key (those the report does not hold left out).
    pub fn json(&self, keys: &[SectionKey]) -> Value {
        let mut map = Map::new();
        for k in keys.iter().copied().filter(|k| self.holds(*k)) {
            map.insert(k.key().to_owned(), self.json_of(k));
        }
        Value::Object(map)
    }

    /// `forge diff`'s text (11.23): each change as a unified diff of its file, then the drift.
    pub fn diff_text(&self) -> String {
        let mut out = String::new();
        for c in &self.changes {
            out.push_str(&c.diff);
        }
        out.push_str(&drift_text(&self.drift));
        out
    }

    /// The whole report as `forge status` shows it: inactive bundled root packs left out (168).
    pub fn for_status(mut self) -> Report {
        self.packs.retain(|p| {
            !matches!(
                p,
                PackLine::Inactive {
                    explain_only: true,
                    ..
                }
            )
        });
        self
    }

    /// Keeps only the entries about `item` (a pack, rule, policy, capability or setup id): `forge explain`
    /// (11.21). A pack's entries include its items'.
    pub fn about(&self, item: &str) -> Report {
        let pack_prefix = format!("{item}/");
        let is = |id: &str| id == item || id.starts_with(&pack_prefix);
        let mut r = self.clone();
        r.packs
            .retain(|p| is(p.id()) || item.starts_with(&format!("{}/", p.id())));
        r.rules.retain(|x| is(&x.id));
        r.undecided.retain(|x| is(x));
        r.personal.retain(|x| is(&x.id));
        r.off.retain(|x| is(&x.id));
        r.not_applicable.retain(|x| is(&x.id));
        if let Some(c) = &mut r.capabilities {
            c.active.retain(|x| is(&x.id));
            c.inactive.retain(|x| is(&x.id));
        }
        r.setups.open.retain(|x| is(&x.id));
        r.setups.notes.retain(|x| x.starts_with(item));
        r.audits.retain(|x| is(&x.rule));
        r.roles.clear();
        r.tools = ToolsSection::default();
        r.servers.clear();
        r.changes.clear();
        r.drift.clear();
        r.notes
            .retain(|n| n.subject.as_ref().is_some_and(|s| is(s.as_str())));
        r
    }
}
