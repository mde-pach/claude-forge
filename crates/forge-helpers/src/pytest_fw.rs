//! Where pytest reads its settings (the builtin data `pytest`'s `config`), for the ratchet.

use forge_packs::builtin_data::ConfigPlace;

/// What the ratchet reads of pytest (builtin data `pytest`,
/// `packs/python/pytest/builtins/pytest.yaml`).
#[derive(serde::Deserialize)]
struct PytestData {
    /// Where pytest reads its settings, in its order.
    config: Vec<ConfigPlace>,
}

/// Where pytest reads its settings, in its order (the builtin data `pytest`'s `config`).
pub fn places(root: Option<&std::path::Path>) -> Result<Vec<ConfigPlace>, String> {
    let d: PytestData = forge_packs::builtin_data::read("pytest", root)?;
    Ok(d.config)
}
