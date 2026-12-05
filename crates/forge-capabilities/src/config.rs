//! The selector configuration (spec 05 Formats, "Selector configuration"; 05.47): which implementation of the
//! port speaks to which service, with which model, the variable its key is read from and how long a call is
//! waited for. Forge ships one as data; `<config>/selector.yaml` replaces it whole. And the disclosure built
//! from it (05.37, 05.38).

use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::world::env::Env;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::digest::DigestLimits;
use crate::error::{ConfigError, Origin};

/// The shipped configuration, embedded in Forge.
const SHIPPED: &str = include_str!("../data/selector.yaml");
/// Its name in messages.
const SHIPPED_NAME: &str = "selector.yaml";
/// The configuration file's name under the config root (spec 12).
pub const SELECTOR_FILE: &str = "selector.yaml";
/// The config root's own directory under `$XDG_CONFIG_HOME` or `~/.config` (spec 12.49).
const CONFIG_DIR: &str = "forge";
/// A selector call's wait when the file sets none.
const DEFAULT_TIMEOUT_MS: u64 = 1500;

/// The port implementations Forge has: how a selector call is framed and its answer read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    /// One HTTPS POST with one probability question per statement; the answer's `answers.<key>.noul` is the value
    /// (from 0 to 1) that the statement holds.
    Noul,
}

/// The file's shape.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    protocol: Protocol,
    endpoint: String,
    model: String,
    key_variable: String,
    timeout_ms: Option<u64>,
}

/// The selector configuration in effect on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectorConfig {
    /// The port implementation.
    pub protocol: Protocol,
    /// Where selector calls go.
    pub endpoint: String,
    /// The model the service is asked to use.
    pub model: String,
    /// The variable `forge apply --user` reads the key from (05.39); never read by a hook (05.42).
    pub key_variable: String,
    /// How long one selector call is waited for.
    #[serde(serialize_with = "millis")]
    pub timeout: Duration,
}

fn millis<S: serde::Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u128(d.as_millis())
}

impl SelectorConfig {
    /// The configuration Forge ships.
    pub fn shipped() -> Result<SelectorConfig, ConfigError> {
        SelectorConfig::parse(SHIPPED, Origin::Embedded(SHIPPED_NAME))
    }

    /// The configuration at `file` (the config root's `selector.yaml`), else the shipped one when there is no
    /// such file or no config root (05.47, 12.49).
    pub fn load(file: Option<&Path>) -> Result<SelectorConfig, ConfigError> {
        let Some(file) = file else { return SelectorConfig::shipped() };
        match std::fs::read_to_string(file) {
            Ok(text) => SelectorConfig::parse(&text, Origin::File(file.to_path_buf())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => SelectorConfig::shipped(),
            Err(source) => Err(ConfigError::Read { path: file.to_path_buf(), source }),
        }
    }

    fn parse(text: &str, origin: Origin) -> Result<SelectorConfig, ConfigError> {
        let parsed = forge_core::yaml::parse_strict(text)
            .map_err(|source| ConfigError::Yaml { origin: origin.clone(), source })?;
        let shape = |message: String| ConfigError::Shape { origin: origin.clone(), message };
        let file: ConfigFile = serde_json::from_value(parsed.value).map_err(|e| shape(e.to_string()))?;
        for (field, value) in [("endpoint", &file.endpoint), ("model", &file.model), ("key_variable", &file.key_variable)]
        {
            if value.trim().is_empty() {
                return Err(shape(format!("`{field}` is empty")));
            }
        }
        let timeout_ms = file.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
        if timeout_ms == 0 {
            return Err(shape("`timeout_ms` must be at least 1".to_owned()));
        }
        Ok(SelectorConfig {
            protocol: file.protocol,
            endpoint: file.endpoint,
            model: file.model,
            key_variable: file.key_variable,
            timeout: Duration::from_millis(timeout_ms),
        })
    }

    /// The configuration as it enters a request hash (05.64): every field, the key excepted (it is not here).
    pub(crate) fn as_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// The disclosure the person consents to (spec 05 Formats, "The disclosure"): what each selector call sends,
    /// and where. A changed endpoint is a changed disclosure, so consent is asked again (05.38).
    pub fn disclosure(&self) -> String {
        let l = DigestLimits::STANDARD;
        format!(
            "On each prompt, and when Claude leaves plan mode, starts a subagent or a task, or runs a command that \
             fails, Forge asks the capability selector ({endpoint}) which capabilities not given yet the task needs. \
             Each call sends the first {request} characters of the prompt (or of the plan, the subagent's task, the \
             task's title and description, or the failed command's description), Claude's last answer's first \
             {answer}, the newest {actions} tool calls of the last turn (each as the tool and its file, or a \
             command's program and subcommand) and the capabilities' relevance statements; never a file's content, \
             a command's arguments or a tool's output.",
            endpoint = self.endpoint,
            request = thousands(l.request_chars),
            answer = thousands(l.answer_chars),
            actions = l.actions,
        )
    }
}

/// `8000` as `8,000`.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `<config>/selector.yaml` (spec 12.49): the config root is `$XDG_CONFIG_HOME/forge`, else `~/.config/forge`; a
/// relative or empty `XDG_CONFIG_HOME` is ignored. `None` without a home directory.
pub fn config_file(env: &Env) -> Option<PathBuf> {
    let xdg = env.get("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let root = match xdg {
        Some(x) => x.join(CONFIG_DIR),
        None => env.home_dir()?.join(".config").join(CONFIG_DIR),
    };
    Some(root.join(SELECTOR_FILE))
}
