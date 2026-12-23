//! What Forge writes and reads beside one run of an operation (06 Formats, "Runs"): the run's scratch directory, the
//! files its reader has written for it (`writes`), the report the tool leaves there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_packs::model::tool_reader::{Reader, ReportFile, WrittenFrom};
use forge_packs::model::values::DataEntry;
use forge_sdk::SdkError;
use serde_json::Value;

/// The files of one run, all in its scratch directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFiles {
    /// The directory.
    pub(crate) scratch: PathBuf,
    /// The report the tool leaves, when its reader reads one.
    pub(crate) report: PathBuf,
    /// The files written for it, by the placeholder naming each.
    pub(crate) written: BTreeMap<String, PathBuf>,
    /// The codes its reader keeps, when it keeps some only (`keep`).
    kept: Option<Vec<String>>,
}

impl RunFiles {
    /// The files of a run in `scratch` (which exists) with the files `reader` writes: from a text (a line naming the
    /// code, once per one of `codes`), a data entry (`data`) or blocks of a file of `unit`, the unit's directory.
    pub fn write(
        scratch: &Path,
        reader: Option<&Reader>,
        codes: &[String],
        unit: &Path,
        data: impl Fn(&DataEntry) -> Result<Value, SdkError>,
    ) -> Result<RunFiles, SdkError> {
        let mut written = BTreeMap::new();
        for (name, w) in reader.iter().flat_map(|r| &r.writes) {
            let text = match &w.from {
                WrittenFrom::Text(t) => t.fill_lines(codes, |_, code| code.as_str().into()),
                WrittenFrom::Empty => String::new(),
                WrittenFrom::Data(entry) => forge_core::keypath::text(&data(entry)?),
                WrittenFrom::Blocks { files, keep } => files
                    .iter()
                    .find_map(|f| std::fs::read_to_string(unit.join(f)).ok())
                    .map(|text| kept_blocks(&text, keep))
                    .unwrap_or_default(),
            };
            let path = scratch.join(&w.file);
            std::fs::write(&path, text).map_err(|source| SdkError::Io { path: path.clone(), source })?;
            written.insert(name.clone(), path);
        }
        let report = match reader.map(|r| &r.report) {
            Some(ReportFile::Named(name)) => scratch.join(name),
            _ => scratch.join("report"),
        };
        let kept = reader.and_then(|r| r.keep.as_ref()).map(&data).transpose()?;
        let code = |c: Value| c.as_str().map(str::to_owned);
        let kept = kept.map(|v| v.as_array().into_iter().flatten().cloned().filter_map(code).collect());
        Ok(RunFiles { scratch: scratch.to_owned(), report, written, kept })
    }

    /// Whether the reader keeps a finding of `code`: every one, or one of the codes its `keep` names.
    pub fn keeps(&self, code: Option<&str>) -> bool {
        self.kept.as_ref().is_none_or(|kept| code.is_some_and(|c| kept.iter().any(|k| k == c)))
    }

    /// The text of the report `reader` reads, when it reads one and the tool left it.
    pub fn report(&self, reader: &Reader) -> Option<String> {
        if reader.report == ReportFile::Output {
            return None;
        }
        std::fs::read_to_string(&self.report).ok()
    }

    /// Where the reader's copies of the files it is given go.
    pub fn copies(&self) -> PathBuf {
        self.scratch.join("copies")
    }
}

/// The top-level blocks of a YAML file whose key is one of `keep`, as written (a block: its key's line and the
/// indented, blank or comment lines after it).
fn kept_blocks(text: &str, keep: &[String]) -> String {
    let mut out = String::new();
    let mut kept = false;
    for line in text.split_inclusive('\n') {
        let top = !line.starts_with([' ', '\t', '#', '\n', '\r']) && !line.trim().is_empty();
        if top {
            let key = line.split_once(':').map_or("", |(k, _)| k.trim().trim_matches(['"', '\'']));
            kept = keep.iter().any(|k| k == key);
        }
        if kept {
            out.push_str(line);
        }
    }
    out
}
