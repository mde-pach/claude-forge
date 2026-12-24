//! What Forge's layer says to the runs Forge starts (06.60): the codes it could not state as the rule names them, given
//! as findings of its own code, which are taken out of what the tool reported.

use std::collections::BTreeMap;

use crate::read::Hit;

/// The code of a layer's own findings.
const LAYER_CODE: &str = "claude-forge/layer";

/// What the project's config gives nowhere.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lack {
    /// A plugin with the code.
    Plugin(String),
    /// The type information the code's rule reads.
    Types,
}

/// What a run's layer said of its codes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayerSays {
    /// The codes stated nowhere, each with what the project's config lacks for it.
    unstated: BTreeMap<String, Lack>,
}

impl LayerSays {
    /// Takes the layer's own findings out of `hits`, and gives the others the codes the rules name.
    pub fn take(hits: &mut Vec<Hit>) -> LayerSays {
        let mut says = LayerSays::default();
        let mut stated_as: BTreeMap<String, String> = BTreeMap::new();
        hits.retain(|hit| {
            if hit.code.as_deref() != Some(LAYER_CODE) {
                return true;
            }
            // the reader's message may repeat the finding's code after its text
            match hit.message.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["unstated", code, ..] => {
                    let plugin = code.rsplit_once('/').map_or("", |(plugin, _)| plugin);
                    says.unstated.insert((*code).to_owned(), Lack::Plugin(plugin.to_owned()));
                }
                ["untyped", code, ..] => {
                    says.unstated.insert((*code).to_owned(), Lack::Types);
                }
                ["stated", code, name, ..] => {
                    stated_as.insert((*name).to_owned(), (*code).to_owned());
                }
                _ => {}
            }
            false
        });
        for code in hits.iter_mut().filter_map(|hit| hit.code.as_mut()) {
            if let Some(asked) = stated_as.get(code) {
                code.clone_from(asked);
            }
        }
        says
    }

    /// Adds what another run's layer said.
    pub fn extend(&mut self, other: LayerSays) {
        self.unstated.extend(other.unstated);
    }

    /// The codes not stated among those `asked` keeps, by what the project's config lacks.
    pub fn unstated(&self, asked: impl Fn(&str) -> bool) -> BTreeMap<&Lack, Vec<&str>> {
        let mut by_lack: BTreeMap<&Lack, Vec<&str>> = BTreeMap::new();
        for (code, lack) in self.unstated.iter().filter(|(c, _)| asked(c)) {
            by_lack.entry(lack).or_default().push(code);
        }
        by_lack
    }
}

/// What is said of `codes`, not enforced because of what the project's config lacks.
pub fn unstated_text(tool: &str, lack: &Lack, codes: &[&str]) -> String {
    let why = match lack {
        Lack::Plugin(plugin) => format!("has no plugin {plugin} with it"),
        Lack::Types => "gives no type information".to_owned(),
    };
    format!("{} not enforced: the project's {tool} config {why}", codes.join(", "))
}
