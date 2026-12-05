//! Declared data (spec 02, `data/<name>.yaml`): the merged entries of every loaded pack's file of a name, given to
//! the code whose entry declares it, read in the type the code registered its schema with.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{SdkError, Slot};

/// The data a call may read: data name → its merged entries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DataSet(BTreeMap<String, Value>);

impl DataSet {
    /// The data of these names.
    pub fn new(data: BTreeMap<String, Value>) -> DataSet {
        DataSet(data)
    }

    /// The data `name`, read as `T`; an undeclared name is [`SdkError::Undeclared`] (spec 08.57).
    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Result<T, SdkError> {
        let value =
            self.0.get(name).ok_or_else(|| SdkError::Undeclared { slot: Slot::Data, name: name.to_owned() })?;
        T::deserialize(value).map_err(|e| SdkError::DataShape { name: name.to_owned(), message: e.to_string() })
    }

    /// Every name and its entries.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }
}
