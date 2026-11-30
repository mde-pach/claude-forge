//! Serena's pack data (§17.8): `serena.yaml` of the built-in packs (`packs/code/serena.yaml`),
//! the languages Serena serves and what each of its tools is under Forge's rules. Read once per
//! process, on first use, from the embedded file: no pack is loaded.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use forge_core::serena::{Kind, Language, Provider, TypeScript};
use serde::Deserialize;

/// The packs' data file.
pub const FILE: &str = "serena.yaml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    languages: Vec<LanguageData>,
    tools: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    refused: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LanguageData {
    id: String,
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    files: Vec<String>,
    exts: Vec<String>,
    #[serde(default)]
    typescript: Option<String>,
    provider: ProviderData,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ProviderData {
    Named(String),
    Forge { forge: Vec<String> },
}

/// What the table says, read.
#[derive(Debug, Default)]
pub struct Table {
    pub languages: Vec<Language>,
    tools: BTreeMap<String, Kind>,
    refused: BTreeMap<String, String>,
}

fn kind_named(name: &str) -> Result<Kind, String> {
    Ok(match name {
        "read" => Kind::Read,
        "edit" => Kind::Edit,
        "multi-edit" => Kind::MultiEdit,
        "memory" => Kind::Memory,
        "config" => Kind::Config,
        "shell" => Kind::Shell,
        other => return Err(format!("unknown kind of Serena tool {other:?}")),
    })
}

/// Reads a `serena.yaml`.
pub fn parse(text: &str) -> Result<Table, String> {
    let parsed = crate::yaml::parse_strict(text).map_err(|e| e.to_string())?;
    let data: Data = serde_json::from_value(parsed.value).map_err(|e| e.to_string())?;
    let mut languages = Vec::new();
    for l in data.languages {
        let typescript = match l.typescript.as_deref() {
            None | Some("any") => TypeScript::Any,
            Some("up-to-6") => TypeScript::UpTo6,
            Some("from-7") => TypeScript::From7,
            Some(other) => return Err(format!("{}: typescript {other:?}", l.id)),
        };
        let provider = match l.provider {
            ProviderData::Forge { forge } => Provider::Forge(forge),
            ProviderData::Named(n) if n == "serena" => Provider::Serena,
            ProviderData::Named(n) => return Err(format!("{}: provider {n:?}", l.id)),
        };
        languages.push(Language {
            id: l.id,
            pack: l.pack,
            files: l.files,
            exts: l.exts,
            typescript,
            provider,
        });
    }
    let mut tools = BTreeMap::new();
    for (k, names) in &data.tools {
        let kind = kind_named(k)?;
        for n in names {
            if tools.insert(n.clone(), kind).is_some() {
                return Err(format!("Serena tool {n} is of two kinds"));
            }
        }
    }
    let mut refused = BTreeMap::new();
    for (k, reason) in data.refused {
        kind_named(&k)?;
        refused.insert(k, reason);
    }
    Ok(Table {
        languages,
        tools,
        refused,
    })
}

/// The built-in packs' table (one pack holds it).
pub fn table() -> &'static Table {
    static TABLE: LazyLock<Table> = LazyLock::new(|| {
        crate::builtin_data_files(FILE)
            .into_iter()
            .find_map(|(_, bytes)| parse(std::str::from_utf8(bytes).ok()?).ok())
            .unwrap_or_default()
    });
    &TABLE
}

/// Every language Serena serves.
pub fn all_languages() -> &'static [Language] {
    &table().languages
}

/// The language Serena serves under `id`.
pub fn language(id: &str) -> Option<&'static Language> {
    all_languages().iter().find(|l| l.id == id)
}

/// The project's languages: those whose pack is active or whose manifest the project has
/// (`has_file` takes a glob of the repository root's files).
pub fn languages(
    pack_active: impl Fn(&str) -> bool,
    has_file: impl Fn(&str) -> bool,
    typescript_major: Option<u32>,
) -> Vec<Language> {
    forge_core::serena::languages(all_languages(), pack_active, has_file, typescript_major)
}

/// The kind of a Serena tool (its name without the `mcp__serena__` prefix). A tool the table
/// does not know (a newer Serena) is taken as one that may edit any file.
pub fn kind(tool: &str) -> Kind {
    table().tools.get(tool).copied().unwrap_or(Kind::MultiEdit)
}

/// What the agent reads when it calls a tool of a refused kind; None: the kind is not refused.
pub fn refusal(kind: Kind) -> Option<&'static str> {
    let name = match kind {
        Kind::Read => "read",
        Kind::Edit => "edit",
        Kind::MultiEdit => "multi-edit",
        Kind::Memory => "memory",
        Kind::Config => "config",
        Kind::Shell => "shell",
    };
    table().refused.get(name).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_pack_holds_the_table_and_it_reads() {
        let files = crate::builtin_data_files(FILE);
        assert_eq!(files.len(), 1, "{files:?}");
        parse(std::str::from_utf8(files[0].1).unwrap()).unwrap();
    }

    #[test]
    fn languages_from_packs_and_manifests() {
        let l = languages(|p| p == "python", |f| f == "go.mod", None);
        let ids: Vec<&str> = l.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["python_ty", "go"]);
        assert_eq!(l[0].provider, Provider::Forge(vec!["ty".into()]));
        // TypeScript: one server by the project's TypeScript (none installed: up to 6)
        let ts = |m| -> Vec<String> {
            languages(|p| p == "typescript", |_| false, m)
                .into_iter()
                .map(|l| l.id)
                .collect()
        };
        assert_eq!(ts(None), ["typescript"]);
        assert_eq!(ts(Some(5)), ["typescript"]);
        assert_eq!(ts(Some(7)), ["typescript_tsgo"]);
    }

    #[test]
    fn kinds() {
        assert_eq!(kind("find_symbol"), Kind::Read);
        assert_eq!(kind("replace_symbol_body"), Kind::Edit);
        assert_eq!(kind("rename_symbol"), Kind::MultiEdit);
        assert_eq!(kind("something_new"), Kind::MultiEdit);
        assert_eq!(kind("execute_shell_command"), Kind::Shell);
        assert_eq!(kind("write_memory"), Kind::Memory);
        assert_eq!(kind("activate_project"), Kind::Config);
        assert_eq!(
            refusal(Kind::Shell),
            Some("Run commands with Bash in this project.")
        );
        assert!(refusal(Kind::Config).is_some_and(|r| r.contains("use its code tools")));
        assert_eq!(refusal(Kind::Read), None);
    }

    #[test]
    fn the_role_of_serena_s_code_follows_the_languages() {
        // packs/code/roles/serena-code.yaml: one part per language, its extensions as globs
        let role = crate::builtin_file("code/roles/serena-code.yaml").expect("the role");
        let role: serde_json::Value = crate::yaml::parse_strict(std::str::from_utf8(role).unwrap())
            .unwrap()
            .value;
        let parts = role["config"].as_array().unwrap();
        assert_eq!(parts.len(), all_languages().len());
        for (l, part) in all_languages().iter().zip(parts) {
            let re = part["from"][0]["regex"].as_str().unwrap();
            assert!(re.ends_with(&format!("^- {}$", l.id)), "{re}");
            let want: Vec<String> = l.exts.iter().map(|e| format!("*[!/].{e}")).collect();
            let got: Vec<String> = part["patterns"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap().to_string())
                .collect();
            assert_eq!(got, want, "{}", l.id);
        }
    }
}
