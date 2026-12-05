//! `claude-forge use <name>` (05.57–05.59): the text of an active, available capability, selected or not. Writes
//! nothing and downloads nothing; the caller finds the project from the working directory.

use crate::gates::Capabilities;

/// No active, available capability has the name here (or there is no project): stderr, exit 1 (05.59).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("No capability named \"{name}\" is available here.")]
pub struct NotAvailable {
    /// The name asked for.
    pub name: String,
}

/// What `claude-forge use <name>` prints on stdout: the capability's text, ending with one newline (05.57).
pub fn use_capability(capabilities: &Capabilities<'_>, name: &str) -> Result<String, NotAvailable> {
    let cap = capabilities
        .named(name)
        .filter(|c| c.is_available())
        .ok_or_else(|| NotAvailable { name: name.to_owned() })?;
    let mut text = cap.capability.text.trim_end().to_owned();
    text.push('\n');
    Ok(text)
}
