//! `never` (04.51, 04.52): each changed file compared with its base copy.

use forge_core::ids::ToolId;
use forge_core::keypath::{Match, inherited, is_on, text};
use forge_packs::model::settings::{Check, Never, Places, SettingWord};
use forge_packs::model::tool_config::CodeAt;
use forge_packs::model::value_at::all_matches;
use forge_tools::{OpCall, OpInputs};
use serde_json::{Map, Value};

use super::entries::{Way, gained, value_at};
use super::hit::{Hit, number, show, texts};
use super::tree::Loaded;
use super::{Eval, Side, Source};

/// A changed file at its base and now, with its settings on each side.
struct Compared {
    base: Loaded,
    now: Loaded,
    before: Value,
    after: Value,
}

impl Eval<'_> {
    pub(super) fn never(&mut self, c: &Check, never: &Never) {
        let compared = self.compared();
        if let Never::Remove { selected: false } = never {
            return self.removed(c, &compared);
        }
        for f in &compared {
            for h in self.refused(c, never, f) {
                let finding = self.finding(c, &f.now, &h);
                self.findings.push(finding);
            }
        }
    }

    /// The changed files, a file that one side lacks included only when it is read as empty (`missing_file: empty`);
    /// with `first`, the first file of each side.
    fn compared(&mut self) -> Vec<Compared> {
        let tree = self.tree;
        let changed = |s: &Source| tree.exec.coverage.is_changed(&s.path);
        let pairs: Vec<_> = if matches!(self.settings.places, Some(Places::First(_))) {
            let (base, now) = (self.first(Side::Base), self.first(Side::Now));
            base.or(now).zip(now.or(base)).into_iter().collect()
        } else {
            self.sources.iter().map(|s| (s, s)).collect()
        };
        let pairs: Vec<(Loaded, Loaded)> = pairs
            .into_iter()
            .filter(|(b, n)| changed(b) || changed(n))
            .map(|(b, n)| (self.load(Side::Base, b), self.load(Side::Now, n)))
            .collect();
        pairs.into_iter().filter_map(|(base, now)| self.settings_of(base, now)).collect()
    }

    /// Both sides' settings: none when the base does not parse, the file no longer does (said), or one side lacks it
    /// and it is not read as empty.
    fn settings_of(&mut self, base: Loaded, now: Loaded) -> Option<Compared> {
        if base.error.is_some() {
            return None;
        }
        if now.error.is_some() {
            self.unparsed(&now);
            return None;
        }
        let empty = || self.settings.missing_is_empty.then(|| Value::Object(Map::new()));
        let doc = |l: &Loaded| if l.text.is_none() { empty() } else { l.doc.clone() };
        let (before, after) = (doc(&base)?, doc(&now)?);
        Some(Compared { base, now, before, after })
    }

    /// `remove`: what each file's base had and it has not now, unless the entry moved to another file of the
    /// enforcement. `when` holds on each side for its own entries.
    fn removed(&mut self, c: &Check, compared: &[Compared]) {
        let entry = |h: &Hit| h.entry.as_ref().map(|(shown, _)| shown.clone()).unwrap_or_default();
        let mut added: Vec<(usize, String)> = Vec::new();
        for (i, f) in compared.iter().enumerate().filter(|(_, f)| c.asked_of(&f.after)) {
            let hits = gained(c, (&f.before, &f.after), &f.now, Way::Added, |_| true);
            added.extend(hits.iter().map(|h| (i, entry(h))));
        }
        for (i, f) in compared.iter().enumerate().filter(|(_, f)| c.asked_of(&f.before)) {
            for h in gained(c, (&f.after, &f.before), &f.base, Way::Removed, |_| true) {
                match added.iter().position(|(j, e)| *j != i && *e == entry(&h)) {
                    Some(moved) => {
                        added.remove(moved);
                    }
                    None => self.push_removed(c, &f.base, &h),
                }
            }
        }
    }

    /// What was removed is said about the file as it is, not at a line of it.
    fn push_removed(&mut self, c: &Check, base: &Loaded, h: &Hit) {
        let mut finding = self.finding(c, base, h);
        if let Some(at) = &mut finding.location {
            at.position = None;
        }
        self.findings.push(finding);
    }

    /// What a `never` other than a plain `remove` refuses in a file. `when` is asked of the side the change's loss or
    /// gain is on: the file now for what is added or becomes, its base for the others.
    fn refused(&self, c: &Check, never: &Never, f: &Compared) -> Vec<Hit> {
        let gains = matches!(never, Never::Add { .. } | Never::AddOrChange | Never::Become(_));
        if !c.asked_of(if gains { &f.after } else { &f.before }) {
            return Vec::new();
        }
        let codes = || match &self.settings.places {
            Some(Places::Tool(tool)) => Some((tool, self.tree.exec.tools.catalog().tool(tool)?.selects_codes()?)),
            _ => None,
        };
        match never {
            Never::Add { selected } => {
                let before = selected.then(codes).flatten().map(|(tool, at)| {
                    let selected = Selected::by(at, &f.before);
                    if selected.codes.is_empty() {
                        Selected { codes: self.by_default(tool, at, &f.now.path), ..selected }
                    } else {
                        selected
                    }
                });
                gained(c, (&f.before, &f.after), &f.now, Way::Added, |e| before.as_ref().is_none_or(|s| s.loses(e)))
            }
            // of what is selected no longer: a plain `remove` is [`Self::removed`]'s
            Never::Remove { .. } => {
                let now = codes().map(|(_, at)| Selected::by(at, &f.after));
                gained(c, (&f.after, &f.before), &f.base, Way::Removed, |e| now.as_ref().is_none_or(|s| !s.has(e)))
            }
            never => changed(c, never, f),
        }
    }

    /// The codes `tool` selects where its config, the file at `config`, names none, as the release the unit runs says
    /// them; none when it cannot run.
    fn by_default(&self, tool: &ToolId, at: &CodeAt, config: &str) -> Vec<String> {
        let (exec, dir) = (self.tree.exec, &self.tree.job.unit.dir);
        let (Some(op), Some(timeout)) = (&at.by_default, exec.remaining()) else { return Vec::new() };
        let call = OpCall { tool: tool.clone(), op: op.clone(), args: Vec::new() };
        let files = vec![exec.root.join(config).to_string_lossy().into_owned()];
        let inputs = OpInputs { files, cwd: Some(exec.unit_dir(dir)), timeout, ..OpInputs::default() };
        exec.tools.codes((exec.root, dir), &call, &inputs).unwrap_or_default()
    }
}

/// The codes a tool's config selects on one side, each a whole code or the start of several (06.167).
struct Selected<'s> {
    codes: Vec<String>,
    all: Option<&'s str>,
}

impl<'s> Selected<'s> {
    fn by(at: &'s CodeAt, doc: &Value) -> Selected<'s> {
        let codes = all_matches(&at.selected_by, doc).iter().flat_map(|(_, m)| texts(m.value)).collect();
        Selected { codes, all: at.all.as_deref() }
    }

    /// Whether every code of `entry` is selected.
    fn has(&self, entry: &str) -> bool {
        self.codes.iter().any(|c| self.all == Some(c.as_str()) || entry.starts_with(c.as_str()))
    }

    /// Whether leaving `entry` out drops a code that is selected: one it is of, or one it starts.
    fn loses(&self, entry: &str) -> bool {
        self.has(entry) || self.codes.iter().any(|c| self.all == Some(entry) || c.starts_with(entry))
    }
}

/// The matches of the check's keys on both sides, paired by path and wildcards.
fn pairs<'f>(c: &Check, f: &'f Compared) -> Vec<(Option<Match<'f>>, Option<Match<'f>>)> {
    let mut now = all_matches(&c.keys, &f.after);
    let mut out = Vec::new();
    for (i, m) in all_matches(&c.keys, &f.before) {
        let same = now.iter().position(|(j, n)| *j == i && n.caps == m.caps);
        out.push((Some(m), same.map(|at| now.remove(at).1)));
    }
    out.extend(now.into_iter().map(|(_, m)| (None, Some(m))));
    out
}

/// The settings whose value changed as `never` refuses.
fn changed(c: &Check, never: &Never, f: &Compared) -> Vec<Hit> {
    let mut out = Vec::new();
    for (base, now) in pairs(c, f) {
        let read = |m: &Option<Match>| m.as_ref().map(|m| value_at(c, m.value).clone()).filter(|v| !v.is_null());
        let (before, mut after) = (read(&base), read(&now));
        // the level of a group holds for the settings under it that are not there
        if let (Never::Lower(_), Some(m), None) = (never, &base, &now) {
            after = inherited(&f.after, &m.keys).map(|v| value_at(c, &v).clone());
        }
        if !is_refused(never, before.as_ref(), after.as_ref()) {
            continue;
        }
        let hit = match (&now, &base) {
            (Some(m), _) => Hit::of(m, &f.now),
            (None, Some(m)) => Hit::of(m, &f.base),
            (None, None) => continue,
        };
        out.push(hit.var(SettingWord::Before, show(before.as_ref())).var(SettingWord::After, show(after.as_ref())));
    }
    out
}

/// Whether `never` refuses that a value (`None`: unset) becomes another.
fn is_refused(never: &Never, before: Option<&Value>, after: Option<&Value>) -> bool {
    let becomes = |is: &dyn Fn(&str) -> bool| {
        let is = |v: Option<&Value>| v.is_some_and(|v| is(&text(v)));
        is(after) && !is(before)
    };
    match never {
        Never::Change => before != after,
        Never::AddOrChange => after.is_some() && before != after,
        Never::Lower(l) => {
            let level = |v: Option<&Value>| match v.map(text) {
                Some(t) => l.levels.iter().position(|names| names.contains(&t)),
                None => l.unset,
            };
            level(before).zip(level(after)).is_some_and(|(before, after)| after < before)
        }
        Never::LowerOrRemove => before.and_then(number).is_some_and(|b| after.and_then(number).is_none_or(|a| a < b)),
        // 0 or less is no limit
        Never::RaiseOrRemoveLimit => {
            let limit = |v: Option<&Value>| v.and_then(number).filter(|n| *n > 0.0);
            limit(before).is_some_and(|b| limit(after).is_none_or(|a| a > b))
        }
        Never::TurnOffOrRemove => before.is_some_and(is_on) && !after.is_some_and(is_on),
        Never::Become(values) => becomes(&|t| values.iter().any(|v| v.is(t))),
        Never::Add { .. } | Never::Remove { .. } => false, // entries, not values
    }
}
