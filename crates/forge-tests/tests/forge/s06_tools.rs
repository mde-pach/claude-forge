//! Spec chapter 06: tools (spec/06-tools.md).
//!
//! One test per behaviour, named `s06_<M>_<slug>` after behaviour 06.M; a behaviour with several observable cases
//! has one test per case, `s06_<M>_<letter>_<slug>`. The test tools are real: `gg` is git found on the search path
//! (`git grep` as a linter, `git -c alias.out=!<script> out` for exact outputs), and the pinned tools are the bundled
//! packs' own (actionlint, ruff, ty), downloaded once into the shared cache.
//!
//! Not observable from outside (no test):
//! - How Forge does it, with no difference in what it says: 06.2 (the build of the bundled packs), 06.11 (one
//!   resolution per tool and unit), 06.16 (a pin is never asked its version), 06.32 (resolutions are not stored), 06.43
//!   (one runner), 06.57 (one function answers the config location), 06.117 (the supervision numbers), 06.142 (a
//!   pointer to chapters 09 and 10), 06.160 (what templates must hold: the readers' tests read their output).
//! - Not arrangeable from a repository, since only bundled packs provision and serve (06.4): 06.87 (a sha256
//!   mismatch), 06.90 (a repackaged binary with another sha256), 06.92 (an install without its executable), 06.143 (a
//!   `types` section without its code entry).
//! - 06.95: the timeouts, the size limit and a redirect to plain HTTP need a server the tool's download would reach
//!   over TLS. The proxy is tested under 06.93, the refusal of plain HTTP under 12.54.
//! - 06.165: times of 20 s to 15 minutes.
//! - Need a package manager's installed project, which no small real tool gives: 06.14 (`launcher` provenance), 06.21
//!   (a tool of the `node` runtime under Bun's), 06.82 (`diagnostics.unresolved`, exercised by 08.45).
//! - 06.49 (a tool that cannot be started): its version is asked first, so it is `version-unreadable` (06.29).
//! - 06.149 is seen in 10.61 and 10.62 (remove gives the config back), 06.150 in the runs of the bundled Python tools,
//!   06.157 in the type service's and the linters' servers running side by side (`servers`).
//! - Servers beyond the type service's socket protocol, its relayed clients and `FORGE_SERVERS=off` need language
//!   servers and MCP clients driven over time: 06.114, 06.116, 06.118, 06.120, 06.121, 06.125, 06.132, 06.134, 06.135,
//!   06.136, 06.138, 06.139, 06.140, 06.141.
//! - 06.10 (a hook reads the packs from the snapshot) is with the session plan's tests, in `s09_session/plan.rs`.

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
