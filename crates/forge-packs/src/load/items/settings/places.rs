//! Where the settings a check reads are (04.50): files with their formats, or a tool's configuration files.

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments};

use crate::ids::ToolId;
use crate::issues::ptr;
use crate::load::cond::At;
use crate::load::file_test;
use crate::load::items::compile::Compile;
use crate::model::settings::{Place, Places};
use crate::model::values::DataFormat;
use crate::wire::rule as wr;
use crate::wire::settings as ws;

impl Compile<'_, '_> {
    /// The files checked whole, the entry's or else the rule's, are named, and each has a format.
    pub(super) fn whole_files(&mut self, w: &ws::Settings, scope: Option<&wr::Scope>, p: &str) -> Option<()> {
        let (list, pointer) = match (&w.entry.set.files, scope.and_then(|s| s.reads.files.as_ref())) {
            (Some(own), _) => (own.as_slice(), ptr(p, "files")),
            (None, Some(scope)) => (scope.as_slice(), "/scope/files".to_owned()),
            (None, None) => {
                return self.refused(p, "nothing says which files are checked: write files, or settings (04.50)");
            }
        };
        let at = At { file: self.file, pointer, site: () };
        file_test::with_format(list, &at, &self.ctx.names, &mut self.ctx.issues)
    }

    /// Where the settings are (04.50): files, the first there is of them, or a tool's configuration files.
    pub(super) fn places(&mut self, w: &ws::Places, p: &str) -> Option<Places> {
        match w {
            ws::Places::Tool(tool) => self.ctx.resolve::<ToolId>(tool, self.file, p.to_owned()).map(Places::Tool),
            ws::Places::Files(files) => {
                if !files.iter().any(|f| matches!(f, ws::File::Table(_))) {
                    return self
                        .refused(p, "these files are checked whole: name them in files, without settings (04.50)");
                }
                self.files(files, p).map(Places::Files)
            }
            ws::Places::First(ws::First { first }) => {
                let p = ptr(p, "first");
                let places = self.files(first, &p)?;
                if let Some(i) = places.iter().position(|place| !place.file.is_literal()) {
                    let why = format!("{} is a pattern: first takes paths (04.50)", places[i].file);
                    return self.refused(p, why);
                }
                Some(Places::First(places))
            }
        }
    }

    fn files(&mut self, files: &[ws::File], p: &str) -> Option<Vec<Place>> {
        let mut places = Vec::new();
        for (i, file) in files.iter().enumerate() {
            let p = ptr(p, i);
            match file {
                ws::File::Whole(file) => places.push(self.place(file, None, &p)),
                ws::File::Table(ws::Table { files, key }) => {
                    places.extend(files.as_slice().iter().map(|file| self.place(file, Some(key), &p)));
                }
            }
        }
        places.into_iter().collect()
    }

    fn place(&mut self, file: &Glob, key: Option<&Segments>, p: &str) -> Option<Place> {
        let format = self.format(file.as_str(), p)?;
        // an INI file's section is one name
        if let Some(key) = key.filter(|k| format == DataFormat::Ini && k.segments().len() > 1) {
            let why = format!("{file} is an INI file: its key is one section's name, not {key} (04.50)");
            return self.refused(ptr(p, "key"), why);
        }
        Some(Place { file: file.clone(), format, key: key.map(KeyPath::from) })
    }
}
