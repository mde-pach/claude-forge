//! The pack layout (spec 02 Formats "Layout"): which file is which, before any is read. Checks 02.6–02.8 and
//! 02.34–02.36.

use std::collections::{BTreeMap, BTreeSet};

use crate::ids::PackId;
use crate::issues::{Issues, Origin};
use crate::source::{Content, FileTree, Inputs, TreeFile};

/// The reserved directories of a pack (02.34).
const RESERVED: &[&str] = &["rules", "policies", "capabilities", "roles", "tools", "commands", "setups", "data"];

/// The item kinds that are one flat file each in a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ItemKind {
    Rule,
    Policy,
    Capability,
    Role,
    Tool,
    Command,
    Data,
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

/// The project layer: `.forge/<kind>/…` outside `packs/`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Layer {
    /// By kind, then id path (`rules/python/x.yaml` → `python/x`).
    pub(crate) items: BTreeMap<ItemKind, BTreeMap<String, TreeFile>>,
    /// By id path.
    pub(crate) setups: BTreeMap<String, SetupDir>,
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
        let bundled_ids: BTreeSet<PackId> = layout.packs.keys().cloned().collect();
        let (project_packs, layer) = split_project(&inputs.project);
        read_packs(&project_packs, Origin::Project, &bundled_ids, &mut layout, issues);
        read_layer(layer, &mut layout.layer, issues);
        layout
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

/// A capability's recorded selector answers, `<name>.answers.json` beside its file (05.64): read by `forge pack
/// test`, not by the loader.
fn is_recording(name: &str) -> bool {
    name.strip_suffix(".answers.json").is_some_and(segment_ok)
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
    // Pack directories: those holding a pack.yaml outside a reserved directory.
    let mut dirs: BTreeMap<String, TreeFile> = BTreeMap::new();
    for (path, file) in files {
        if let Some(dir) = path.strip_suffix("/pack.yaml").or_else(|| (path == "pack.yaml").then_some("")) {
            if dir.split('/').any(|s| RESERVED.contains(&s)) {
                continue;
            }
            if dir.is_empty() {
                issues.error(&file.file, "", "a pack.yaml at the root of the packs directory belongs to no pack");
                continue;
            }
            let bad: Vec<&str> = dir.split('/').filter(|s| !segment_ok(s)).collect();
            if let Some(seg) = bad.first() {
                issues.error(&file.file, "", format!("the pack directory {seg:?} must match [a-z][a-z0-9-]* (02.6)"));
                continue;
            }
            dirs.insert(dir.to_owned(), file.clone());
        }
    }
    let is_graft = |d: &str| PackId::parse(d).is_ok_and(|id| grafts.contains(&id));
    for (dir, file) in &dirs {
        if origin == Origin::Project && is_graft(dir) {
            issues.error(&file.file, "", format!("{dir} is a bundled pack: a project pack cannot take its id (02.7)"));
        }
    }
    let mut reported: BTreeSet<String> = BTreeSet::new();
    for (path, file) in files {
        let segs: Vec<&str> = path.split('/').collect();
        let mut placed = false;
        for i in 0..segs.len() {
            let dir = segs[..i].join("/");
            let here_is_pack = dirs.contains_key(&dir) && !(origin == Origin::Project && is_graft(&dir));
            let here_is_graft = origin == Origin::Project && is_graft(&dir) && !dirs.contains_key(&dir);
            let graft_dir = origin == Origin::Project && is_graft(&dir);
            if i > 0 && !(here_is_pack || here_is_graft || graft_dir) {
                if reported.insert(dir.clone()) {
                    issues.error(&file.file, "", format!("the directory {dir}/ has no pack.yaml (02.35)"));
                }
                placed = true;
                break;
            }
            let name = segs[i];
            let last = i + 1 == segs.len();
            if last {
                if i == 0 {
                    issues.error(&file.file, "", "a file outside any pack directory (02.34)");
                } else if here_is_graft {
                    issues.error(
                        &file.file,
                        "",
                        format!("{dir}/ is a bundled pack's directory: it holds only child packs (02.8)"),
                    );
                } else if name != "pack.yaml" && name != "ecosystem.yaml" {
                    issues.error(&file.file, "", "a pack directory holds only pack.yaml, ecosystem.yaml, reserved directories and child packs (02.34)");
                }
                placed = true;
                break;
            }
            if RESERVED.contains(&name) && i > 0 {
                if here_is_graft {
                    issues.error(
                        &file.file,
                        "",
                        format!("{dir}/ is a bundled pack's directory: it holds only child packs (02.8)"),
                    );
                } else {
                    place_item((&dir, name, &segs[i + 1..]), file, origin, layout, issues);
                }
                placed = true;
                break;
            }
            if RESERVED.contains(&name) {
                if reported.insert(name.to_owned()) {
                    issues.error(
                        &file.file,
                        "",
                        format!("{name}/ is a reserved directory name: no pack, top-level or child, takes it (02.35)"),
                    );
                }
                placed = true;
                break;
            }
            if !segment_ok(name) {
                issues.error(&file.file, "", format!("the directory {name:?} must match [a-z][a-z0-9-]* (02.6)"));
                placed = true;
                break;
            }
        }
        debug_assert!(placed);
    }
    for (dir, file) in dirs {
        if origin == Origin::Project && is_graft(&dir) {
            continue;
        }
        let Ok(id) = PackId::parse(&dir) else {
            continue;
        };
        let entry = layout.packs.entry(id).or_insert_with(|| PackDir {
            origin,
            pack: file.clone(),
            ecosystem: None,
            items: BTreeMap::new(),
            setups: BTreeMap::new(),
        });
        entry.pack = file;
        if let Some(eco) = files.get(&format!("{dir}/ecosystem.yaml")) {
            entry.ecosystem = Some(eco.clone());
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
    let entry = layout.packs.entry(id).or_insert_with(|| PackDir {
        origin,
        pack: file.clone(),
        ecosystem: None,
        items: BTreeMap::new(),
        setups: BTreeMap::new(),
    });
    if reserved == "setups" {
        place_setup(rest, file, &mut entry.setups, false, issues);
        return;
    }
    let Some(kind) = ItemKind::of_dir(reserved) else {
        return;
    };
    if kind == ItemKind::Capability && rest.len() == 1 && is_recording(rest[0]) {
        return;
    }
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

/// Places a file under `setups/`: `<name>/setup.yaml` or one of its templates (02.36). With `nested`, `<name>`
/// may be an id path (the project layer).
fn place_setup(
    rest: &[&str],
    file: &TreeFile,
    setups: &mut BTreeMap<String, SetupDir>,
    nested: bool,
    issues: &mut Issues,
) {
    if rest.len() < 2 {
        issues.error(&file.file, "", "setups/ holds only <name>/ directories, each with a setup.yaml (02.36)");
        return;
    }
    if rest[rest.len() - 1] == "setup.yaml" && (nested || rest.len() == 2) {
        let name = rest[..rest.len() - 1].join("/");
        if !rest[..rest.len() - 1].iter().all(|s| segment_ok(s)) {
            issues.error(&file.file, "", format!("the setup name {name:?} must match [a-z][a-z0-9-]* (02.6)"));
            return;
        }
        let entry = setups.entry(name).or_insert_with(|| SetupDir { file: file.clone(), templates: BTreeMap::new() });
        entry.file = file.clone();
        return;
    }
    // A template: it belongs to the setup directory placed at the first segment (packs) or found later (layer).
    let name = rest[0].to_owned();
    let rel = rest[1..].join("/");
    setups
        .entry(name)
        .or_insert_with(|| SetupDir { file: file.clone(), templates: BTreeMap::new() })
        .templates
        .insert(rel, file.content.clone());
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
        if kind == ItemKind::Capability && rest.last().is_some_and(|n| is_recording(n)) {
            continue;
        }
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
    // Setup directories: those holding a setup.yaml; every other file is a template of the nearest one above it.
    let dirs: BTreeSet<String> = setup_files
        .iter()
        .filter(|(segs, _)| segs.last().is_some_and(|s| s == "setup.yaml") && segs.len() >= 2)
        .map(|(segs, _)| segs[..segs.len() - 1].join("/"))
        .collect();
    for (segs, file) in setup_files {
        let path = segs.join("/");
        if let Some(dir) = path.strip_suffix("/setup.yaml").filter(|d| dirs.contains(*d)) {
            if !dir.split('/').all(segment_ok) {
                issues.error(&file.file, "", format!("every segment of {dir:?} must match [a-z][a-z0-9-]* (02.6)"));
                continue;
            }
            let entry = layer
                .setups
                .entry(dir.to_owned())
                .or_insert_with(|| SetupDir { file: file.clone(), templates: BTreeMap::new() });
            entry.file = file;
            continue;
        }
        let owner = (1..segs.len()).rev().map(|n| segs[..n].join("/")).find(|d| dirs.contains(d));
        match owner {
            Some(dir) => {
                let rel = path[dir.len() + 1..].to_owned();
                let content = file.content.clone();
                layer
                    .setups
                    .entry(dir)
                    .or_insert_with(|| SetupDir { file, templates: BTreeMap::new() })
                    .templates
                    .insert(rel, content);
            }
            None => issues.error(&file.file, "", "a file under .forge/setups/ outside any setup directory (02.36)"),
        }
    }
}

/// A file as the source of an item: its reference and bytes.
pub(crate) fn hash(file: &TreeFile) -> forge_core::hash::Sha256Hex {
    forge_core::hash::Sha256Hex::of_bytes(file.content.as_bytes())
}
