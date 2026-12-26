//! One tree of pack directories (`packs/` or `.forge/packs/`): its packs, and where each of its files goes (02.6–02.8,
//! 02.34–02.36).

use std::collections::{BTreeMap, BTreeSet};

use super::{Layout, PackDir, place_setups};
use crate::files_below::yaml_stem;
use crate::ids::{PackId, is_segment};
use crate::issues::{Issues, Origin};
use crate::source::{Kind, TreeFile};

/// The pack directories of one tree and whose ids are grafts (a bundled pack's id a project pack cannot take).
struct PackDirs<'a> {
    dirs: BTreeMap<String, TreeFile>,
    origin: Origin,
    grafts: &'a BTreeSet<PackId>,
}

impl PackDirs<'_> {
    /// Whether `dir` is a bundled pack's directory in the project tree (02.8).
    fn is_graft(&self, dir: &str) -> bool {
        self.origin == Origin::Project && PackId::parse(dir).is_ok_and(|id| self.grafts.contains(&id))
    }

    /// Whether files may stand under `dir`: it is a pack directory, or a bundled pack's that child packs graft under.
    fn holds(&self, dir: &str) -> bool {
        self.dirs.contains_key(dir) || self.is_graft(dir)
    }

    /// Whether `dir` is a bundled pack's directory with no pack.yaml here: it holds only child packs (02.8).
    fn graft_only(&self, dir: &str) -> bool {
        self.is_graft(dir) && !self.dirs.contains_key(dir)
    }
}

/// Placing one tree's files: where they go, directories reported once, and each pack's setup files.
struct Placing<'a, 'p> {
    packs: &'p PackDirs<'a>,
    layout: &'p mut Layout,
    issues: &'p mut Issues,
    reported: BTreeSet<String>,
    setup_files: BTreeMap<PackId, Vec<(Vec<String>, TreeFile)>>,
}

/// Reads one tree of pack directories. `grafts` are the bundled pack ids a project tree may hold child packs under
/// (02.8).
pub(super) fn read_packs(
    files: &BTreeMap<String, TreeFile>,
    origin: Origin,
    grafts: &BTreeSet<PackId>,
    layout: &mut Layout,
    issues: &mut Issues,
) {
    let packs = PackDirs { dirs: pack_dirs(files, issues), origin, grafts };
    for (dir, file) in packs.dirs.iter().filter(|(dir, _)| packs.is_graft(dir)) {
        issues.error(&file.file, "", format!("{dir} is a bundled pack: a project pack cannot take its id (02.7)"));
    }
    let mut placing =
        Placing { packs: &packs, layout, issues, reported: BTreeSet::new(), setup_files: BTreeMap::new() };
    for (path, file) in files {
        placing.place_file(path, file);
    }
    let Placing { layout, issues, setup_files, .. } = placing;
    for (id, setup) in setup_files {
        if let Some(entry) = layout.packs.get_mut(&id) {
            place_setups(setup, false, &mut entry.items.setups, issues);
        }
    }
    for (dir, file) in packs.dirs.iter().filter(|(dir, _)| !packs.is_graft(dir)) {
        let Ok(id) = PackId::parse(dir) else { continue };
        let entry = layout.packs.entry(id).or_insert_with(|| PackDir::new(origin, file.clone()));
        entry.pack = file.clone();
        entry.ecosystem = files.get(&format!("{dir}/ecosystem.yaml")).cloned();
    }
}

/// Pack directories: those holding a pack.yaml outside a reserved directory, named as 02.6 says.
fn pack_dirs(files: &BTreeMap<String, TreeFile>, issues: &mut Issues) -> BTreeMap<String, TreeFile> {
    let found = files.iter().filter_map(|(path, file)| {
        let dir = path.strip_suffix("/pack.yaml").or_else(|| (path == "pack.yaml").then_some(""))?;
        Some((dir, file)).filter(|_| !dir.split('/').any(|s| Kind::of_dir(s).is_some()))
    });
    let mut dirs = BTreeMap::new();
    for (dir, file) in found {
        let message = match dir.split('/').find(|s| !is_segment(s)) {
            _ if dir.is_empty() => "a pack.yaml at the root of the packs directory belongs to no pack".to_owned(),
            Some(seg) => format!("the pack directory {seg:?} must match [a-z][a-z0-9-]* (02.6)"),
            None => {
                dirs.insert(dir.to_owned(), file.clone());
                continue;
            }
        };
        issues.error(&file.file, "", message);
    }
    dirs
}

/// The issue of a file under a bundled pack's directory, which holds only child packs (02.8).
fn graft_message(dir: &str) -> String {
    format!("{dir}/ is a bundled pack's directory: it holds only child packs (02.8)")
}

/// Where a file stands under a reserved directory (02.34): the directory's name and kind, the path below it.
struct Reserved<'p> {
    name: &'p str,
    kind: Kind,
    rest: &'p [&'p str],
}

impl Placing<'_, '_> {
    /// One file, walked down its directories: an item of a pack's reserved directory, a pack's own file, or
    /// reported where it stands outside what a pack directory holds (02.34, 02.35, 02.6).
    fn place_file(&mut self, path: &str, file: &TreeFile) {
        let segs: Vec<&str> = path.split('/').collect();
        for (i, &name) in segs.iter().enumerate() {
            let (dir, rest) = (segs[..i].join("/"), &segs[i + 1..]);
            if i > 0 && !self.packs.holds(&dir) {
                let message = format!("the directory {dir}/ has no pack.yaml (02.35)");
                return self.once(dir, file, message);
            }
            if rest.is_empty() {
                return self.own_file(&dir, name, file);
            }
            if let Some(kind) = Kind::of_dir(name) {
                return self.reserved_file(&dir, &Reserved { name, kind, rest }, file);
            }
            if !is_segment(name) {
                let message = format!("the directory {name:?} must match [a-z][a-z0-9-]* (02.6)");
                return self.issues.error(&file.file, "", message);
            }
        }
    }

    /// Reports `message` for `key` once in the tree.
    fn once(&mut self, key: String, file: &TreeFile, message: String) {
        if self.reported.insert(key) {
            self.issues.error(&file.file, "", message);
        }
    }

    /// The file `name` directly in `dir`: a pack directory holds only its pack.yaml and ecosystem.yaml (02.34, 02.8).
    fn own_file(&mut self, dir: &str, name: &str, file: &TreeFile) {
        let message = match dir {
            "" => "a file outside any pack directory (02.34)".to_owned(),
            _ if self.packs.graft_only(dir) => graft_message(dir),
            _ if ["pack.yaml", "ecosystem.yaml"].contains(&name) => return,
            _ => "a pack directory holds only pack.yaml, ecosystem.yaml, reserved directories and child packs (02.34)"
                .to_owned(),
        };
        self.issues.error(&file.file, "", message);
    }

    /// A file under a reserved directory of `dir`: an item of the pack there (02.34, 02.8); at
    /// the top, a directory no pack takes (02.35).
    fn reserved_file(&mut self, dir: &str, at: &Reserved<'_>, file: &TreeFile) {
        if dir.is_empty() {
            let name = at.name;
            let message =
                format!("{name}/ is a reserved directory name: no pack, top-level or child, takes it (02.35)");
            return self.once(name.to_owned(), file, message);
        }
        if self.packs.graft_only(dir) {
            return self.issues.error(&file.file, "", graft_message(dir));
        }
        if let Ok(id) = PackId::parse(dir) {
            self.place_item(id, at, file);
        }
    }

    /// An item file of the pack `id`, under one of its reserved directories.
    fn place_item(&mut self, id: PackId, at: &Reserved<'_>, file: &TreeFile) {
        let Reserved { name: reserved, kind, rest } = *at;
        let origin = self.packs.origin;
        let entry = self.layout.packs.entry(id.clone()).or_insert_with(|| PackDir::new(origin, file.clone()));
        if kind == Kind::Setup {
            // `setups/` files are placed once every file is read (02.36).
            let item = (rest.iter().map(|s| (*s).to_owned()).collect(), file.clone());
            return self.setup_files.entry(id).or_default().push(item);
        }
        let message = match (rest, rest.first().and_then(|name| yaml_stem(name))) {
            ([_], Some(stem)) if is_segment(stem) => {
                entry.items.by_kind.entry(kind).or_default().insert(stem.to_owned(), file.clone());
                return;
            }
            ([_], Some(stem)) => format!("the file stem {stem:?} must match [a-z][a-z0-9-]* (02.6)"),
            ([_], None) => format!("{reserved}/ holds only <name>.yaml files (02.34)"),
            _ => format!("{reserved}/ holds only <name>.yaml files, no directory (02.34)"),
        };
        self.issues.error(&file.file, "", message);
    }
}
