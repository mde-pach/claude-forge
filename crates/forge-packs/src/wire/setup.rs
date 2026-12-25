//! `setups/<name>/setup.yaml` (spec 05 Formats).

use forge_core::template::Template;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::condition::Condition;
use crate::model::items::DependencyRole;
use crate::model::setup::{ActionHole, AddLines, WhyHole};

/// A change Forge proposes to the project's own files: actions run in order, under one question.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetupFile {
    /// Its name in the question.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) title: String,
    /// When it is proposed among the others, the lowest first; left out, 100.
    pub(crate) order: Option<i64>,
    /// Where it is proposed; left out, wherever its pack is active.
    pub(crate) when: Option<Condition>,
    /// Why, in the question; `{why}` is its actions' `why`, joined.
    #[schemars(with = "Option<String>", regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) why: Option<Template<WhyHole>>,
    #[schemars(length(min = 1))]
    pub(crate) actions: Vec<Action>,
    /// The setups of other packs this one stands for.
    pub(crate) replaces: Option<Vec<String>>,
    /// The dependencies its packages are added to, `{pypi: test}`: an ecosystem and what they are to the project. The
    /// project adds and installs them, the setup waits until it has.
    #[schemars(extend("minProperties" = 1, "maxProperties" = 1))]
    pub(crate) adds_to: Option<IndexMap<String, DependencyRole>>,
}

/// One step: what it does, said (`what`) and done (exactly one of `set`, `lines`, `add`, `create`, `run`, `delete`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "oneOf" = [
        {"required": ["set"]}, {"required": ["lines"]}, {"required": ["add"]}, {"required": ["create"]},
        {"required": ["run"]}, {"required": ["delete"]}
    ],
    "dependentRequired" = {"creates": ["run"], "with": ["run"], "from": ["create"]}
))]
pub(crate) struct Action {
    /// The name later actions (`after`) and `settings` rules (`new_file_gets`) know it by.
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub(crate) id: Option<String>,
    pub(crate) when: Option<Condition>,
    /// Earlier actions: it runs only when each of them changed something.
    pub(crate) after: Option<Vec<String>>,
    /// What it does, in the question; `{files}` is the files it changes.
    #[schemars(with = "String", regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) what: Template<ActionHole>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) why: Option<String>,
    /// What is said when it fails; left out, its `what`.
    #[schemars(with = "Option<String>", regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) failed: Option<Template<ActionHole>>,
    /// One file and the values it lacks: `{pyproject.toml: {tool.uv.exclude-newer: 7 days}}`. A path that already holds
    /// something is left as it is.
    #[schemars(extend("minProperties" = 1, "maxProperties" = 1))]
    pub(crate) set: Option<IndexMap<String, IndexMap<String, Value>>>,
    /// The lines a text file lacks.
    pub(crate) lines: Option<AddLines>,
    /// A package the project adds to its dependencies: a tool's (`ruff`), or `<ecosystem>:<name>` and its versions
    /// (`pypi:django-stubs >=5`).
    pub(crate) add: Option<String>,
    /// A file, with the text beside `setup.yaml` at the same path; one that is there is left as it is.
    pub(crate) create: Option<String>,
    /// Beside `create`: the text's path beside `setup.yaml`, where it is not the file's (a `.gitignore` there would act
    /// on the pack).
    pub(crate) from: Option<String>,
    /// A tool's operation (`uv/lock`), or the pack's own code (`forge/<name>`).
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*/[a-z][a-z0-9-]*$"))]
    pub(crate) run: Option<String>,
    /// Beside a tool's operation: the file it makes; with it there, it does not run.
    pub(crate) creates: Option<String>,
    /// Beside `run: forge/<name>`: what it is given.
    pub(crate) with: Option<Value>,
    /// A file to delete.
    pub(crate) delete: Option<String>,
}
