//! Item files found in the layout, before they are read: their ids, owners, and which of two files with one id
//! stands (02.3, 02.4, 02.24–02.32, 06.3, 06.8).

use std::collections::{BTreeMap, BTreeSet};

use super::Found;
use super::layout::Layout;
use crate::ids::PackId;
use crate::issues::{FileRef, Issues, Origin};
use crate::model::{Owner, norms_file};
use crate::source::Kind;

/// Every file of `kind`: its id and owner, and of two files with one id the one that wins ([`Kind::gathering`]).
pub(super) fn gather(layout: &Layout, kind: Kind, issues: &mut Issues) -> Vec<Found> {
    let scoped = kind.gathering().scoped;
    let mut by_id: BTreeMap<String, Found> = BTreeMap::new();
    let packs = [Origin::Bundled, Origin::Project]
        .into_iter()
        .flat_map(|origin| layout.packs.iter().filter(move |(_, d)| d.origin == origin))
        .flat_map(|(pack, dir)| dir.items.files(kind).into_iter().map(move |f| (pack, f)));
    for (pack, (stem, file, templates)) in packs {
        let id = if scoped { format!("{pack}/{stem}") } else { stem.clone() };
        let templates = templates.cloned().unwrap_or_default();
        let found =
            Found { id: id.clone(), owner: Owner::Pack(pack.clone()), file: file.clone(), replaced: None, templates };
        let winner = winner(by_id.remove(&id), found, kind, issues);
        by_id.insert(id, winner);
    }
    for (id, file, templates) in layout.layer.files(kind) {
        let owner = if scoped { layer_owner(id, layout, &file.file, issues) } else { Some(Owner::Project) };
        let Some(owner) = owner else { continue };
        let replaced = by_id.remove(id).map(|f| f.file);
        let templates = templates.cloned().unwrap_or_default();
        by_id.insert(id.clone(), Found { id: id.clone(), owner, file: file.clone(), replaced, templates });
    }
    by_id.into_values().collect()
}

/// Of a pack file and the one of its id found before, the one that stands: a project pack's replaces a bundled one
/// where the kind allows it (06.3, 06.8); else the first stands and the second is refused (02.4).
fn winner(prev: Option<Found>, found: Found, kind: Kind, issues: &mut Issues) -> Found {
    let Some(prev) = prev else { return found };
    if kind.gathering().project_pack_replaces && prev.file.file.origin() < found.file.file.origin() {
        return Found { replaced: Some(prev.file), ..found };
    }
    let m = format!("the {kind} {} is already defined in {} (02.4)", found.id, prev.file.file);
    issues.error(&found.file.file, "", m);
    prev
}

/// The owner of a project-layer item from its id path (02.24, 02.25).
fn layer_owner(id: &str, layout: &Layout, file: &FileRef, issues: &mut Issues) -> Option<Owner> {
    let loaded = |pack: &str| PackId::parse(pack).ok().filter(|p| layout.packs.contains_key(p));
    let message = match id.rsplit_once('/') {
        Some((pack, _)) => match loaded(pack) {
            Some(p) => return Some(Owner::Pack(p)),
            None => format!("{pack} names no loaded pack (02.25)"),
        },
        None if loaded(id).is_some() => format!("a project-owned item cannot be named after the pack {id} (02.25)"),
        None => return Some(Owner::Project),
    };
    issues.error(file, "", message);
    None
}

/// 02.70: no two packs' norms files may share a name: a norm would be read as another pack's.
pub(super) fn check_norms_files(layout: &Layout, issues: &mut Issues) {
    for (pack, dir) in &layout.packs {
        let file = norms_file::name(pack.as_str(), None);
        for other in layout.packs.keys().filter(|o| *o != pack && norms_file::is_of(&file, o.as_str())) {
            // of two packs of one name, a project's is the one to rename
            let same = norms_file::is_of(&norms_file::name(other.as_str(), None), pack.as_str());
            if same && (layout.packs[other].origin, other) > (dir.origin, pack) {
                continue;
            }
            let m = format!("its norms file {file} is one of the pack {other}'s names; rename the pack (02.70)");
            issues.error(&dir.pack.file, "", m);
        }
    }
}

/// 02.69: no pack id is also a rule, policy, capability, catalogue or setup id (decision keys stay unambiguous);
/// 02.5: no rule and policy share a name; 05.100: no capability and catalogue share an id.
pub(super) fn check_id_collisions(layout: &Layout, items: [&Vec<Found>; 5], issues: &mut Issues) {
    for f in items.into_iter().flatten().filter(|f| layout.packs.keys().any(|p| p.as_str() == f.id)) {
        issues.error(&f.file.file, "", format!("{} is both a pack id and an item id (02.69)", f.id));
    }
    let [rules, policies, capabilities, catalogues, _] = items;
    let rule_ids: BTreeSet<&str> = rules.iter().map(|f| f.id.as_str()).collect();
    for f in policies.iter().filter(|f| rule_ids.contains(f.id.as_str())) {
        issues.error(&f.file.file, "", format!("a rule and a policy are both named {} (02.5)", f.id));
    }
    let capability_ids: BTreeSet<&str> = capabilities.iter().map(|f| f.id.as_str()).collect();
    for f in catalogues.iter().filter(|f| capability_ids.contains(f.id.as_str())) {
        issues.error(&f.file.file, "", format!("a capability and a catalogue are both named {} (05.100)", f.id));
    }
}
