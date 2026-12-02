//! The languages a rule's scope names (§6.1, `scope.language`), as pack data:
//! `<pack>/languages/<name>.yaml`. Each gives the files the language's rules look at, the
//! ast-grep grammar its files parse with and the file extensions parsed that way, the extension
//! of an example file, how a `where` module (§15.4) is written from a file path, and what the
//! types engine answers for it (§15).
//!
//! The engine keeps only the grammars it links ([`GRAMMARS`]): the binary parses only those.
//! `any` is no language: every file, no grammar.
//!
//! The built-in packs' languages are indexed at build time (`$OUT_DIR/languages.rs`), so a hook
//! looks one up without parsing a pack. Only built-in packs declare languages: a local pack's
//! `languages/` is refused at load (as a local adapter's `provision` is).

use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The ast-grep grammars Forge links (`ast-grep-language`'s features in forge-check): a
/// language's `grammar` is one of these.
pub const GRAMMARS: &[&str] = &["python", "typescript", "tsx", "yaml"];

/// The scope language that is no language: every file, no grammar.
pub const ANY: &str = "any";

/// The extension of an example file of a rule whose language is `any`.
const ANY_EXAMPLE: &str = "txt";

/// A language file as written (`<pack>/languages/<name>.yaml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "language", extend("$id" = "forge:language"))]
pub struct LanguageFile {
    /// The name rules write in `scope.language`: its file name.
    #[schemars(pattern(r"^[a-z][a-z0-9-]*$"))]
    pub name: String,
    /// What the language's files are, in a few words.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub description: String,
    /// The files a rule of the language looks at (grep and check targets; shell `case` globs).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub files: Vec<String>,
    /// The ast-grep grammar its ast-grep targets parse with: one Forge links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grammar: Option<String>,
    /// The file extensions (no dot) parsed with `grammar`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("uniqueItems" = true), inner(pattern(r"^[a-z0-9]+$")))]
    pub parses: Vec<String>,
    /// The extension (no dot) of an example file of a rule in this language.
    #[schemars(pattern(r"^[a-z0-9]+$"))]
    pub example: String,
    /// The ecosystem whose packages its code imports (an `ecosystem.yaml` id): the examples'
    /// dependencies of that ecosystem are installed for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[a-z][a-z0-9-]*$"))]
    pub ecosystem: Option<String>,
    /// How a `where` module (§15.4) is written from a file path (`@role` modules); none: the
    /// path as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modules: Option<ModulesFile>,
    /// What the types engine answers for it (§15); none: no `where` is answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<TypesFile>,
}

/// A module path from a file path: `strip` (a regular expression) removed, then a trailing
/// `/<index>`, then a leading `<root>/`, then `/` replaced by `separator`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModulesFile {
    /// A regular expression removed from the path first, the extension (`'\.pyi?$'`).
    #[schemars(length(min = 1))]
    pub strip: String,
    /// A last segment that names its directory's module (`__init__`), removed with its `/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub index: Option<String>,
    /// Leading directories that are no part of a module name (`[src]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub roots: Vec<String>,
    /// The character that replaces `/` (`"."`); the path keeps its `/` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 1))]
    pub separator: Option<String>,
}

/// The types engine of a language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesFile {
    /// The engine's slot (§15): one a built-in adapter's `types_engine` serves.
    #[schemars(pattern(r"^[a-z][a-z0-9-]*$"))]
    pub engine: String,
    /// What answers, as the rules' docs name it (`ty`).
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
    /// The file extensions (no dot) whose edit runs the edit-time type check.
    #[schemars(length(min = 1), inner(pattern(r"^[a-z0-9]+$")))]
    pub edits: Vec<String>,
    /// `where deprecated` is answered (§15.7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deprecated: bool,
}

/// The types engine's slots (§15): the engines the built-in adapters' `types_engine` serve.
pub fn engines() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = crate::adapter::builtin_index()
        .iter()
        .filter_map(|b| b.types_engine)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

impl LanguageFile {
    /// What the schema cannot say: the grammar is linked, `parses` needs a grammar, the module
    /// pattern compiles, the engine slot exists.
    pub fn check(&self) -> Result<(), String> {
        if self.name == ANY {
            return Err("\"any\" is no language: every file (§6.1)".into());
        }
        match &self.grammar {
            Some(g) if !GRAMMARS.contains(&g.as_str()) => {
                return Err(format!(
                    "grammar {g} is not one Forge links ({})",
                    GRAMMARS.join(", ")
                ));
            }
            None if !self.parses.is_empty() => {
                return Err("parses names the extensions of its grammar: give grammar".into());
            }
            _ => {}
        }
        if let Some(m) = &self.modules {
            Regex::new(&m.strip)
                .map_err(|e| format!("modules.strip {:?} does not parse: {e}", m.strip))?;
        }
        if let Some(t) = &self.types
            && !engines().contains(&t.engine.as_str())
        {
            return Err(format!(
                "types.engine {} is not one of the types engine's ({})",
                t.engine,
                engines().join(", ")
            ));
        }
        Ok(())
    }
}

/// A built-in language, as `build.rs` read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageDef {
    pub name: &'static str,
    /// Its file, below `packs/`.
    pub path: &'static str,
    pub files: &'static [&'static str],
    pub grammar: Option<&'static str>,
    pub parses: &'static [&'static str],
    pub example: &'static str,
    pub ecosystem: Option<&'static str>,
    pub modules: Option<Modules>,
    pub types: Option<Types>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modules {
    pub strip: &'static str,
    pub index: Option<&'static str>,
    pub roots: &'static [&'static str],
    pub separator: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Types {
    pub engine: &'static str,
    pub says: &'static str,
    pub edits: &'static [&'static str],
    pub deprecated: bool,
}

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// The built-in languages, by name.
pub fn builtin() -> &'static [LanguageDef] {
    BUILTIN_LANGUAGES
}

/// The language `name` (none for `any` or an unknown name).
pub fn get(name: &str) -> Option<&'static LanguageDef> {
    BUILTIN_LANGUAGES.iter().find(|l| l.name == name)
}

/// Whether a rule may write `name` in `scope.language`.
pub fn is_known(name: &str) -> bool {
    name == ANY || get(name).is_some()
}

/// The files of a scope language (none: every file).
pub fn globs(name: &str) -> &'static [&'static str] {
    get(name).map_or(&[], |l| l.files)
}

/// Whether `path` is one of the language's files (its `files` globs, shell `case` semantics:
/// `*` also matches `/`). `any`: every file.
pub fn matches(name: &str, path: &str) -> bool {
    if name == ANY {
        return true;
    }
    globs(name).iter().any(|g| match g.strip_prefix('*') {
        Some(rest) if !rest.contains(['*', '?', '[', '{']) => path.ends_with(rest),
        _ => crate::glob::glob_match(g, path),
    })
}

/// The extension (with its dot) of an example file of a rule in `name`.
pub fn example_ext(name: &str) -> String {
    format!(".{}", get(name).map_or(ANY_EXAMPLE, |l| l.example))
}

/// The ast-grep grammar of a scope language.
pub fn grammar(name: &str) -> Option<&'static str> {
    get(name)?.grammar
}

fn extension(path: &str) -> Option<&str> {
    let ext = path.rsplit_once('.').map(|(_, e)| e)?;
    (!ext.contains('/')).then_some(ext)
}

/// The ast-grep grammar a file parses with, by its extension.
pub fn grammar_of_path(path: &str) -> Option<&'static str> {
    let ext = extension(path)?;
    BUILTIN_LANGUAGES
        .iter()
        .find(|l| l.parses.contains(&ext))
        .and_then(|l| l.grammar)
}

/// The types engine slot of a scope language.
pub fn engine(name: &str) -> Option<&'static str> {
    get(name)?.types.map(|t| t.engine)
}

/// The types engine slot whose edit-time check a file's edit runs, by its extension.
pub fn engine_of_path(path: &str) -> Option<&'static str> {
    let ext = std::path::Path::new(path).extension()?.to_str()?;
    BUILTIN_LANGUAGES
        .iter()
        .filter_map(|l| l.types)
        .find(|t| t.edits.contains(&ext))
        .map(|t| t.engine)
}

/// A `where` module written from a file path of a rule in `name` (§15.4).
pub fn module_path(name: &str, path: &str) -> String {
    let Some(m) = get(name).and_then(|l| l.modules) else {
        return path.to_string();
    };
    let re = Regex::new(m.strip).expect("checked when the packs were built");
    let s = re.replace(path, "").into_owned();
    let s = match m.index {
        Some(i) => s
            .strip_suffix(&format!("/{i}"))
            .map(str::to_string)
            .unwrap_or(s),
        None => s,
    };
    let s = m
        .roots
        .iter()
        .find_map(|r| s.strip_prefix(&format!("{r}/")))
        .map(str::to_string)
        .unwrap_or(s);
    match m.separator {
        Some(sep) => s.replace('/', sep),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammars_and_extensions_do_not_clash() {
        for l in builtin() {
            for e in l.parses {
                let other = builtin()
                    .iter()
                    .find(|o| o.parses.contains(e) && o.grammar != l.grammar);
                assert!(other.is_none(), "{e}: parsed by two grammars");
            }
            for e in l.types.iter().flat_map(|t| t.edits) {
                let other = builtin()
                    .iter()
                    .filter_map(|o| o.types)
                    .find(|o| o.edits.contains(e) && Some(o.engine) != l.types.map(|t| t.engine));
                assert!(other.is_none(), "{e}: edits two engines");
            }
        }
    }

    #[test]
    fn module_paths() {
        assert_eq!(
            module_path("python", "src/app/models/__init__.py"),
            "app.models"
        );
        assert_eq!(module_path("python", "app/db.pyi"), "app.db");
        assert_eq!(
            module_path("typescript", "src/db/index.d.ts"),
            "src/db/index"
        );
        assert_eq!(module_path("tsx", "src/ui/Button.tsx"), "src/ui/Button");
        assert_eq!(module_path("any", "src/x.py"), "src/x.py");
    }
}
