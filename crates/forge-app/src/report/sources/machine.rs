//! What this machine has: capabilities, open setups, roles, servers, the commit check and CI.

use std::collections::BTreeSet;

use forge_apply::record::Recorded;
use forge_capabilities::{Capabilities, CapabilityLog, SelectorHere};
use forge_core::output::{Note, NoteKind};
use forge_project::model::{Inactivity, PersonSays, Placement, ProjectSays};
use forge_project::packs::model::values::Polarity;
use forge_services::server::ServerName;

use super::Sources;
use crate::catalogue::{Here, active};
use crate::report::{
    CapabilitiesSection, CapabilityLine, CatalogueLine, CommitCheck, MoveLine, MoveState, RoleLine, RolePatternLine,
    ServerLine, SetupsSection, WhyLine,
};

impl Sources<'_, '_> {
    /// Each active catalogue with its reach and entry count (05.105).
    pub(super) fn catalogues(&self) -> Vec<CatalogueLine> {
        let Some(root) = self.a.opened.root() else {
            return Vec::new();
        };
        let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
        active(self.plan())
            .into_iter()
            .map(|c| {
                let in_units = Here::active_in(self.plan(), c.catalogue);
                let here = Here { facts: self.plan().facts(), active: &in_units };
                CatalogueLine {
                    id: c.catalogue.id.to_string(),
                    reach: c.catalogue.reach.into(),
                    entries: here.count(c.catalogue, &read).unwrap_or(0),
                }
            })
            .collect()
    }

    /// The moves (05.107) whose capability is active (open) or decided `off` (declined); a move taken has none.
    pub(super) fn moves(&self) -> Vec<MoveLine> {
        let caps = Capabilities::gather(self.plan());
        self.plan()
            .capabilities()
            .filter_map(|c| {
                let (from, to) = c.capability.moves.clone()?;
                let state = match &c.binding.project {
                    ProjectSays::Off { reason, .. } => MoveState::Declined { why: reason.clone() },
                    _ => MoveState::Open { name: caps.get(&c.capability.offer.id)?.name.clone() },
                };
                Some(MoveLine { id: c.capability.offer.id.to_string(), from, to, state })
            })
            .collect()
    }

    pub(super) fn capabilities(&self) -> CapabilitiesSection {
        let caps = Capabilities::gather(self.plan());
        let world = self.a.level.ctx.world;
        let selector = match SelectorHere::of(world) {
            Ok(SelectorHere::On(_)) => "on".to_owned(),
            Ok(SelectorHere::Off(why)) => why.to_string(),
            Err(e) => e.to_string(),
        };
        let counts =
            self.a.opened.repo().and_then(|r| CapabilityLog::new(&world.home, r).counts().ok()).unwrap_or_default();
        let active = caps
            .active()
            .iter()
            .map(|a| {
                let c = counts.get(a.id()).copied().unwrap_or_default();
                CapabilityLine {
                    id: a.id().to_string(),
                    delivery: a.deliver().into(),
                    selected: c.selected,
                    decided: c.decided,
                    loaded: c.loaded,
                }
            })
            .collect();
        let inactive = self
            .plan()
            .capabilities()
            .filter(|c| caps.get(&c.capability.offer.id).is_none())
            .filter_map(|c| {
                let why = match (&c.placement, &c.binding.project, &c.binding.person) {
                    (_, ProjectSays::Off { reason, .. }, PersonSays::Leaves(_) | PersonSays::Silent) => {
                        format!("off: {reason}")
                    }
                    (Placement::Active { .. }, _, PersonSays::Leaves(reason)) => {
                        format!("personal, off: {reason}")
                    }
                    (Placement::Active { .. }, ..) => "personal, not taken".to_owned(),
                    (Placement::Inactive(Inactivity::PackInactive(_)), ..) => return None,
                    (Placement::Inactive(why), ..) => super::inactivity(why),
                };
                Some(WhyLine { id: c.capability.offer.id.to_string(), why })
            })
            .collect();
        CapabilitiesSection { selector, active, inactive }
    }

    pub(super) fn setups(&self) -> SetupsSection {
        let mut open: Vec<WhyLine> =
            self.a.setups.iter().map(|p| WhyLine { id: p.setup.to_string(), why: p.question() }).collect();
        // 05.73: an include the change set proposes is an open setup too.
        for (p, files) in self.a.prepared.changes.proposals() {
            if let forge_apply::Proposal::Include(setup) = p
                && !open.iter().any(|o| o.id == setup.to_string())
            {
                let files: Vec<String> = files.iter().map(ToString::to_string).collect();
                let why = format!("add forge's include to {}", files.join(", "));
                open.push(WhyLine { id: setup.to_string(), why });
            }
        }
        let notes = self
            .a
            .prepared
            .built
            .desired
            .includes
            .iter()
            .filter(|i| crate::pipeline::setup_off(self.plan(), self.a.level.decisions, &i.setup))
            .map(|i| {
                format!(
                    "{}: declined, so {}'s audit is unsatisfied for the rules that need {}'s include (config)",
                    i.setup, i.tool, i.file
                )
            })
            .collect();
        SetupsSection { open, notes }
    }

    pub(super) fn roles(&self) -> Vec<RoleLine> {
        let facts = self.plan().facts();
        let used: BTreeSet<String> =
            self.a.prepared.built.desired.meta.as_ref().map(|m| m.roles.keys().cloned().collect()).unwrap_or_default();
        facts
            .roles()
            .all()
            .filter(|r| used.contains(r.name().as_str()))
            .map(|r| RoleLine {
                role: r.name().to_string(),
                empty: facts.role_is_empty(r.name()),
                notes: r.notes().iter().map(|n| Note::new(NoteKind::Config, n.clone())).collect(),
                patterns: r
                    .patterns()
                    .iter()
                    .map(|p| RolePatternLine {
                        pattern: match p.pattern.polarity {
                            Polarity::Include => p.pattern.glob.to_string(),
                            Polarity::Exclude => format!("!{}", p.pattern.glob),
                        },
                        from: p.source.to_string(),
                    })
                    .collect(),
            })
            .collect()
    }

    pub(super) fn servers(&self) -> Vec<ServerLine> {
        if self.a.opened.root().is_none() {
            return Vec::new();
        }
        let runtime = self.a.opened.stages.project().runtime(self.a.level.ctx.exe);
        // The type service a check or a session starts (06.126).
        let mut names: Vec<ServerName> = Vec::new();
        if !self.plan().type_units(|_| true).is_empty() {
            names.push(ServerName::Types);
        }
        // The MCP servers the project has (06.119).
        for server in &self.a.servers {
            if let Ok(name) = forge_core::ids::PathComponent::parse(server.tool.id.as_str()) {
                names.push(ServerName::Mcp { server: name });
            }
        }
        let mut out = Vec::new();
        for name in names {
            let Some(status) = runtime.status(&name) else {
                continue;
            };
            let state = status.state;
            let why = match &state {
                Some(
                    forge_services::lifecycle::State::Failed { why, .. }
                    | forge_services::lifecycle::State::GaveUp { why },
                ) => Some(why.clone()),
                _ => None,
            };
            out.push(ServerLine {
                name: name.to_string(),
                state: state.as_ref().map_or("disabled", Into::into),
                why,
                notes: status.notes,
            });
        }
        out
    }

    pub(super) fn commit_check(&self) -> CommitCheck {
        let record = self.a.prepared.changes.record_before();
        let desired = &self.a.prepared.built.desired;
        let installed = record.items.iter().find_map(|(_, r)| match r {
            Recorded::Block { file, manager, .. } => Some(format!("installed ({manager}: {file})")),
            Recorded::File { path, .. }
                if desired
                    .files
                    .iter()
                    .any(|f| &f.path == path && f.mode == forge_apply::artifact::FileMode::Executable) =>
            {
                Some(format!("installed ({path})"))
            }
            _ => None,
        });
        let proposed = !desired.blocks.is_empty()
            || desired.files.iter().any(|f| f.mode == forge_apply::artifact::FileMode::Executable);
        match installed {
            Some(state) => CommitCheck { installed: true, state },
            None if proposed => CommitCheck {
                installed: false,
                state: format!("not installed ({} apply --pre-commit installs it)", forge_core::PROGRAM),
            },
            None => CommitCheck {
                installed: false,
                state: "not installed (git runs hooks from outside the repository)".to_owned(),
            },
        }
    }

    pub(super) fn ci(&self) -> Vec<String> {
        let Some(root) = self.a.opened.root() else {
            return Vec::new();
        };
        let branch =
            self.a.level.ctx.world.git.repo(root).default_branch().ok().flatten().unwrap_or_else(|| "main".to_owned());
        let branch = branch.strip_prefix("origin/").unwrap_or(&branch).to_owned();
        vec![
            format!("{} check --since origin/{branch}", forge_core::PROGRAM),
            format!("{} check --all", forge_core::PROGRAM),
        ]
    }
}
