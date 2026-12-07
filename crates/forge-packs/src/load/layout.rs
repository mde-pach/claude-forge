//! The pack layout (spec 02 Formats "Layout"): which file is which, before any is read. Checks 02.6–02.8 and
//! 02.34–02.36.

mod tree;

use std::collections::{BTreeMap, BTreeSet};

use crate::ids::PackId;
use crate::issues::{Issues, Origin};
use crate::source::{Content, FileTree, Inputs, TreeFile};

/// The reserved directories of a pack (02.34).
const RESERVED: &[&str] =
    &["rules", "policies", "capabilities", "catalogues", "roles", "tools", "commands", "setups", "data"];

/// The item kinds of a pack: one file each, a setup a directory (`setups/<name>/setup.yaml` and its templates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, strum::Display)]
#[strum(serialize_all = "lowercase")]
pub(crate) enum ItemKind {
    Rule,
    Policy,
    Capability,
    Catalogue,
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
            ItemKind::Rule | ItemKind::Policy | ItemKind::Capability | ItemKind::Catalogue | ItemKind::Setup => {
                (true, false)
            }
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
            "catalogues" => ItemKind::Catalogue,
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
        tree::read_packs(&bundled, Origin::Bundled, &BTreeSet::new(), &mut layout, issues);
        tools_in_their_packs(&mut layout, issues);
        let bundled_ids: BTreeSet<PackId> = layout.packs.keys().cloned().collect();
        let (project_packs, layer) = split_project(&inputs.project);
        tree::read_packs(&project_packs, Origin::Project, &bundled_ids, &mut layout, issues);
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

/// The project layer's files: items by kind and id path, and setups (02 Layout).
fn read_layer(files: Vec<(String, TreeFile)>, layer: &mut Layer, issues: &mut Issues) {
    let mut setup_files: Vec<(Vec<String>, TreeFile)> = Vec::new();
    for (path, file) in files {
        let segs: Vec<&str> = path.split('/').collect();
        let Some((&dir, rest)) = segs.split_first() else { continue };
        if dir == "setups" {
            setup_files.push((rest.iter().map(|s| (*s).to_owned()).collect(), file));
            continue;
        }
        match layer_item(dir, rest) {
            Ok((kind, id)) => _ = layer.items.entry(kind).or_default().insert(id, file),
            Err(message) => issues.error(&file.file, "", message),
        }
    }
    place_setups(setup_files, true, &mut layer.setups, issues);
}

/// The kind and id path of the layer file `.forge/<dir>/<rest>`, or why it is refused (02 Layout, 02.6).
fn layer_item(dir: &str, rest: &[&str]) -> Result<(ItemKind, String), String> {
    let kind = ItemKind::of_dir(dir).ok_or("a file outside the directories .forge/ reads (02 Layout)")?;
    let joined = rest.join("/");
    let id = stem_of(&joined).ok_or_else(|| format!(".forge/{dir}/ holds only .yaml files"))?;
    if matches!(kind, ItemKind::Role | ItemKind::Command | ItemKind::Data) && rest.len() != 1 {
        return Err(format!(".forge/{dir}/ holds only <name>.yaml files, no directory"));
    }
    if kind == ItemKind::Tool {
        return Err(
            "a tool is defined in a project pack's tools/, not in .forge/tools/ (Forge's own output)".to_owned()
        );
    }
    if !id.split('/').all(segment_ok) {
        return Err(format!("every segment of {id:?} must match [a-z][a-z0-9-]* (02.6)"));
    }
    Ok((kind, id.to_owned()))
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
    let is_setup = |segs: &[String]| match segs.len() {
        2 => segs[1] == "setup.yaml",
        n => nested && n > 2 && segs[n - 1] == "setup.yaml",
    };
    let (dirs, templates): (Vec<_>, Vec<_>) = files.into_iter().partition(|(segs, _)| is_setup(segs));
    for (segs, file) in dirs {
        let dir = segs[..segs.len() - 1].join("/");
        if !dir.split('/').all(segment_ok) {
            issues.error(&file.file, "", format!("the setup name {dir:?} must match [a-z][a-z0-9-]* (02.6)"));
            continue;
        }
        setups.insert(dir, SetupDir { file, templates: BTreeMap::new() });
    }
    for (segs, file) in templates {
        let mut split = (1..segs.len()).rev().map(|n| (segs[..n].join("/"), segs[n..].join("/")));
        let found = split.find(|(dir, _)| setups.contains_key(dir));
        match found.and_then(|(dir, path)| Some((setups.get_mut(&dir)?, path))) {
            Some((setup, path)) => _ = setup.templates.insert(path, file.content.clone()),
            None => issues.error(&file.file, "", "a file under setups/ outside any setup directory (02.36)"),
        }
    }
}

/// A file as the source of an item: its reference and bytes.
pub(crate) fn hash(file: &TreeFile) -> forge_core::hash::Sha256Hex {
    forge_core::hash::Sha256Hex::of_bytes(file.content.as_bytes())
}
