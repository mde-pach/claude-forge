//! The World's ports pack code may use. Pack code never reads the environment, starts a process, opens an HTTP
//! connection or reads the clock any other way (ARCHITECTURE.md design rule 6). It gets no `Home` and no `Git`: what it needs of
//! the repository comes in its request.

use forge_core::world::World;
use forge_core::world::clock::Clock;
use forge_core::world::env::Env;
use forge_core::world::http::Http;
use forge_core::world::proc::Proc;

use crate::tools::Tools;

/// The ports a pack code call may use, borrowed from the World for the call.
#[derive(Debug, Clone, Copy)]
pub struct Ports<'a> {
    /// The environment, read once.
    pub env: &'a Env,
    /// The process runner (a project interpreter; declared tools run through `tools`).
    pub proc: &'a Proc,
    /// The HTTP client.
    pub http: &'a Http,
    /// The clock.
    pub clock: &'a Clock,
    /// The declared tools' operations (resolution 106): the only way pack code runs a declared tool.
    pub tools: &'a dyn Tools,
}

impl<'a> Ports<'a> {
    /// The ports of `world`, the declared tools run through `tools`.
    pub fn of(world: &'a World, tools: &'a dyn Tools) -> Ports<'a> {
        Ports { env: &world.env, proc: &world.proc, http: &world.http, clock: &world.clock, tools }
    }

    /// An environment variable, an empty one as unset.
    pub fn var(&self, name: &str) -> Option<&'a str> {
        self.env.get(name).filter(|v| !v.is_empty())
    }
}
