//! The capability selector (05.35–05.46): the port that decides the relevant gate. It receives a digest and
//! statements and returns one value per statement. Its one implementation, [`ModelSelector`], speaks the protocol
//! the selector configuration names to its endpoint, with the stored key, over HTTP; the engine holds no vendor
//! client and no model.

use std::collections::BTreeMap;
use std::fmt;

use forge_core::ids::CapabilityId;
use forge_core::world::World;
use forge_core::world::env::Switch;
use forge_core::world::http::{Http, HttpError, JsonPost};
use serde_json::{Map, Value, json};

use crate::config::{Protocol, SelectorConfig};
use crate::digest::Digest;
use crate::error::{SelectorError, SelectorUnusable};
use crate::store::{OffReason, SelectorKey, SelectorState, SelectorStore};

/// The largest selector reply read (policy).
const REPLY_LIMIT: u64 = 1 << 20;

/// A statement's key in a selector call: `<capability id>#<index in its relevant list>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StatementKey(String);

impl StatementKey {
    /// The key of statement `index` of `capability`.
    pub fn of(capability: &CapabilityId, index: usize) -> StatementKey {
        StatementKey(format!("{capability}#{index}"))
    }

    /// The key as sent.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One statement asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    /// Its key.
    pub key: StatementKey,
    /// Its text.
    pub text: String,
}

/// One selector call: the digest and every statement of every candidate capability (05.35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectorCall {
    /// What the selector reads about the task.
    pub digest: Digest,
    /// The statements, in candidate order then `relevant` order.
    pub statements: Vec<Statement>,
}

/// The selector's answer: a value per statement it answered. A value is kept as given; whether it is between 0
/// and 1 is the selection's to judge (05.20).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectorAnswer {
    /// The values, by statement key.
    pub values: BTreeMap<StatementKey, f64>,
}

/// The port.
pub trait CapabilitySelector {
    /// The values of `call`'s statements, in one selector call; never retried (05.46).
    fn answer(&self, call: &SelectorCall) -> Result<SelectorAnswer, SelectorError>;
}

/// The configured selector: the protocol its configuration names, at its endpoint, with the stored key.
pub struct ModelSelector<'a> {
    config: SelectorConfig,
    key: SelectorKey,
    http: &'a Http,
}

impl fmt::Debug for ModelSelector<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelSelector").field("config", &self.config).field("key", &self.key).finish_non_exhaustive()
    }
}

/// The selector of this machine.
pub enum SelectorHere<'a> {
    /// Asked, through this port.
    On(Box<dyn CapabilitySelector + 'a>),
    /// Not asked, and why.
    Off(OffReason),
}

impl fmt::Debug for SelectorHere<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelectorHere::On(_) => f.write_str("On"),
            SelectorHere::Off(why) => write!(f, "Off({why:?})"),
        }
    }
}

impl<'a> SelectorHere<'a> {
    /// Whether the selector is asked on the machine of `world` (05.34, 05.36, 05.47): the one answer a trigger and
    /// `forge status` read.
    pub fn of(world: &'a World) -> Result<SelectorHere<'a>, SelectorUnusable> {
        if world.env.capabilities() == Switch::Off {
            return Ok(SelectorHere::Off(OffReason::SwitchedOff));
        }
        let config = SelectorConfig::load(world.home.selector_configuration().as_deref())?;
        Ok(match SelectorStore::new(&world.home).state(&config.disclosure())? {
            SelectorState::On(key) => SelectorHere::On(Box::new(ModelSelector::new(config, key, &world.http))),
            SelectorState::Off(why) => SelectorHere::Off(why),
        })
    }
}

/// HTTP statuses the selector answers with, by what they mean (05.43–05.45).
mod status {
    pub(super) const OK: u16 = 200;
    pub(super) const UNAUTHORIZED: u16 = 401;
    pub(super) const FORBIDDEN: u16 = 403;
    pub(super) const TOO_MANY_REQUESTS: u16 = 429;
    pub(super) const SERVICE_UNAVAILABLE: u16 = 503;
    pub(super) const OVERLOADED: u16 = 529;
}

impl<'a> ModelSelector<'a> {
    /// The selector of `config`, asked with `key` through `http`.
    pub fn new(config: SelectorConfig, key: SelectorKey, http: &'a Http) -> ModelSelector<'a> {
        ModelSelector { config, key, http }
    }
}

impl CapabilitySelector for ModelSelector<'_> {
    fn answer(&self, call: &SelectorCall) -> Result<SelectorAnswer, SelectorError> {
        if call.statements.is_empty() {
            return Ok(SelectorAnswer::default());
        }
        let body = match self.config.protocol {
            Protocol::Noul => noul::body(&self.config.model, call),
        };
        let body = serde_json::to_vec(&body).map_err(|e| SelectorError::Unparsable(e.to_string()))?;
        let reply = self
            .http
            .post_json(&JsonPost {
                url: &self.config.endpoint,
                bearer: Some(self.key.expose()),
                body: &body,
                timeout: self.config.timeout,
                limit: REPLY_LIMIT,
            })
            .map_err(|e| match e {
                HttpError::TimedOut => SelectorError::TimedOut(self.config.timeout),
                other => SelectorError::Unreachable(other.to_string()),
            })?;
        match reply.status {
            status::OK => {}
            s @ (status::UNAUTHORIZED | status::FORBIDDEN) => {
                return Err(SelectorError::KeyRefused(s));
            }
            s @ status::TOO_MANY_REQUESTS => return Err(SelectorError::RateLimited(s)),
            s @ (status::SERVICE_UNAVAILABLE | status::OVERLOADED) => {
                return Err(SelectorError::Overloaded(s));
            }
            s => return Err(SelectorError::Refused(s)),
        }
        let value: Value = serde_json::from_slice(&reply.body).map_err(|e| SelectorError::Unparsable(e.to_string()))?;
        match self.config.protocol {
            Protocol::Noul => noul::read(&value, call),
        }
    }
}

/// The `noul` protocol: the digest as a state whose fields are named for what they are, one probability question
/// per statement about what is asked now.
mod noul {
    use super::{Map, SelectorAnswer, SelectorCall, SelectorError, Value, json};

    /// The state's first field: who is talking to whom, and which field is the user's message.
    const SITUATION: &str = "A user is working with a coding agent in their repository. `user_message` is the \
                             user's latest message to the agent.";
    /// Each question's task: what "the task" in a statement is.
    const TASK: &str = "What the user wants the agent to do now, from `user_message` (read with \
                        `agent_previous_answer` and `agent_recent_actions` when they are there).";
    /// The criteria, the same for every statement: it must hold for what is asked now, not merely share its topic.
    const TRUE: &str = "The statement holds for what the user asks the agent to do now.";
    const FALSE: &str = "What the user asks now is something else; at most it shares a topic with the statement.";

    pub(super) fn body(model: &str, call: &SelectorCall) -> Value {
        let mut state = Map::new();
        state.insert("situation".into(), json!(SITUATION));
        state.insert("user_message".into(), json!(call.digest.request));
        if let Some(a) = &call.digest.previous_answer {
            state.insert("agent_previous_answer".into(), json!(a));
        }
        if !call.digest.recent_actions.is_empty() {
            state.insert("agent_recent_actions".into(), json!(call.digest.recent_actions));
        }
        let questions: Map<String, Value> = call
            .statements
            .iter()
            .map(|s| {
                (
                    s.key.as_str().to_owned(),
                    json!({"type": "noul",
                           "instructions": {"task": TASK, "statement": s.text},
                           "criteria": {"true": TRUE, "false": FALSE}}),
                )
            })
            .collect();
        json!({"model": model, "state": state, "questions": questions})
    }

    /// The values the answer gives for the call's statements; one it leaves out, or gives as a non-number, is
    /// absent.
    pub(super) fn read(v: &Value, call: &SelectorCall) -> Result<SelectorAnswer, SelectorError> {
        let answers = v
            .get("answers")
            .and_then(Value::as_object)
            .ok_or_else(|| SelectorError::Unparsable("no `answers` object".to_owned()))?;
        let values = call
            .statements
            .iter()
            .filter_map(|s| {
                let n = answers.get(s.key.as_str())?.get("noul")?.as_f64()?;
                Some((s.key.clone(), n))
            })
            .collect();
        Ok(SelectorAnswer { values })
    }
}
