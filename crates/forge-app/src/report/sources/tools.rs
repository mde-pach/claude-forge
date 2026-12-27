//! The tools section: missing tools, versions, pins, replaced tool files, and releases that leave rules not
//! enforced.

use std::collections::{BTreeMap, BTreeSet};

use forge_project::packs::model::items::Action;
use forge_project::packs::model::support::Tool;
use forge_tools::Unavailable;
use forge_tools::ops::{OpCall, bind_resolved};

use super::Sources;
use crate::report::{MissingTool, PinLine, ReplacedTool, ToolsSection};

impl Sources<'_, '_> {
    pub(super) fn tools(&self) -> ToolsSection {
        let missing = self
            .a
            .table
            .iter()
            .filter_map(|(tool, unit, r)| match r {
                Err(Unavailable::NoTool { .. }) | Ok(_) => None,
                Err(u) => Some(MissingTool { tool: tool.to_string(), unit: unit.to_owned(), why: u.to_string() }),
            })
            .collect();
        let locked = self.a.prepared.changes.record_before().meta.as_ref().map(|m| m.tools.clone()).unwrap_or_default();
        let pin = |spec: &Tool| {
            let forge = spec.pin.as_ref().map(|p| p.version.to_string());
            let locked = locked.get(spec.id.as_str()).cloned();
            (locked.is_some() && locked != forge).then(|| PinLine { tool: spec.id.to_string(), locked, forge })
        };
        let pins = self.a.level.tools.catalog().tools().filter_map(pin).collect();
        let replaced_tools = self
            .plan()
            .facts()
            .catalog()
            .tools()
            .filter(|t| t.provenance.overrides.is_some())
            .map(|t| ReplacedTool { tool: t.id.to_string(), file: t.provenance.file.shown().to_owned() })
            .collect();
        let mut versions = self.a.table.version_lines();
        versions.extend(self.unenforced_by_version());
        ToolsSection { missing, versions, pins, replaced_tools, environments: self.a.level.units.environment_lines() }
    }

    /// 06.42: each installed release that no tool file covers, or that cannot do an operation an active rule
    /// calls, with the rules it leaves not enforced.
    fn unenforced_by_version(&self) -> Vec<String> {
        let units = self.plan().facts().units();
        let mut by_line: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for r in self.plan().rules().filter(|r| r.is_active()) {
            let calls = r.rule.enforce.iter().flat_map(|e| e.actions()).filter_map(|a| match a {
                Action::Tool { tool, op, args, .. } => {
                    Some(OpCall { tool: tool.clone(), op: op.clone(), args: args.clone() })
                }
                _ => None,
            });
            for call in calls {
                for head in r.units.iter().filter_map(|ru| self.cannot(&call, units.get(ru.unit).dir())) {
                    by_line.entry(head).or_default().insert(r.rule.id.to_string());
                }
            }
        }
        by_line
            .into_iter()
            .map(|(head, rules)| format!("{head}: {} not enforced", rules.into_iter().collect::<Vec<_>>().join(", ")))
            .collect()
    }

    /// What keeps the release of `call`'s tool in the unit at `dir` from it: no tool file covers the release, or the
    /// release cannot do the operation.
    fn cannot(&self, call: &OpCall, dir: &str) -> Option<String> {
        match self.a.table.get(&call.tool, dir)? {
            Ok(resolved) => {
                bind_resolved(self.a.level.tools.catalog(), resolved.clone(), call).err()?.version_problem()
            }
            Err(u) => u.version_problem(),
        }
    }
}
