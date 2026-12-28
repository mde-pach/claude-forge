//! `needs` (04.58): the files of a set come with a change of others.

use std::borrow::Cow;
use std::collections::BTreeMap;

use forge_core::keypath::{Match, text};
use forge_packs::model::file_test::KeyTest;
use forge_packs::model::files::Need;

use super::sets::{Asked, Set};
use super::{FileOf, Hit, Tree};

/// The `asked` files whose needs did not change with them, those under one nearest file together. Whether any was asked.
pub(super) fn needs(tree: &Tree<'_>, asked: Vec<Asked<'_>>, needs: &[Vec<Need>]) -> (bool, Vec<Hit>) {
    let any = !asked.is_empty();
    let mut groups: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
    for Asked { file, dir, .. } in asked {
        groups.entry(dir).or_default().push(file.path);
    }
    let mut hits = Vec::new();
    for (dir, files) in groups {
        let of_group = dir.as_deref().unwrap_or_default();
        if needs.iter().all(|any| any.iter().any(|need| changed(tree, need, of_group))) {
            continue;
        }
        let value = needs.iter().flatten().find_map(|need| value_now(tree, need, of_group));
        let hit = |file: String| Hit {
            at: Some(file.clone()),
            dir: dir.clone(),
            value: value.clone(),
            file,
            ..Hit::default()
        };
        hits.extend(files.into_iter().map(hit));
    }
    (any, hits)
}

/// Whether what `need` names changed, for the files under `dir`; so it is where nothing here can be it: no role it names
/// has patterns, or no file of it has such a value, before or now.
fn changed(tree: &Tree<'_>, need: &Need, dir: &str) -> bool {
    let files = need.files.at(dir);
    let set = Set::new(tree, &files);
    let Some(key) = &need.value else {
        return !set.can_hold() || set.first_changed();
    };
    let (mut had_any, mut moved) = (false, Vec::new());
    for file in set.all() {
        let (was, now) = (values(tree, key, &file, file.was()), values(tree, key, &file, file.now()));
        had_any |= !was.is_empty() || !now.is_empty();
        if was != now {
            moved.push(file.path);
        }
    }
    !had_any || !set.take(moved).is_empty()
}

/// The first value now that passes the test of a need on one.
fn value_now(tree: &Tree<'_>, need: &Need, dir: &str) -> Option<String> {
    let key = need.value.as_ref()?;
    let files = need.files.at(dir);
    let set = Set::new(tree, &files);
    set.all().find_map(|file| values(tree, key, &file, file.now()).into_iter().next()).map(|m| text(&m.value))
}

/// The values of `file`, whose text is `text`, that pass.
fn values(tree: &Tree<'_>, key: &KeyTest, file: &FileOf<'_>, text: Option<Cow<'_, str>>) -> Vec<Match> {
    let read = || tree.exec.catalog.engine().format_of(&file.path).ok()?.parse(&text?).ok();
    read().map(|doc| key.passing(&doc)).unwrap_or_default()
}
