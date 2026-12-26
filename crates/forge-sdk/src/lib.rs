//! Layer 3 of Forge: the contract pack code is written against (ARCHITECTURE.md invariant 5).
//!
//! Pack code (`forge-ecosystems`, `forge-extensions`) sees this crate and forge-core, nothing else. Each code kind
//! of spec 02 ("Code kinds") has one signature here, with typed input and output:
//!
//! | Kind | Contract |
//! |---|---|
//! | `check` | [`action::CheckFn`]: an [`action::ActionRequest`] → an [`action::ActionResponse`] (spec 08 Formats) |
//! | `form` | [`ecosystem::FormFn`]: a value of a manifest or a lock → its packages, as [`ecosystem::Written`] |
//! | `names` | [`ecosystem::NamesFn`]: a package's name as its ecosystem compares it |
//! | `versions` | [`ecosystem::VersionsFn`]: a version or a range → what it allows, [`ecosystem::Allowed`] |
//! | `modules` | [`ecosystem::ModulesFn`]: the distributions an environment holds |
//! | `prepare` | [`ecosystem::PrepareFn`]: a base-tree copy's environment variables |
//! | `probe` | [`ecosystem::ProbeFn`]: an environment's root and values (03.69) |
//! | `type-service` | [`types::TypeServiceCode`]: starts (through [`types::LanguageClients`]) a [`types::TypeServer`] answering code questions |
//! | `setup-action` | [`setup::SetupActionFn`]: a [`setup::SetupRequest`] → a [`setup::SetupResponse`] |
//! | `sandbox-value` | [`sandbox::SandboxValueFn`]: declared data → a [`sandbox::SandboxValue`] |
//! | `write-deps` | [`ecosystem::WriteDepsFn`]: a rule test's packages → the manifest files declaring them |
//!
//! The composition root builds one [`Registry`] (each pack-code crate's `register`) and hands the loader an
//! [`Inventory`](forge_packs::Inventory) made from it ([`registry::Built`]). The pack host (forge-project) is the one
//! place that calls a function: it takes it by a resolved [`CodeRef<K>`](forge_packs::CodeRef) ([`Registry::get`],
//! clippy `disallowed_methods` elsewhere), builds its request and gives its ports (ARCHITECTURE.md invariant 5).
//!
//! Protocols, for any server a tool file declares: [`lsp::Lsp`] (the Language Server Protocol).
//!
//! Helpers pack code legitimately needs: [`files::FileView`] (reading a directory's files, never outside it),
//! [`version`] (dependency versions, npm ranges, PEP 440 and PEP 508, Poetry constraints), [`data::DataSet`]
//! (declared data, typed), [`ports::Ports`] (the World's ports pack code may use), [`tools`] (running a declared tool's operation through its
//! tool file: the only way pack code runs one).

#![warn(missing_docs)]

pub mod action;
pub mod data;
pub mod ecosystem;
pub mod error;
pub mod files;
pub mod lsp;
pub mod ports;
pub mod position;
pub mod registry;
pub mod sandbox;
pub mod setup;
pub mod tools;
pub mod types;
pub mod version;

pub use error::SdkError;
pub use forge_packs::CodeKind;
pub use forge_packs::model::code::kind;
pub use forge_packs::model::package::PackageOf;
pub use ports::Ports;
pub use registry::{Built, Grammars, Registry, RegistryIssue};
