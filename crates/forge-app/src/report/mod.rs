//! The one report model behind `forge status`, `forge explain` and `forge diff` (11.17–11.24): built once per
//! command ([`build`]), rendered as text or JSON from one list of sections ([`Section`]), so a section the text
//! shows the JSON holds under the same name, and the reverse (11.18).

pub(crate) mod sources;
mod text;

pub(crate) use text::{diff_text, note_lines};

use forge_core::output::Note;
use forge_tools::audit::AuditStatus;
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
    /// Its audit's status, for a `tool` enforcement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<&'static str>,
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
    /// Why this person leaves it out, when their own file says `off` (07.21).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
}

/// An item and a reason (`off`, `not_applicable`, inactive capabilities).
#[derive(Debug, Clone, Serialize)]
pub struct WhyLine {
    /// The item.
    pub id: String,
    /// Why.
    pub why: String,
}

/// One accept entry of `accepted`, as `forge.yaml` writes it (07.29).
#[derive(Debug, Clone, Serialize)]
pub struct AcceptedLine {
    /// The rule whose findings it holds.
    pub rule: String,
    /// The files it holds them in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The message it holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Why.
    pub reason: String,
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

/// `capabilities`.
#[derive(Debug, Clone, Serialize)]
pub struct CapabilitiesSection {
    /// `on`, or why the selector is not asked here.
    pub selector: String,
    /// The active capabilities.
    pub active: Vec<CapabilityLine>,
    /// The inactive ones, with why.
    pub inactive: Vec<WhyLine>,
}

/// One active catalogue of `catalogues` (05.105).
#[derive(Debug, Clone, Serialize)]
pub struct CatalogueLine {
    /// Its id.
    pub id: String,
    /// `project` or `inherited`.
    pub reach: &'static str,
    /// Its entries in the repository.
    pub entries: usize,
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
    pub notes: Vec<Note>,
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
    /// Its status, with why when it is not satisfied.
    #[serde(flatten)]
    pub status: AuditStatus,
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
    /// Each unit's environment, or that it has none (03.70).
    pub environments: Vec<String>,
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

/// One named state of `progress` (11.45).
#[derive(Debug, Clone, Serialize)]
pub struct ProgressLine {
    /// Its name.
    pub state: &'static str,
    /// Whether it holds.
    pub holds: bool,
    /// Why not, when it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// One move of `moves` (05.107).
#[derive(Debug, Clone, Serialize)]
pub struct MoveLine {
    /// The move's capability.
    pub id: String,
    /// What the project is on.
    pub from: String,
    /// What Forge prefers.
    pub to: String,
    /// Whether it is open or declined.
    #[serde(flatten)]
    pub state: MoveState,
}

/// Where a move stands.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum MoveState {
    /// Open: its capability is active.
    Open {
        /// The name `claude-forge use` takes for its guide (05.57).
        #[serde(skip)]
        name: String,
    },
    /// Decided `off`.
    Declined {
        /// The reason given.
        why: String,
    },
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
    /// `progress`: the named states (11.45).
    Progress(Vec<ProgressLine>),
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
    /// `accepted`.
    Accepted(Vec<AcceptedLine>),
    /// `not_applicable`.
    NotApplicable(Vec<WhyLine>),
    /// `capabilities`.
    Capabilities(CapabilitiesSection),
    /// `catalogues`: only when one is active.
    Catalogues(Vec<CatalogueLine>),
    /// `moves`.
    Moves(Vec<MoveLine>),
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

fn keep<T: Clone>(v: &[T], f: impl Fn(&T) -> bool) -> Vec<T> {
    v.iter().filter(|x| f(x)).cloned().collect()
}

impl Section {
    /// Only its entries about an item (`is` says which ids are), for `forge explain` (11.21), and the version
    /// launcher's note (11.8). `None`: the section is not about items, or has no entry about this one.
    fn about(&self, item: &str, is: impl Fn(&str) -> bool, launcher: Option<&Note>) -> Option<Section> {
        let s = match self {
            Section::Packs(v) => Section::Packs(keep(v, |p| is(p.id()) || forge_core::ids::within(item, p.id()))),
            Section::Rules(v) => Section::Rules(keep(v, |x| is(&x.id))),
            Section::Undecided(v) => Section::Undecided(keep(v, |x| is(x))),
            Section::Personal(v) => Section::Personal(keep(v, |x| is(&x.id))),
            Section::Off(v) => Section::Off(keep(v, |x| is(&x.id))),
            Section::Accepted(v) => Section::Accepted(keep(v, |x| is(&x.rule))),
            Section::NotApplicable(v) => Section::NotApplicable(keep(v, |x| is(&x.id))),
            Section::Capabilities(c) => Section::Capabilities(CapabilitiesSection {
                selector: c.selector.clone(),
                active: keep(&c.active, |x| is(&x.id)),
                inactive: keep(&c.inactive, |x| is(&x.id)),
            }),
            Section::Catalogues(v) => Section::Catalogues(keep(v, |x| is(&x.id))),
            Section::Setups(s) => Section::Setups(SetupsSection {
                open: keep(&s.open, |x| is(&x.id)),
                notes: keep(&s.notes, |x| x.starts_with(item)),
            }),
            Section::Audits(v) => Section::Audits(keep(v, |x| is(&x.rule))),
            Section::Moves(v) => Section::Moves(keep(v, |x| is(&x.id))),
            Section::Notes(v) => Section::Notes(keep(v, |n| {
                n.about.as_ref().is_some_and(|s| is(s.as_str())) || launcher.is_some_and(|l| l == n)
            })),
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
    /// Its count of active rules not enforced here (`counts`).
    pub fn not_enforced(&self) -> usize {
        self.0
            .iter()
            .find_map(|s| match s {
                Section::Counts(c) => Some(c.not_enforced),
                _ => None,
            })
            .unwrap_or(0)
    }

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
    /// `forge explain` (11.21). A pack's entries include its items'; the version launcher's note stays (11.8).
    pub fn about(&self, item: &str, launcher: Option<&Note>) -> Report {
        let is = |id: &str| forge_core::ids::within(id, item);
        Report(self.0.iter().filter_map(|s| s.about(item, is, launcher)).collect())
    }
}
