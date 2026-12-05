//! Sandbox entries (spec 04.116, 04.117): which `sandbox.<key>` settings the active policies give on this machine.
//! What is written, and where, is apply's (chapter 10); this decides the values.

use forge_core::ids::RuleId;
use forge_packs::CodeRef;
use forge_packs::ids::CodeName;
use forge_packs::model::code::kind;
use forge_packs::model::items::{Os, Policy, PolicyBody, SandboxValue};
use serde_json::Value;

/// Finds the values of `{<name>}` sandbox entries: the pack extensions of kind `sandbox-value`. Implemented by the
/// caller (the extension registry).
pub trait SandboxValues {
    /// The value the extension finds on this machine; `None`: nothing here.
    fn find(&self, code: &CodeRef<kind::SandboxValue>) -> Option<Value>;
}

/// One setting under `sandbox.`.
#[derive(Debug, Clone, PartialEq)]
pub struct SandboxSetting {
    /// The dotted key under `sandbox`.
    pub key: String,
    /// The value.
    pub value: Value,
    /// The policies that give it, in id order.
    pub policies: Vec<RuleId>,
}

/// Why an entry is not written.
#[derive(Debug, Clone, PartialEq)]
pub enum LeftOut {
    /// Its `sandbox-value` extension found nothing on this machine (04.117: a note).
    NotFound {
        /// The policy.
        policy: RuleId,
        /// The key.
        key: String,
        /// The extension.
        name: CodeName,
    },
    /// Another policy, of a deeper pack (else first in id order), gives the key another value that is not a list to
    /// merge with (resolution 93; packs at one depth never do: refused at load).
    Conflict {
        /// The policy left out.
        policy: RuleId,
        /// The key.
        key: String,
        /// The policy whose value is kept.
        kept: RuleId,
    },
}

/// The sandbox settings of a set of policies.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SandboxSettings {
    /// The settings, in key order of first appearance.
    pub settings: Vec<SandboxSetting>,
    /// The entries left out, each with its reason.
    pub left_out: Vec<LeftOut>,
}

/// The sandbox settings `policies` give on `os` (04.116): entries for another OS are skipped, `{<name>}` values are
/// found by `values` (04.117). Policies are read in id order; list values given by several policies are merged
/// (each item once, in order); any other value is the deepest pack's (resolution 93), else the first policy's.
pub fn sandbox<'a>(
    policies: impl IntoIterator<Item = &'a Policy>,
    os: Os,
    values: &dyn SandboxValues,
) -> SandboxSettings {
    let mut sorted: Vec<&Policy> = policies.into_iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = SandboxSettings::default();
    for &p in &sorted {
        let PolicyBody::Controls { sandbox, .. } = &p.body else {
            continue;
        };
        for e in sandbox.iter().filter(|e| e.os.is_none_or(|o| o == os)) {
            let value = match &e.value {
                SandboxValue::Literal(v) => v.clone(),
                SandboxValue::Found(code) => match values.find(code) {
                    Some(v) => v,
                    None => {
                        out.left_out.push(LeftOut::NotFound {
                            policy: p.id.clone(),
                            key: e.key.clone(),
                            name: code.name().clone(),
                        });
                        continue;
                    }
                },
            };
            match out.settings.iter_mut().find(|s| s.key == e.key) {
                None => out.settings.push(SandboxSetting {
                    key: e.key.clone(),
                    value,
                    policies: vec![p.id.clone()],
                }),
                Some(s) => match (&mut s.value, value) {
                    (Value::Array(have), Value::Array(more)) => {
                        for v in more {
                            if !have.contains(&v) {
                                have.push(v);
                            }
                        }
                        s.policies.push(p.id.clone());
                    }
                    (have, v) if *have == v => s.policies.push(p.id.clone()),
                    (have, v) => {
                        let kept_depth = s
                            .policies
                            .first()
                            .and_then(|k| sorted.iter().find(|x| &x.id == k))
                            .map(|k| k.provenance.owner.depth());
                        if kept_depth.is_some_and(|d| p.provenance.owner.depth() > d) {
                            *have = v;
                            for old in std::mem::replace(&mut s.policies, vec![p.id.clone()]) {
                                out.left_out.push(LeftOut::Conflict {
                                    policy: old,
                                    key: e.key.clone(),
                                    kept: p.id.clone(),
                                });
                            }
                        } else {
                            out.left_out.push(LeftOut::Conflict {
                                policy: p.id.clone(),
                                key: e.key.clone(),
                                kept: s.policies.first().cloned().unwrap_or_else(|| p.id.clone()),
                            });
                        }
                    }
                },
            }
        }
    }
    out
}
