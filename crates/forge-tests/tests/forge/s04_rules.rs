//! Spec chapter 04: rules and policies (spec/04-rules-and-policies.md).
//!
//! One test per behaviour, named `s04_<M>_<slug>` after behaviour 04.M: the rules in `rules`, the policies in
//! `policies`.

// Not observable: 04.117 (a sandbox value is pack code, which no repository can supply).
// Elsewhere: 04.89 (no policy applies at user level) in 09.10's test.

mod policies;
mod rules;
