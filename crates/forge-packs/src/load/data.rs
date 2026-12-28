//! Data files: read and merged by top-level key (02.31, 02.37), then checked against their consumers (02.38).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::Ctx;
use super::items::RELATED_KEY;
use super::layout::Layout;
use crate::fields::{refusal, schema_of};
use crate::ids::{DataName, LanguageId};
use crate::issues::{FileRef, Issues, ptr};
use crate::model::data::{EngineData, LanguageBlocks, TEST_BLOCKS};
use crate::model::ecosystem::Language;
use crate::model::file_set::RelatedRule;
use crate::model::tool_findings::{Findings, is_reader};
use crate::source::{Kind, TreeFile};
use crate::wire::shape::Shape;

/// Each data name's files, with their values as read.
pub(super) type DataFiles = BTreeMap<DataName, Vec<(FileRef, Value)>>;

/// Each data name's entries, by key.
pub(super) type DataSet = BTreeMap<DataName, BTreeMap<String, Value>>;

/// 02.37, 02.31: data files merged by top-level key; a key twice in packs is refused, the project layer's replaces.
pub(super) fn read_data(layout: &Layout, ctx: &mut Ctx<'_>) -> (DataSet, DataFiles) {
    let mut merged: BTreeMap<DataName, BTreeMap<String, (Value, FileRef)>> = BTreeMap::new();
    let mut files = DataFiles::new();
    let in_packs = layout.packs.values().flat_map(|dir| dir.items.by_kind.get(&Kind::Data).into_iter().flatten());
    for (stem, file) in in_packs {
        let Some((name, map)) = read_file(stem, file, &mut files, ctx) else { continue };
        let slot = merged.entry(name.clone()).or_default();
        for (k, v) in map {
            if let Some((_, prev)) = slot.get(&k) {
                let m = format!("the data {name} key {k} is already defined in {prev} (02.37)");
                ctx.issues.error(&file.file, ptr("", &k), m);
                continue;
            }
            slot.insert(k, (v, file.file.clone()));
        }
    }
    for (stem, file) in layout.layer.by_kind.get(&Kind::Data).into_iter().flatten() {
        let Some((name, map)) = read_file(stem, file, &mut files, ctx) else { continue };
        merged.entry(name).or_default().extend(map.into_iter().map(|(k, v)| (k, (v, file.file.clone()))));
    }
    let out = merged.into_iter().map(|(n, m)| (n, m.into_iter().map(|(k, (v, _))| (k, v)).collect())).collect();
    (out, files)
}

/// One data file's name and entries, kept in `files` as read.
fn read_file(
    stem: &str,
    file: &TreeFile,
    files: &mut DataFiles,
    ctx: &mut Ctx<'_>,
) -> Option<(DataName, Map<String, Value>)> {
    let name = DataName::parse(stem).map_err(|e| ctx.issues.error(&file.file, "", e.to_string())).ok()?;
    let Value::Object(map) = ctx.reader.yaml_of(&file.file, file.content.as_bytes(), &mut ctx.issues)? else {
        ctx.issues.error(&file.file, "", "a data file is a mapping of entries (02 data/<name>.yaml)");
        return None;
    };
    files.entry(name.clone()).or_default().push((file.file.clone(), Value::Object(map.clone())));
    Some((name, map))
}

/// 02.38: every data name has a consumer, and each file matches the consumer's schema.
pub(super) fn check_data(data: &DataSet, files: &DataFiles, ctx: &mut Ctx<'_>) {
    // The engine data (03.56): the engine reads it, each name in its type.
    let engine: BTreeMap<DataName, Value> =
        EngineData::schemas().into_iter().filter_map(|(n, schema)| Some((DataName::parse(n).ok()?, schema))).collect();
    ctx.names.data_read.extend(engine.keys().cloned());
    for name in data.keys() {
        let list = files.get(name).map(Vec::as_slice).unwrap_or_default();
        // a reader of findings is there for the tools of a project (06.169)
        if list.iter().all(|(_, value)| is_reader(value)) {
            ctx.readers.insert(name.clone());
        } else if !ctx.names.data_read.contains(name) {
            let m = format!("no code entry, rule enforcement or tool reads the data {name} (02.38)");
            list.iter().for_each(|(file, _)| ctx.issues.error(file, "", m.clone()));
            continue;
        }
        if ctx.related_data.contains(name) {
            check_related(list, &mut ctx.issues);
        }
        let reader = || ctx.readers.contains(name).then(schema_of::<Findings>);
        let schema = engine.get(name).cloned().or_else(reader).or_else(|| ctx.inventory.data_schema(name));
        check_schema(name, schema, list, ctx);
    }
}

/// 03.63: the test blocks of a language, which has a grammar, compile for it.
pub(super) fn check_test_blocks(files: &DataFiles, languages: &BTreeMap<LanguageId, Language>, ctx: &mut Ctx<'_>) {
    let written = files.iter().filter(|(name, _)| name.as_str() == TEST_BLOCKS).flat_map(|(_, list)| list);
    for (file, value) in written {
        for (id, blocks) in value.as_object().into_iter().flatten() {
            let grammar = LanguageId::parse(id).ok().and_then(|id| languages.get(&id)?.grammar.as_deref());
            let Some(grammar) = grammar else {
                ctx.issues.error(file, ptr("", id), format!("no language {id} with a grammar is loaded (03.63)"));
                continue;
            };
            // blocks that do not read are reported with their file's schema
            for (block, search) in LanguageBlocks::deserialize(blocks).into_iter().flatten() {
                let at = ptr(&ptr("", id), <&str>::from(block));
                ctx.check_ast_rule(file, ptr(&at, "rule"), &search.compiled(grammar));
            }
        }
    }
}

/// 04.129: the `related` entries of a data `files_via` names are related-file rules.
fn check_related(list: &[(FileRef, Value)], issues: &mut Issues) {
    for (file, rules) in list.iter().filter_map(|(file, value)| Some((file, value.get(RELATED_KEY)?))) {
        if let Some((at, why)) = refusal::<Vec<RelatedRule>>(rules) {
            issues.error(file, format!("{}{at}", ptr("", RELATED_KEY)), format!("{why} (04.129)"));
        }
    }
}

/// Each file of `name` matches its consumer's `schema`; what the schema cannot say (a pattern that does not compile),
/// the consumer's type says.
fn check_schema(name: &DataName, schema: Option<Value>, list: &[(FileRef, Value)], ctx: &mut Ctx<'_>) {
    let Some(shape) = schema.and_then(|s| Shape::new(s).ok()) else { return };
    for (file, value) in list {
        let mut errors = shape.errors(value);
        if errors.is_empty() {
            let reader = || ctx.readers.contains(name).then(|| refusal::<Findings>(value)).flatten();
            let refused = EngineData::refusal(name.as_str(), value).or_else(reader);
            let refused = refused.or_else(|| ctx.inventory.data_refusal(name, value));
            errors.extend(refused);
        }
        for (at, message) in errors {
            ctx.issues.error(file, at, message);
        }
    }
}
