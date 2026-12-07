//! Spec chapter 06: tools (spec/06-tools.md).
//!
//! One test per behaviour, named `s06_<M>_<slug>` after behaviour 06.M; a behaviour with several observable cases
//! has one test per case, `s06_<M>_<letter>_<slug>`. The test tools are real: `gg` is git found on the search path
//! (`git grep` as a linter, `git -c alias.out=!<script> out` for exact outputs), and the pinned tools are the bundled
//! packs' own (actionlint, ruff, ty), downloaded once into the shared cache.
//!
//! Not observable from outside (no test):
//! - 06.2 (the build of the bundled packs), 06.10 (hooks read command models without loading packs: an internal
//!   path), 06.11 (one resolution per tool and unit), 06.16 (a pin is never asked its version), 06.32 (resolutions
//!   are not stored), 06.43 (one runner), 06.57 (one function answers the config location), 06.95 (download timeouts,
//!   size limit and redirect policy; only the proxy is observable, tested under 06.93), 06.117 (the supervision
//!   numbers), 06.142 (a pointer to chapters 09 and 10).
//! - Not arrangeable from a repository, since only bundled packs provision and serve (06.4): 06.87 (a sha256
//!   mismatch), 06.90 (a repackaged binary with another sha256), 06.92 (an install without its executable), 06.110
//!   (an audit report that cannot be read), 06.143 (a `types` section without its code entry).
//! - Need a package manager's installed project, which no small real tool gives: 06.14 (`launcher` provenance),
//!   06.15 (`version.from: manifest`), 06.18 (`tool_runs` launch), 06.21 (a runtime's `tool_runs`), 06.82
//!   (`diagnostics.unresolved`, exercised by 08.45).
//! - 06.49 (a tool that cannot be started): its version is asked first, so it is `version-unreadable` (06.29).
//! - Servers beyond the type service's socket protocol and `FORGE_SERVERS=off` need language servers and MCP clients
//!   driven over time: 06.114, 06.115, 06.116, 06.118, 06.120, 06.121, 06.123, 06.125, 06.126, 06.128, 06.130,
//!   06.131, 06.132, 06.133, 06.134, 06.135, 06.136, 06.137, 06.138, 06.139, 06.140, 06.141.

pub(crate) mod support;

mod audit;
mod config;
mod files;
mod invocation;
mod provisioning;
mod reading;
mod resolution;
mod servers;
mod versions;
