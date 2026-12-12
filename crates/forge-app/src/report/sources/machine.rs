//! What this machine has: capabilities, open setups, roles, servers, the commit check and CI.

use std::collections::BTreeSet;

use forge_apply::record::Recorded;
use forge_capabilities::{Capabilities, CapabilityLog, SelectorConfig, SelectorState, SelectorStore};
use forge_core::output::Note;
use forge_core::world::env::Switch;
use forge_model::{Inactivity, Placement, ProjectSays};
use forge_packs::model::values::Polarity;
use forge_services::server::{Place, ServerName};
use forge_services::start::Starter;

use super::{Sources, because};
use crate::catalogue::{Here, active};
use crate::report::{
    CapabilitiesSection, CapabilityLine, CatalogueLine, CommitCheck, RoleLine, RolePatternLine, ServerLine,
    SetupsSection, WhyLine,
};

impl Sources<'_, '_, '_> {
    /// Each active catalogue with its reach and entry count (05.105).
    pub(super) fn catalogues(&self) -> Vec<CatalogueLine> {
        let Some(root) = self.loaded.root.as_deref() else {
            return Vec::new();
        };
        let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
        active(self.plan)
            .into_iter()
            .map(|c| {
                let in_units = Here::active_in(self.plan, c.catalogue);
                let here = Here { facts: self.plan.facts(), active: &in_units };
                CatalogueLine {
                    id: c.catalogue.id.to_string(),
                    reach: c.catalogue.reach.into(),
                    entries: here.count(c.catalogue, &read).unwrap_or(0),
                }
            })
            .collect()
    }

    /// The moves (05.107) whose capability is active (open) or decided `off` (declined); a move taken has none.
    pub(super) fn moves(&self) -> Vec<super::super::MoveLine> {
        let caps = Capabilities::gather(self.plan);
        self.plan
            .capabilities()
            .filter_map(|c| {
                let (from, to) = c.capability.moves.clone()?;
                let (state, why) = match &c.binding.project {
                    ProjectSays::Off { reason, .. } => ("declined", Some(reason.clone())),
                    _ if caps.get(&c.capability.id).is_some() => ("open", None),
                    _ => return None,
                };
                Some(super::super::MoveLine { id: c.capability.id.to_string(), from, to, state, why })
            })
            .collect()
    }

    pub(super) fn capabilities(&self) -> CapabilitiesSection {
        let caps = Capabilities::gather(self.plan);
        let world = self.ctx.world;
        let selector = if world.env.capabilities() == Switch::Off {
            "FORGE_CAPABILITIES=off".to_owned()
        } else {
            match SelectorConfig::load(world.home.selector_configuration().as_deref()) {
                Err(e) => e.to_string(),
                Ok(config) => match SelectorStore::new(&world.home).state(&config.disclosure()) {
                    Ok(SelectorState::On(_)) => "on".to_owned(),
                    Ok(SelectorState::Off(why)) => why.to_string(),
                    Err(e) => e.to_string(),
                },
            }
        };
        let counts = CapabilityLog::new(&world.home, &self.loaded.repo).counts().unwrap_or_default();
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
            .plan
            .capabilities()
            .filter(|c| caps.get(&c.capability.id).is_none())
            .filter_map(|c| {
                let why = match (&c.placement, &c.binding.project) {
                    (_, ProjectSays::Off { reason, .. }) => format!("off: {reason}"),
                    (Placement::Active { .. }, _) => "personal, not taken".to_owned(),
                    (Placement::Inactive(Inactivity::Condition(per_unit)), _) => {
                        per_unit.first().map_or_else(|| "its condition does not hold".to_owned(), because)
                    }
                    (Placement::Inactive(Inactivity::Replaced(r)), _) => {
                        format!("replaced by {}", r.iter().map(|x| x.by.to_string()).collect::<Vec<_>>().join(", "))
                    }
                    (Placement::Inactive(Inactivity::OutsideSpan(m)), _) => m.to_string(),
                    (Placement::Inactive(Inactivity::PackInactive(_)), _) => return None,
                };
                Some(WhyLine { id: c.capability.id.to_string(), why })
            })
            .collect();
        CapabilitiesSection { selector, active, inactive }
    }

    pub(super) fn setups(&self) -> SetupsSection {
        let mut open: Vec<WhyLine> =
            self.setups.iter().map(|p| WhyLine { id: p.setup.to_string(), why: p.question() }).collect();
        // 05.73: an include the change set proposes is an open setup too.
        for c in self.prepared.changes.changes() {
            if let forge_apply::Consent::Proposal(forge_apply::Proposal::Include(setup)) = &c.consent
                && !open.iter().any(|o| o.id == setup.to_string())
            {
                open.push(WhyLine { id: setup.to_string(), why: format!("add forge's include to {}", c.path) });
            }
        }
        let notes = self
            .prepared
            .built
            .desired
            .includes
            .iter()
            .filter(|i| self.loaded.setup_off(&i.setup))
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
        let facts = self.plan.facts();
        let used: BTreeSet<String> =
            self.prepared.built.desired.meta.as_ref().map(|m| m.roles.keys().cloned().collect()).unwrap_or_default();
        facts
            .roles()
            .all()
            .filter(|r| used.contains(r.name().as_str()))
            .map(|r| RoleLine {
                role: r.name().to_string(),
                empty: facts.role_is_empty(r.name()),
                notes: r.notes().to_vec(),
                patterns: r
                    .patterns()
                    .iter()
                    .map(|p| RolePatternLine {
                        pattern: match p.polarity {
                            Polarity::Include => p.glob.clone(),
                            Polarity::Exclude => format!("!{}", p.glob),
                        },
                        from: p.source.to_string(),
                    })
                    .collect(),
            })
            .collect()
    }

    pub(super) fn servers(&self) -> Vec<ServerLine> {
        let Some(root) = &self.loaded.root else {
            return Vec::new();
        };
        let world = self.ctx.world;
        let facts = self.plan.facts();
        let starter = Starter::of(world, self.ctx.exe);
        // The type services a check or a session starts (06.126).
        let mut names: Vec<(ServerName, String)> = self
            .plan
            .type_units(|_| true)
            .into_iter()
            .map(|dir| (forge_services::types::client::label(&dir), ServerName::Types { unit: dir }))
            .map(|(label, name)| (name, label))
            .collect();
        // The MCP servers of the tools the plan resolves (06.119).
        let used: BTreeSet<&forge_core::ids::ToolId> = self.table.iter().map(|(t, _, _)| t).collect();
        let mut mcp = BTreeSet::new();
        for tool in facts.catalog().tools().filter(|t| used.contains(&t.id)) {
            mcp.extend(tool.serve.as_ref().and_then(|s| s.mcp.as_ref()).map(|m| m.server.clone()));
        }
        for m in mcp {
            if let Ok(server) = forge_core::ids::PathComponent::parse(&m) {
                names.push((ServerName::Mcp { server }, format!("the {m} MCP server")));
            }
        }
        let mut out = Vec::new();
        for (name, label) in names {
            let Ok(place) = Place::of(&world.home, root, &name, &world.env.tmpdir()) else {
                continue;
            };
            let status = starter.status(&place, &label);
            let state = status.state;
            let why = match &state {
                forge_services::lifecycle::State::Failed { why, .. }
                | forge_services::lifecycle::State::GaveUp { why } => Some(why.clone()),
                _ => None,
            };
            out.push(ServerLine {
                name: name.to_string(),
                state: (&state).into(),
                why,
                notes: status.notes.into_iter().map(|t| Note::new(forge_core::output::NoteKind::Machine, t)).collect(),
            });
        }
        out
    }

    pub(super) fn commit_check(&self) -> CommitCheck {
        let record = self.prepared.changes.record_before();
        let desired = &self.prepared.built.desired;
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
                state: "not installed (forge apply --pre-commit installs it)".to_owned(),
            },
            None => CommitCheck {
                installed: false,
                state: "not installed (git runs hooks from outside the repository)".to_owned(),
            },
        }
    }

    pub(super) fn ci(&self) -> Vec<String> {
        let Some(root) = &self.loaded.root else {
            return Vec::new();
        };
        let branch = self.ctx.world.git.repo(root).default_branch().ok().flatten().unwrap_or_else(|| "main".to_owned());
        let branch = branch.strip_prefix("origin/").unwrap_or(&branch).to_owned();
        vec![format!("claude-forge check --since origin/{branch}"), "claude-forge check --all".to_owned()]
    }
}
