//! `Pack`: a pack tree in the v2 layout (spec 02, "Layout"), written into a project's `.forge/packs/` or any packs
//! directory. Item contents are the test's own YAML: the builder only places files.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::yaml::{Doc, to_yaml};

/// A pack: its id, its `pack.yaml`, its item files and its child packs.
///
/// ```ignore
/// let pack = Pack::new("acme")
///     .when(json!({"files": "app/**"}))
///     .norm("Every module has a docstring.")
///     .rule("no-print", json!({"description": "No print calls.", "enforce": [...]}))
///     .child(Pack::new("api").rule("no-sleep", "description: ...\nenforce: ...\n"));
/// project.pack(&pack);
/// ```
#[derive(Debug, Clone)]
pub struct Pack {
    id: String,
    manifest: Map<String, Value>,
    raw_manifest: Option<Doc>,
    files: Vec<(String, String)>,
    children: Vec<Pack>,
}

impl Pack {
    /// A pack with id `id` (its path below the packs directory, e.g. `acme` or `python/acme`) and a description.
    pub fn new(id: &str) -> Self {
        let mut manifest = Map::new();
        manifest.insert("description".into(), json!(format!("The {id} test pack.")));
        Pack {
            id: id.to_string(),
            manifest,
            raw_manifest: None,
            files: Vec::new(),
            children: Vec::new(),
        }
    }

    /// The pack's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Sets a `pack.yaml` field (`description`, `level`, `when`, `norms`, `settings`, `tool_off`, ...).
    pub fn field(mut self, key: &str, value: Value) -> Self {
        self.manifest.insert(key.into(), value);
        self
    }

    /// Replaces the whole `pack.yaml` with this text (for malformed or unusual manifests).
    pub fn manifest(mut self, doc: impl Into<Doc>) -> Self {
        self.raw_manifest = Some(doc.into());
        self
    }

    /// `description:`.
    pub fn description(self, text: &str) -> Self {
        self.field("description", json!(text))
    }

    /// `level: user`.
    pub fn user_level(self) -> Self {
        self.field("level", json!("user"))
    }

    /// `when:` (a condition, spec 03).
    pub fn when(self, condition: Value) -> Self {
        self.field("when", condition)
    }

    /// Appends a norm `{text}`.
    pub fn norm(self, text: &str) -> Self {
        self.norm_with(json!({"text": text}))
    }

    /// Appends a norm given whole (`{text, when, key}`).
    pub fn norm_with(mut self, norm: Value) -> Self {
        let norms = self.manifest.entry("norms").or_insert_with(|| json!([]));
        if let Value::Array(list) = norms {
            list.push(norm);
        }
        self
    }

    /// Any file of the pack, at `rel` below the pack's directory.
    pub fn file(mut self, rel: &str, doc: impl Into<Doc>) -> Self {
        self.files
            .push((rel.to_string(), doc.into().text().to_string()));
        self
    }

    /// `rules/<name>.yaml`.
    pub fn rule(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("rules/{name}.yaml"), doc)
    }

    /// `policies/<name>.yaml`.
    pub fn policy(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("policies/{name}.yaml"), doc)
    }

    /// `capabilities/<name>.yaml`.
    pub fn capability(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("capabilities/{name}.yaml"), doc)
    }

    /// `roles/<name>.yaml`.
    pub fn role(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("roles/{name}.yaml"), doc)
    }

    /// `tools/<tool>.yaml`.
    pub fn tool(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("tools/{name}.yaml"), doc)
    }

    /// `commands/<cmd>.yaml`.
    pub fn command(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("commands/{name}.yaml"), doc)
    }

    /// `setups/<name>/setup.yaml`; its templates go beside it with [`Pack::file`] (`setups/<name>/<template>`).
    pub fn setup(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("setups/{name}/setup.yaml"), doc)
    }

    /// `data/<name>.yaml`.
    pub fn data(self, name: &str, doc: impl Into<Doc>) -> Self {
        self.file(&format!("data/{name}.yaml"), doc)
    }

    /// `ecosystem.yaml`.
    pub fn ecosystem(self, doc: impl Into<Doc>) -> Self {
        self.file("ecosystem.yaml", doc)
    }

    /// A child pack; `child`'s id is its own segment (`Pack::new("api")` inside `acme` is `acme/api`).
    pub fn child(mut self, child: Pack) -> Self {
        self.children.push(child);
        self
    }

    /// Writes the pack below `packs_dir` (`<packs_dir>/<id>/`), its children inside it.
    pub fn write_into(&self, packs_dir: &Path) {
        self.write_at(&packs_dir.join(&self.id));
    }

    fn write_at(&self, dir: &Path) {
        let manifest = match &self.raw_manifest {
            Some(doc) => doc.text().to_string(),
            None => to_yaml(&Value::Object(self.manifest.clone())),
        };
        write(&dir.join("pack.yaml"), &manifest);
        for (rel, text) in &self.files {
            write(&dir.join(rel), text);
        }
        for child in &self.children {
            child.write_at(&dir.join(&child.id));
        }
    }
}

/// Writes `text` to `path`, creating its directories; panics with the path on failure.
pub(crate) fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|e| panic!("cannot create {}: {e}", parent.display()));
    }
    fs::write(path, text).unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}
