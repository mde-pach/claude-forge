//! The capability selector (05.35–05.46): the port that decides the relevant gate. It receives a digest and
//! statements and returns one value per statement. Its one implementation, [`ModelSelector`], speaks the protocol
//! the selector configuration names to its endpoint, with the stored key, over HTTP; the engine holds no vendor
//! client and no model.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use forge_core::ids::CapabilityId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::config::{Protocol, SelectorConfig};
use crate::digest::Digest;
use crate::error::SelectorError;
use crate::store::SelectorKey;

/// A statement's key in a selector call: `<capability id>#<index in its relevant list>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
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

impl fmt::Display for StatementKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One statement asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Statement {
    /// Its key.
    pub key: StatementKey,
    /// Its text.
    pub text: String,
}

/// One selector call: the digest and every statement of every candidate capability (05.35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectorCall {
    /// What the selector reads about the task.
    pub digest: Digest,
    /// The statements, in candidate order then `relevant` order.
    pub statements: Vec<Statement>,
}

/// The selector's answer: a value per statement it answered. A value is kept as given; whether it is between 0
/// and 1 is the selection's to judge (05.20).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SelectorAnswer {
    /// The values, by statement key.
    pub values: BTreeMap<StatementKey, f64>,
}

/// The port.
pub trait CapabilitySelector {
    /// The values of `call`'s statements, in one selector call; never retried (05.46).
    fn answer(&self, call: &SelectorCall) -> Result<SelectorAnswer, SelectorError>;
}

/// One HTTP POST of a JSON body with a bearer authorization: the part of forge-core's HTTP port the selector
/// needs. The composition root passes the World's client.
pub trait HttpPost {
    /// Posts `request` and returns the status and body of whatever the server answered.
    fn post_json(&self, request: &PostRequest<'_>) -> Result<PostReply, PostError>;
}

/// A JSON POST.
#[derive(Debug)]
pub struct PostRequest<'a> {
    /// Where.
    pub url: &'a str,
    /// The bearer token of the `Authorization` header: the only place the key goes (05.41).
    pub bearer: &'a SelectorKey,
    /// The JSON body.
    pub body: &'a [u8],
    /// The longest the whole exchange may take.
    pub timeout: Duration,
}

/// What the server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostReply {
    /// The HTTP status.
    pub status: u16,
    /// The body.
    pub body: Vec<u8>,
}

/// Why no answer came back.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PostError {
    /// Nothing within the timeout.
    #[error("timed out")]
    TimedOut,
    /// The network, the TLS handshake or the URL failed.
    #[error("{0}")]
    Unreachable(String),
}

/// The configured selector: the protocol its configuration names, at its endpoint, with the stored key.
pub struct ModelSelector<'a> {
    config: &'a SelectorConfig,
    key: SelectorKey,
    http: &'a dyn HttpPost,
}

impl fmt::Debug for ModelSelector<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelSelector").field("config", self.config).field("key", &self.key).finish_non_exhaustive()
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
    pub fn new(config: &'a SelectorConfig, key: SelectorKey, http: &'a dyn HttpPost) -> ModelSelector<'a> {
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
            .post_json(&PostRequest {
                url: &self.config.endpoint,
                bearer: &self.key,
                body: &body,
                timeout: self.config.timeout,
            })
            .map_err(|e| match e {
                PostError::TimedOut => SelectorError::TimedOut(self.config.timeout),
                PostError::Unreachable(why) => SelectorError::Unreachable(why),
            })?;
        match reply.status {
            status::OK => {}
            s @ (status::UNAUTHORIZED | status::FORBIDDEN) => return Err(SelectorError::KeyRefused(s)),
            s @ status::TOO_MANY_REQUESTS => return Err(SelectorError::RateLimited(s)),
            s @ (status::SERVICE_UNAVAILABLE | status::OVERLOADED) => return Err(SelectorError::Overloaded(s)),
            s => return Err(SelectorError::Refused(s)),
        }
        let value: Value =
            serde_json::from_slice(&reply.body).map_err(|e| SelectorError::Unparsable(e.to_string()))?;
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
