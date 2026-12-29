//! The message of an entry about files (04.60): what it can say of one file, of the files under one nearest file, or of
//! all of them.

use forge_core::template::Template;
use strum::VariantNames;

use crate::ids::FactName;
use crate::load::items::compile::Compile;
use crate::model::files::{Found, Per, Said};
use crate::wire::files as wf;

/// What the message of `w` can say of one file, of the files under one nearest file, or of all of them.
pub(super) fn placeholders(w: &wf::Files) -> [Vec<Found>; 3] {
    let when = |given: bool, found: Found| given.then_some(found);
    let nearest = w.entry.set.nearest.is_some();
    let sets = w.needs.iter().flatten().flat_map(|need| match need {
        wf::Need::Any(w) => w.any.as_slice(),
        wf::Need::Files(set) => std::slice::from_ref(&**set),
    });
    let value = when(sets.into_iter().any(|set| set.held.key.is_some()), Found::Value);
    let other = w.beside.is_some() || matches!(w.forbidden, Some(wf::Forbidden::Beside(_)));
    let names = w.beside.as_ref().is_some_and(|b| b.names.is_some());
    let what = w.forbidden.is_some() && w.entry.set.change.is_some();
    let of_file = [when(other, Found::Beside), when(names, Found::Missing), when(what, Found::What), value];
    [
        [Found::File].into_iter().chain(of_file.into_iter().flatten()).collect(),
        [when(nearest, Found::Dir), value].into_iter().flatten().collect(),
        [Some(Found::Files), when(nearest, Found::Groups)].into_iter().flatten().collect(),
    ]
}

impl Compile<'_, '_> {
    /// The message `text`, which can say what `can` lists for as many findings as it is said in.
    pub(super) fn says(&mut self, text: &str, can: &[Vec<Found>; 3], pointer: String) -> Option<Template<Said>> {
        #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
        let read = Template::<Said>::parse(text);
        let [of_file, of_group, of_all] = can;
        let list = |can: &[Found]| {
            let names: Vec<String> =
                can.iter().map(|found| format!("{{{}}}", Found::VARIANTS[*found as usize])).collect();
            names.join(", ")
        };
        let says = match read {
            Ok(says) => says,
            Err(e) if e.name.starts_with("managers[") => return self.refused(pointer, e),
            Err(e) => {
                let all = [of_file, of_group, of_all].into_iter().filter(|can| !can.is_empty()).map(|can| list(can));
                let all = all.collect::<Vec<_>>().join("; or ");
                return self
                    .refused(pointer, format!("{{{}}} is no placeholder here: only {all} can stand here", e.name));
            }
        };
        let (can, once) = match Per::of(Some(&says)) {
            Per::File => (of_file, "once for each file"),
            Per::Group => (of_group, "once for each {dir}"),
            Per::Change => (of_all, "once for all files"),
        };
        for hole in says.holes() {
            match hole {
                Said::Found(found) if !can.contains(found) => {
                    let name = Found::VARIANTS[*found as usize];
                    let only = if can.is_empty() { "no placeholder".to_owned() } else { format!("only {}", list(can)) };
                    let why = format!("{{{name}}} is no placeholder here: said {once}, {only} can stand here (04.60)");
                    return self.refused(pointer, why);
                }
                Said::Found(_) => {}
                Said::Manager(m) => {
                    self.ctx.resolve::<FactName>(m.fact.as_str(), self.file, pointer.clone())?;
                    if !self.ctx.names.managers.contains(&m.fact) {
                        let why = format!("{} is not the manager fact of an ecosystem (04.64)", m.fact);
                        return self.refused(pointer, why);
                    }
                }
            }
        }
        Some(says)
    }
}
