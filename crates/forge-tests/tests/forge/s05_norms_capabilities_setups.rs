//! Spec chapter 05: norms, capabilities and setups (spec/05-norms-capabilities-setups.md).
//!
//! One test per behaviour, named `s05_<M>_<slug>` after behaviour 05.M: norms in `norms`, capabilities in
//! `capabilities`, catalogues in `catalogues`, setups in `setups`.
//!
//! Not observable: 05.62 (what no test may ask of a capability), 05.108 (a setup's action is pack code, which no
//! repository can supply). 05.88 is explained in `setups`; 05.70 (a proposal at a terminal) is in 10.83's tests. What the selector is sent and what its
//! answers deliver are in `selection`, against the harness's loopback selector (`forge_tests::Selector`).

mod capabilities;
mod catalogues;
mod migrations;
mod norms;
mod selection;
mod setups;

/// The defaults line (05, Definitions).
const DEFAULTS_LINE: &str = "These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.";
