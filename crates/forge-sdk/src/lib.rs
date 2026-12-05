//! Layer 3 of Forge: the contract pack code is written against (PLAN §6, ARCHITECTURE invariant 5).
//!
//! Pack code (`forge-ecosystems`, `forge-extensions`) sees this crate and forge-core, nothing else. Each code kind
//! of spec 02 ("Code kinds") has one signature here, with typed input and output:
//!
//! | Kind | Contract |
//! |---|---|
//! | `check` | [`action::CheckFn`]: an [`action::ActionRequest`] → an [`action::ActionResponse`] (spec 08 Formats) |
//! | `form` | [`ecosystem::FormFn`]: one manifest entry → [`ecosystem::FormRead`] |
//! | `lock-reader` | [`ecosystem::LockReaderFn`]: a lock's text → [`ecosystem::Locked`] packages |
//! | `names` | [`ecosystem::NamesCode`]: how package names compare |
//! | `modules` | [`ecosystem::ModulesCode`]: the modules installed distributions provide |
//! | `prepare` | [`ecosystem::PrepareFn`]: a base-tree copy's environment variables |
//! | `type-service` | [`types::TypeServiceCode`]: starts (through [`types::LanguageClients`]) and configures a [`types::TypeServer`] |
//! | `setup-action` | [`setup::SetupActionFn`]: a [`setup::SetupRequest`] → a [`setup::SetupResponse`] |
//! | `sandbox-value` | [`sandbox::SandboxValueFn`]: declared data → a [`sandbox::SandboxValue`] |
//! | `write-deps` | [`ecosystem::WriteDepsFn`]: a rule test's packages → the manifest files declaring them (not yet a registered kind: forge-packs gains it) |
//!
//! The composition root builds one [`Registry`] (each pack-code crate's `register`), checks it against the
//! [`forge_packs::Catalog`] ([`Registry::check`]) and hands the loader an [`Inventory`](forge_packs::Inventory)
//! made from it ([`registry::Built`]). The engine reaches a function only through a resolved
//! [`CodeRef<K>`](forge_packs::CodeRef) ([`Registry::get`]).
//!
//! Helpers pack code legitimately needs: [`files::FileView`] (reading a directory's files, never outside it),
//! [`version`] (dependency versions, npm ranges, PEP 440 and PEP 508, Poetry constraints), [`data::DataSet`]
//! (declared data, typed), [`ports::Ports`] (the World's ports pack code may use), [`docker`] (this machine's Docker
//! socket: the one place pack code opens a Unix socket), [`tools`] (running a declared tool's operation through its
//! tool file: the only way pack code runs one).

#![warn(missing_docs)]

pub mod action;
pub mod data;
pub mod docker;
pub mod ecosystem;
pub mod error;
pub mod files;
pub mod ports;
pub mod registry;
pub mod sandbox;
pub mod setup;
pub mod tools;
pub mod types;
pub mod version;

pub use error::SdkError;
pub use forge_packs::CodeKind;
pub use forge_packs::model::code::kind;
pub use ports::Ports;
pub use registry::{Built, Grammars, Registry, RegistryIssue};
