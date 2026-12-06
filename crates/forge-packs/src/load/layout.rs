//! The pack layout (spec 02 Formats "Layout"): which file is which, before any is read. Checks 02.6–02.8 and
//! 02.34–02.36.

use std::collections::{BTreeMap, BTreeSet};

use crate::ids::PackId;
use crate::issues::{Issues, Origin};
use crate::source::{Content, FileTree, Inputs, TreeFile};

/// The reserved directories of a pack (02.34).
const RESERVED: &[&str] = &["rules", "policies", "capabilities", "roles", "tools", "commands", "setups", "data"];

/// The item kinds of a pack: one file each, a setup a directory (`setups/<name>/setup.yaml` and its templates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, strum::Display)]
#[strum(serialize_all = "lowercase")]
pub(crate) enum ItemKind {
    Rule,
    Policy,
    Capability,
    Role,
    Tool,
    Command,
    Data,
    Setup,
}

/// Who wins when two files define one id of a kind (02.3, 02.4, 02.24–02.32, 06.3, 06.8). Data files are not
/// items: they merge by key.
pub(crate) struct Gathering {
    /// Ids are `<pack>/<stem>`, each pack its own namespace; else the stem, one namespace across packs.
    pub(crate) scoped: bool,
    /// A project pack's file replaces a bundled one of its id (06.3, 06.8); else it is refused (02.4).
    pub(crate) project_pack_replaces: bool,
}

impl ItemKind {
    pub(crate) fn gathering(self) -> Gathering {
        let (scoped, project_pack_replaces) = match self {
            ItemKind::Rule | ItemKind::Policy | ItemKind::Capability | ItemKind::Setup => (true, false),
            ItemKind::Role | ItemKind::Data => (false, false),
            ItemKind::Command | ItemKind::Tool => (false, true),
        };
        Gathering { scoped, project_pack_replaces }
    }
}

/// One item's file, with a setup's templates.
pub(crate) type ItemFiles<'a> = Vec<(&'a String, &'a TreeFile, Option<&'a BTreeMap<String, Content>>)>;

/// The files of `kind` among `items` (by stem or id path) and `setups`.
fn files_of<'a>(
    kind: ItemKind,
    items: &'a BTreeMap<ItemKind, BTreeMap<String, TreeFile>>,
    setups: &'a BTreeMap<String, SetupDir>,
) -> ItemFiles<'a> {
    match kind {
        ItemKind::Setup => setups.iter().map(|(name, s)| (name, &s.file, Some(&s.templates))).collect(),
        _ => items.get(&kind).into_iter().flatten().map(|(stem, f)| (stem, f, None)).collect(),
    }
}

impl ItemKind {
    fn of_dir(dir: &str) -> Option<ItemKind> {
        Some(match dir {
            "rules" => ItemKind::Rule,
            "policies" => ItemKind::Policy,
            "capabilities" => ItemKind::Capability,
            "roles" => ItemKind::Role,
            "tools" => ItemKind::Tool,
            "commands" => ItemKind::Command,
            "data" => ItemKind::Data,
            _ => return None,
        })
    }
}

/// A setup's directory: its `setup.yaml` and its templates.
#[derive(Debug, Clone)]
pub(crate) struct SetupDir {
    pub(crate) file: TreeFile,
    pub(crate) templates: BTreeMap<String, Content>,
}

/// One pack directory's files.
#[derive(Debug, Clone)]
pub(crate) struct PackDir {
    pub(crate) origin: Origin,
    pub(crate) pack: TreeFile,
    pub(crate) ecosystem: Option<TreeFile>,
    /// By kind, then file stem.
    pub(crate) items: BTreeMap<ItemKind, BTreeMap<String, TreeFile>>,
    /// By setup name.
    pub(crate) setups: BTreeMap<String, SetupDir>,
}

impl PackDir {
    fn new(origin: Origin, pack: TreeFile) -> PackDir {
        PackDir { origin, pack, ecosystem: None, items: BTreeMap::new(), setups: BTreeMap::new() }
    }

    /// Its files of `kind`, by stem.
    pub(crate) fn files(&self, kind: ItemKind) -> ItemFiles<'_> {
        files_of(kind, &self.items, &self.setups)
    }
}

/// The project layer: `.forge/<kind>/…` outside `packs/`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Layer {
    /// By kind, then id path (`rules/python/x.yaml` → `python/x`).
    pub(crate) items: BTreeMap<ItemKind, BTreeMap<String, TreeFile>>,
    /// By id path.
    pub(crate) setups: BTreeMap<String, SetupDir>,
}

impl Layer {
    /// Its files of `kind`, by id path.
    pub(crate) fn files(&self, kind: ItemKind) -> ItemFiles<'_> {
        files_of(kind, &self.items, &self.setups)
    }
}

/// Every pack directory and the project layer.
#[derive(Debug, Clone, Default)]
pub(crate) struct Layout {
    pub(crate) packs: BTreeMap<PackId, PackDir>,
    pub(crate) layer: Layer,
}

impl Layout {
    pub(crate) fn read(inputs: &Inputs, issues: &mut Issues) -> Layout {
        let mut layout = Layout::default();
        let bundled: BTreeMap<String, TreeFile> =
            inputs.bundled.files().map(|(k, v)| (k.to_owned(), v.clone())).collect();
        read_packs(&bundled, Origin::Bundled, &BTreeSet::new(), &mut layout, issues);
        tools_in_their_packs(&mut layout, issues);
        let bundled_ids: BTreeSet<PackId> = layout.packs.keys().cloned().collect();
        let (project_packs, layer) = split_project(&inputs.project);
        read_packs(&project_packs, Origin::Project, &bundled_ids, &mut layout, issues);
        read_layer(layer, &mut layout.layer, issues);
        layout
    }
}

/// 02.32: a bundled tool named after a bundled pack is defined in that pack.
fn tools_in_their_packs(layout: &mut Layout, issues: &mut Issues) {
    let homes: BTreeMap<String, PackId> = layout.packs.keys().map(|id| (id.last().to_owned(), id.clone())).collect();
    for (pack, dir) in &mut layout.packs {
        let Some(tools) = dir.items.get_mut(&ItemKind::Tool) else {
            continue;
        };
        tools.retain(|stem, file| match homes.get(stem).filter(|home| *home != pack) {
            Some(home) => {
                issues.error(&file.file, "", format!("the tool {stem} belongs in {home}/tools/ (02.32)"));
                false
            }
            None => true,
        });
    }
}

fn split_project(tree: &FileTree) -> (BTreeMap<String, TreeFile>, Vec<(String, TreeFile)>) {
    let mut packs = BTreeMap::new();
    let mut layer = Vec::new();
    for (path, file) in tree.files() {
        match path.strip_prefix("packs/") {
            Some(rel) => {
                packs.insert(rel.to_owned(), file.clone());
            }
            None => layer.push((path.to_owned(), file.clone())),
        }
    }
    (packs, layer)
}

fn segment_ok(s: &str) -> bool {
    crate::ids::is_segment(s)
}

fn stem_of(name: &str) -> Option<&str> {
    name.strip_suffix(".yaml")
}

/// The pack directories of one layer and whose ids are grafts (a bundled pack's id a project pack cannot take).
struct PackDirs<'a> {
    dirs: BTreeMap<String, TreeFile>,
    origin: Origin,
    grafts: &'a BTreeSet<PackId>,
}

impl PackDirs<'_> {
    /// Whether `dir` is a bundled pack's directory in the project layer, holding only child packs (02.8).
    fn is_graft(&self, dir: &str) -> bool {
        self.origin == Origin::Project && PackId::parse(dir).is_ok_and(|id| self.grafts.contains(&id))
    }
}

/// What placing a layer's files collects: directories reported once, and each pack's setup files.
#[derive(Default)]
struct Placing {
    reported: BTreeSet<String>,
    setup_files: BTreeMap<PackId, Vec<(Vec<String>, TreeFile)>>,
}

/// Reads one tree of pack directories (`packs/` or `.forge/packs/`). `grafts` are the bundled pack ids a project
/// tree may hold child packs under (02.8).
fn read_packs(
    files: &BTreeMap<String, TreeFile>,
    origin: Origin,
    grafts: &BTreeSet<PackId>,
    layout: &mut Layout,
    issues: &mut Issues,
) {
    let packs = PackDirs { dirs: pack_dirs(files, issues), origin, grafts };
    for (dir, file) in &packs.dirs {
        if packs.is_graft(dir) {
            issues.error(&file.file, "", format!("{dir} is a bundled pack: a project pack cannot take its id (02.7)"));
        }
    }
    let mut placing = Placing::default();
    for (path, file) in files {
        place_file((path, file), &packs, &mut placing, layout, issues);
    }
    for (id, files) in placing.setup_files {
        if let Some(entry) = layout.packs.get_mut(&id) {
            place_setups(files, false, &mut entry.setups, issues);
        }
    }
    for (dir, file) in &packs.dirs {
        let Some(id) = PackId::parse(dir).ok().filter(|_| !packs.is_graft(dir)) else {
            continue;
        };
        let entry = layout.packs.entry(id).or_insert_with(|| PackDir::new(origin, file.clone()));
        entry.pack = file.clone();
        if let Some(eco) = files.get(&format!("{dir}/ecosystem.yaml")) {
            entry.ecosystem = Some(eco.clone());
        }
    }
}

/// Pack directories: those holding a pack.yaml outside a reserved directory, named as 02.6 says.
fn pack_dirs(files: &BTreeMap<String, TreeFile>, issues: &mut Issues) -> BTreeMap<String, TreeFile> {
    let mut dirs = BTreeMap::new();
    for (path, file) in files {
        let Some(dir) = path.strip_suffix("/pack.yaml").or_else(|| (path == "pack.yaml").then_some("")) else {
            continue;
        };
        if dir.split('/').any(|s| RESERVED.contains(&s)) {
            continue;
        }
        if dir.is_empty() {
            issues.error(&file.file, "", "a pack.yaml at the root of the packs directory belongs to no pack");
        } else if let Some(seg) = dir.split('/').find(|s| !segment_ok(s)) {
            issues.error(&file.file, "", format!("the pack directory {seg:?} must match [a-z][a-z0-9-]* (02.6)"));
        } else {
            dirs.insert(dir.to_owned(), file.clone());
        }
    }
    dirs
}

/// One file of a layer, walked down its directories: an item of a pack's reserved directory, a pack's own file, or
/// reported where it stands outside what a pack directory holds (02.34, 02.35, 02.6, 02.8).
fn place_file(
    (path, file): (&str, &TreeFile),
    packs: &PackDirs<'_>,
    placing: &mut Placing,
    layout: &mut Layout,
    issues: &mut Issues,
) {
    let segs: Vec<&str> = path.split('/').collect();
    let graft_only = |dir: &str| format!("{dir}/ is a bundled pack's directory: it holds only child packs (02.8)");
    for (i, &name) in segs.iter().enumerate() {
        let dir = segs[..i].join("/");
        let graft_dir = packs.is_graft(&dir);
        let here_is_pack = packs.dirs.contains_key(&dir) && !graft_dir;
        let here_is_graft = graft_dir && !packs.dirs.contains_key(&dir);
        if i > 0 && !(here_is_pack || graft_dir) {
            if placing.reported.insert(dir.clone()) {
                issues.error(&file.file, "", format!("the directory {dir}/ has no pack.yaml (02.35)"));
            }
            return;
        }
        if i + 1 == segs.len() {
            if i == 0 {
                issues.error(&file.file, "", "a file outside any pack directory (02.34)");
            } else if here_is_graft {
                issues.error(&file.file, "", graft_only(&dir));
            } else if name != "pack.yaml" && name != "ecosystem.yaml" {
                issues.error(&file.file, "", "a pack directory holds only pack.yaml, ecosystem.yaml, reserved directories and child packs (02.34)");
            }
            return;
        }
        if RESERVED.contains(&name) && i > 0 {
            if here_is_graft {
                issues.error(&file.file, "", graft_only(&dir));
            } else {
                let rest = &segs[i + 1..];
                place_item((&dir, name, rest), file, packs.origin, layout, issues);
                if name == "setups"
                    && let Ok(id) = PackId::parse(&dir)
                {
                    let item = (rest.iter().map(|s| (*s).to_owned()).collect(), file.clone());
                    placing.setup_files.entry(id).or_default().push(item);
                }
            }
            return;
        }
        if RESERVED.contains(&name) {
            if placing.reported.insert(name.to_owned()) {
                issues.error(
                    &file.file,
                    "",
                    format!("{name}/ is a reserved directory name: no pack, top-level or child, takes it (02.35)"),
                );
            }
            return;
        }
        if !segment_ok(name) {
            issues.error(&file.file, "", format!("the directory {name:?} must match [a-z][a-z0-9-]* (02.6)"));
            return;
        }
    }
}

fn place_item(
    (dir, reserved, rest): (&str, &str, &[&str]),
    file: &TreeFile,
    origin: Origin,
    layout: &mut Layout,
    issues: &mut Issues,
) {
    let Ok(id) = PackId::parse(dir) else { return };
    let entry = layout.packs.entry(id).or_insert_with(|| PackDir::new(origin, file.clone()));
    // `setups/` files are placed once every file is read (02.36).
    let Some(kind) = ItemKind::of_dir(reserved) else {
        return;
    };
    match rest {
        [name] => match stem_of(name) {
            Some(stem) if segment_ok(stem) => {
                entry.items.entry(kind).or_default().insert(stem.to_owned(), file.clone());
            }
            Some(stem) => {
                issues.error(&file.file, "", format!("the file stem {stem:?} must match [a-z][a-z0-9-]* (02.6)"))
            }
            None => issues.error(&file.file, "", format!("{reserved}/ holds only <name>.yaml files (02.34)")),
        },
        _ => issues.error(&file.file, "", format!("{reserved}/ holds only <name>.yaml files, no directory (02.34)")),
    }
}

fn read_layer(files: Vec<(String, TreeFile)>, layer: &mut Layer, issues: &mut Issues) {
    let mut setup_files: Vec<(Vec<String>, TreeFile)> = Vec::new();
    for (path, file) in files {
        let segs: Vec<&str> = path.split('/').collect();
        let Some((dir, rest)) = segs.split_first() else {
            continue;
        };
        if *dir == "setups" {
            setup_files.push((rest.iter().map(|s| (*s).to_owned()).collect(), file));
            continue;
        }
        let Some(kind) = ItemKind::of_dir(dir) else {
            issues.error(&file.file, "", "a file outside the directories .forge/ reads (02 Layout)");
            continue;
        };
        let flat = matches!(kind, ItemKind::Role | ItemKind::Command | ItemKind::Data);
        let joined = rest.join("/");
        let Some(id) = stem_of(&joined) else {
            issues.error(&file.file, "", format!(".forge/{dir}/ holds only .yaml files"));
            continue;
        };
        if flat && rest.len() != 1 {
            issues.error(&file.file, "", format!(".forge/{dir}/ holds only <name>.yaml files, no directory"));
            continue;
        }
        if kind == ItemKind::Tool {
            issues.error(
                &file.file,
                "",
                "a tool is defined in a project pack's tools/, not in .forge/tools/ (Forge's own output)",
            );
            continue;
        }
        if !id.split('/').all(segment_ok) {
            issues.error(&file.file, "", format!("every segment of {id:?} must match [a-z][a-z0-9-]* (02.6)"));
            continue;
        }
        layer.items.entry(kind).or_default().insert(id.to_owned(), file);
    }
    place_setups(setup_files, true, &mut layer.setups, issues);
}

/// Places the files under a `setups/` directory, each as its path's segments (02.36). Setup directories are those
/// holding a `setup.yaml`: one segment in a pack, an id path in the project layer (`nested`). Every other file is
/// a template of the nearest setup directory above it.
fn place_setups(
    files: Vec<(Vec<String>, TreeFile)>,
    nested: bool,
    setups: &mut BTreeMap<String, SetupDir>,
    issues: &mut Issues,
) {
    let mut templates: Vec<(String, Vec<String>, TreeFile)> = Vec::new();
    for (segs, file) in files {
        let is_setup = segs.last().is_some_and(|s| s == "setup.yaml") && (segs.len() == 2 || nested && segs.len() > 2);
        if !is_setup {
            templates.push((segs.join("/"), segs, file));
            continue;
        }
        let dir = segs[..segs.len() - 1].join("/");
        if !dir.split('/').all(segment_ok) {
            issues.error(&file.file, "", format!("the setup name {dir:?} must match [a-z][a-z0-9-]* (02.6)"));
            continue;
        }
        setups.insert(dir, SetupDir { file, templates: BTreeMap::new() });
    }
    for (path, segs, file) in templates {
        let dir = (1..segs.len()).rev().map(|n| segs[..n].join("/")).find(|d| setups.contains_key(d));
        match dir.and_then(|d| setups.get_mut(&d).map(|s| (d.len(), s))) {
            Some((len, setup)) => {
                setup.templates.insert(path[len + 1..].to_owned(), file.content.clone());
            }
            None => issues.error(&file.file, "", "a file under setups/ outside any setup directory (02.36)"),
        }
    }
}

/// A file as the source of an item: its reference and bytes.
pub(crate) fn hash(file: &TreeFile) -> forge_core::hash::Sha256Hex {
    forge_core::hash::Sha256Hex::of_bytes(file.content.as_bytes())
}
