//! What Forge's layer says to the runs Forge starts (06.60): the codes it could not state as the rule names them, given
//! as findings of its own code, which are taken out of what the tool reported.

use std::collections::BTreeMap;

use serde_json::Value;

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
    /// The codes stated under another name, each with it.
    stated_as: Vec<(String, String)>,
}

impl LayerSays {
    /// Takes the layer's own findings out of `hits`, and gives the others the codes the rules name.
    pub fn take(hits: &mut Vec<Hit>) -> LayerSays {
        let mut says = LayerSays::default();
        hits.retain(|hit| {
            let own = hit.code.as_deref() == Some(LAYER_CODE);
            if own {
                says.hear(&hit.message);
            }
            !own
        });
        for code in hits.iter_mut().filter_map(|hit| hit.code.as_mut()) {
            if let Some((asked, _)) = says.stated_as.iter().find(|(_, name)| name == code) {
                code.clone_from(asked);
            }
        }
        says
    }

    /// What the layer of a printed config says: the options of its own code there (`settings` finds what the config holds at a code).
    pub fn printed<'v>(settings: impl Fn(&str) -> Option<&'v Value>) -> LayerSays {
        let mut says = LayerSays::default();
        let stated = settings(LAYER_CODE).and_then(Value::as_array);
        stated.into_iter().flatten().filter_map(Value::as_str).for_each(|message| says.hear(message));
        says
    }

    /// One message of the layer; the reader may repeat the finding's code after its text.
    fn hear(&mut self, message: &str) {
        match message.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["unstated", code, ..] => {
                let plugin = code.rsplit_once('/').map_or("", |(plugin, _)| plugin);
                self.unstated.insert((*code).to_owned(), Lack::Plugin(plugin.to_owned()));
            }
            ["untyped", code, ..] => {
                self.unstated.insert((*code).to_owned(), Lack::Types);
            }
            ["stated", code, name, ..] => self.stated_as.push(((*code).to_owned(), (*name).to_owned())),
            _ => {}
        }
    }

    /// The names the project's config gives `code`, beside its own.
    pub fn names<'s>(&'s self, code: &'s str) -> impl Iterator<Item = &'s str> {
        self.stated_as.iter().filter(move |(asked, _)| asked == code).map(|(_, name)| name.as_str())
    }

    /// Adds what another run's layer said.
    pub fn extend(&mut self, other: LayerSays) {
        self.unstated.extend(other.unstated);
        self.stated_as.extend(other.stated_as);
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
