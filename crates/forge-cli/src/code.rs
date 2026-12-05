//! The code compiled into this Forge and the adapters the session needs over it: the registry of pack code
//! (forge-ecosystems and forge-extensions), forge-model's ecosystem code answered by it ([`RegistryCode`]), and the
//! units forge-tools resolves in, built from the project facts ([`FactsUnitsOf`], forge-hooks' `UnitViewsOf`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_check::UnitViews;
use forge_core::version::Version;
use forge_core::world::env::Env;
use forge_hooks::UnitViewsOf;
use forge_model::ports::{CodeFailure, Declared, FormEntry, FormInput, Locked, ThisMachine};
use forge_model::{EcosystemCode, FactValue, Moment, PlanState, ProjectFacts, Truth, UnitId};
use forge_packs::CodeRef;
use forge_packs::model::code::kind;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::support::Tool;
use forge_packs::model::support::SubstituteWhen;
use forge_sdk::Registry;
use forge_sdk::ecosystem::{FormInput as SdkFormInput, KeyAt};
use forge_sdk::version::DepVersion;
use forge_tools::{ToolSpec, UnitView};
use serde_json::Value;

/// Every piece of pack code this Forge is built with.
pub(crate) fn registry() -> Registry {
    let mut registry = Registry::new();
    forge_ecosystems::register(&mut registry);
    forge_extensions::register(&mut registry);
    registry
}

/// forge-model's ecosystem code, answered by the registry's pack code.
#[derive(Clone, Copy)]
pub(crate) struct RegistryCode<'r> {
    pub(crate) registry: &'r Registry,
}

fn declared(v: &DepVersion) -> Declared {
    match v {
        DepVersion::Known(v) => Declared::Exact(v.clone()),
        DepVersion::Unknown => Declared::Unreadable,
    }
}

impl EcosystemCode for RegistryCode<'_> {
    fn read_form(&self, form: &CodeRef<kind::Form>, input: FormInput<'_>) -> Result<Vec<FormEntry>, CodeFailure> {
        let code = self.registry.get(form).map_err(|e| CodeFailure { message: e.to_string() })?;
        let text;
        let value = match input {
            FormInput::Value(v) => v,
            FormInput::Text(t) => {
                text = Value::String(t.to_owned());
                &text
            }
        };
        let read = code(&SdkFormInput { value, at: KeyAt::Exact });
        let mut out: Vec<FormEntry> = read
            .deps
            .iter()
            .map(|d| FormEntry::Dependency { name: d.name.clone(), version: declared(&d.version) })
            .collect();
        if let Some(pin) = read.pin {
            out.push(FormEntry::Pin { manager: pin.name, version: declared(&pin.version) });
        }
        Ok(out)
    }

    fn read_lock(&self, reader: &CodeRef<kind::LockReader>, text: &str) -> Result<Vec<Locked>, CodeFailure> {
        let code = self.registry.get(reader).map_err(|e| CodeFailure { message: e.to_string() })?;
        let locked = code(text).map_err(|e| CodeFailure { message: e.to_string() })?;
        Ok(locked
            .into_iter()
            .filter_map(|l| match l.version {
                DepVersion::Known(v) => Some(Locked { name: l.name, version: v.to_string() }),
                DepVersion::Unknown => None,
            })
            .collect())
    }

    fn normalise(&self, names: &CodeRef<kind::Names>, name: &str) -> String {
        self.registry.get(names).map_or_else(|_| name.to_owned(), |code| code.normalise(name))
    }
}

/// The units of a repository for the session's tool resolution, built from its project facts and this machine.
pub(crate) struct FactsUnitsOf {
    pub(crate) env: Env,
}

impl UnitViewsOf for FactsUnitsOf {
    fn views<'a>(&'a self, facts: &'a ProjectFacts<'a>, root: &'a Path) -> Box<dyn UnitViews + 'a> {
        Box::new(FactsUnits::of(facts, root, &self.env))
    }
}

/// One unit, with what resolution asks of it worked out beforehand: forge-tools resolves from several threads.
#[derive(Debug, Clone)]
struct FactsUnit {
    root: PathBuf,
    dir: String,
    bins: Vec<PathBuf>,
    /// `(tool, runtime)` → the words that launch the tool's declared package.
    launches: BTreeMap<(String, Option<String>), Vec<String>>,
    /// Each run-time condition a tool's substitute names, by its form, and whether it holds here.
    holds: BTreeMap<String, bool>,
}

impl UnitView for FactsUnit {
    fn root(&self) -> &Path {
        &self.root
    }

    fn dir(&self) -> &str {
        &self.dir
    }

    fn environment_bins(&self) -> Vec<PathBuf> {
        self.bins.clone()
    }

    fn launch(&self, tool: &ToolSpec, runtime: Option<&str>) -> Option<Vec<String>> {
        self.launches.get(&(tool.id().as_str().to_owned(), runtime.map(str::to_owned))).cloned()
    }

    fn holds(&self, when: &Condition<Run>) -> bool {
        self.holds.get(&format!("{when:?}")).copied().unwrap_or(false)
    }

    fn manifest_version(&self, _: &ToolSpec, _: &Path) -> Option<Version> {
        None
    }
}

struct FactsUnits {
    units: Vec<FactsUnit>,
}

fn text_at<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    v.get(key).and_then(Value::as_str)
}

impl FactsUnits {
    fn of(facts: &ProjectFacts<'_>, root: &Path, env: &Env) -> FactsUnits {
        let catalog = facts.catalog();
        let eco = catalog.ecosystems();
        let machine = ThisMachine::new(env, root);
        let state = PlanState::default();
        let judge = facts.judge(Moment::Run(&machine), &state);
        let units = facts
            .units()
            .all()
            .iter()
            .map(|unit| {
                let mut bins = Vec::new();
                let mut at = Some(unit.id());
                while let Some(id) = at {
                    let u = facts.units().get(id);
                    for e in eco.ecosystems.values() {
                        let env = e.spec.value().get("environment");
                        if let (Some(dir), Some(bin)) =
                            (env.and_then(|v| text_at(v, "dir")), env.and_then(|v| text_at(v, "bin")))
                        {
                            let p = root.join(u.dir()).join(dir).join(bin);
                            if p.is_dir() && !bins.contains(&p) {
                                bins.push(p);
                            }
                        }
                    }
                    at = parent_unit(facts, id);
                }
                let mut holds = BTreeMap::new();
                for tool in catalog.tools() {
                    for s in &tool.substitutes {
                        if let SubstituteWhen::Holds(c) = &s.when {
                            holds.insert(format!("{c:?}"), judge.eval(c, unit.id()).truth == Truth::True);
                        }
                    }
                }
                FactsUnit {
                    root: root.to_path_buf(),
                    dir: unit.dir().to_owned(),
                    bins,
                    launches: launches(facts, catalog.tools(), unit.id()),
                    holds,
                }
            })
            .collect();
        FactsUnits { units }
    }
}

impl UnitViews for FactsUnits {
    fn unit(&self, dir: &str) -> &(dyn UnitView + Sync) {
        // The facts always hold the root unit, first.
        self.units.iter().find(|u| u.dir == dir).unwrap_or(&self.units[0])
    }
}

/// The unit holding `id`'s directory, one level up; `None` at the root.
fn parent_unit(facts: &ProjectFacts<'_>, id: UnitId) -> Option<UnitId> {
    let units = facts.units();
    let dir = units.get(id).dir();
    if dir.is_empty() {
        return None;
    }
    let mut up = dir;
    while let Some((head, _)) = up.rsplit_once('/') {
        if let Some(u) = units.of_dir(head) {
            return Some(u);
        }
        up = head;
    }
    Some(units.root().id())
}

/// The ecosystem `tool_runs` launches of each tool whose package the unit declares (06.18, 06.21).
fn launches<'t>(
    facts: &ProjectFacts<'_>,
    tools: impl Iterator<Item = &'t Tool>,
    unit: UnitId,
) -> BTreeMap<(String, Option<String>), Vec<String>> {
    let eco = facts.catalog().ecosystems();
    let mut out = BTreeMap::new();
    let mut runs: Vec<_> = eco.tool_runs.iter().filter(|r| !r.run.is_empty()).collect();
    runs.sort_by_key(|r| r.rank);
    for tool in tools {
        for (ecosystem, package) in &tool.packages {
            let declared = facts
                .deps(unit)
                .of(ecosystem)
                .is_some_and(|deps| deps.contains_key(&facts.normalise(ecosystem, package)));
            if !declared {
                continue;
            }
            let manager = eco.ecosystems.get(ecosystem).and_then(|e| e.manager.as_ref()).and_then(|m| {
                match facts.repo_fact(m, unit) {
                    FactValue::Known { value, .. } => Some(value),
                    FactValue::Unknown => None,
                }
            });
            for run in runs.iter().filter(|r| &r.ecosystem == ecosystem) {
                let s = run.spec.value();
                if text_at(s, "manager").is_some_and(|m| Some(m) != manager.as_deref()) {
                    continue;
                }
                let runtime = text_at(s, "runtime").map(str::to_owned);
                let words = run.run.iter().map(|w| w.replace("{tool}", tool.id.as_str())).collect();
                out.entry((tool.id.as_str().to_owned(), runtime)).or_insert(words);
            }
        }
    }
    out
}
