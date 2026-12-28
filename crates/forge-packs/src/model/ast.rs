//! An ast-grep rule (spec 04.22, 05.96, 03.63), assembled in one place for the three that hold one: a rule's
//! enforcement, a catalogue's entry and a `test-blocks` block.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The metavariable that names what a catalogue's entry or a test block matches, without `$`.
pub const NAME: &str = "NAME";

/// A form of code, in ast-grep's own language.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Search {
    /// ast-grep's `rule`: what is looked for.
    #[schemars(extend("minProperties" = 1))]
    pub(crate) rule: Map<String, Value>,
    /// ast-grep's `constraints`: what a `$NAME` of the rule must be.
    pub(crate) constraints: Option<Map<String, Value>>,
    /// ast-grep's `utils`: rules the rule uses by name.
    pub(crate) utils: Option<Map<String, Value>>,
}

impl Search {
    /// Its rule, for `grammar`.
    pub(crate) fn compiled(&self, grammar: &str) -> AstRule {
        AstRule::new(grammar.to_owned(), &self.rule, self.constraints.as_ref(), self.utils.as_ref())
    }
}

/// A rule object with the grammar it is for; the load refused it if it does not compile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AstRule {
    grammar: String,
    object: Map<String, Value>,
}

impl AstRule {
    /// `rule` with the `constraints` and `utils` written beside it.
    pub(crate) fn new(
        grammar: String,
        rule: &Map<String, Value>,
        constraints: Option<&Map<String, Value>>,
        utils: Option<&Map<String, Value>>,
    ) -> AstRule {
        let parts = [("rule", Some(rule)), ("constraints", constraints), ("utils", utils)];
        let object = parts.into_iter().filter_map(|(k, v)| Some((k.to_owned(), Value::Object(v?.clone())))).collect();
        AstRule { grammar, object }
    }

    /// With what replaces a match (`fix`), and the names made for it (`transform`).
    pub(crate) fn replacing(mut self, fix: &str, transform: Option<&Map<String, Value>>) -> AstRule {
        self.object.insert("fix".to_owned(), fix.into());
        self.object.extend(transform.map(|made| ("transform".to_owned(), Value::Object(made.clone()))));
        self
    }

    /// The grammar it is for.
    pub fn grammar(&self) -> &str {
        &self.grammar
    }

    /// The rule object as ast-grep reads it: `rule`, `constraints`, `utils`, `transform`, `fix`.
    pub fn object(&self) -> &Map<String, Value> {
        &self.object
    }

    /// Whether `$<name>` (or `$$$<name>`) is written in it.
    pub(crate) fn names(&self, name: &str) -> bool {
        let text = Value::Object(self.object.clone()).to_string();
        let var = format!("${name}");
        text.match_indices(&var)
            .any(|(i, _)| text[i + var.len()..].chars().next().is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_')))
    }
}
