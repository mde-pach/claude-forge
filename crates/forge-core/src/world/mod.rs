//! The World: the only place Forge touches its surroundings. Built once by the composition root and passed down;
//! library code receives the parts it needs and never reads the environment, starts a process, opens a connection
//! or reads the clock any other way (ARCHITECTURE.md design rule 6, enforced by clippy's `disallowed_methods`).

pub mod clock;
pub mod debug;
pub mod env;
pub mod git;
pub mod home;
pub mod http;
pub mod interrupt;
pub mod proc;

use clock::Clock;
use env::Env;
use git::Git;
use home::{Home, HomeError};
use http::Http;
use proc::Proc;

/// Every port, built once.
#[derive(Debug)]
pub struct World {
    /// The environment, read once.
    pub env: Env,
    /// The cache and state roots.
    pub home: Home,
    /// The process runner.
    pub proc: Proc,
    /// Git.
    pub git: Git,
    /// The HTTP client.
    pub http: Http,
    /// The clock.
    pub clock: Clock,
}

impl World {
    /// Reads this process's environment and builds every port. Fails only when no cache root can be found (spec
    /// 12): a command then exits 2 with the error, a hook exits 0 silently.
    pub fn from_process() -> Result<World, HomeError> {
        World::new(Env::from_process())
    }

    /// Builds every port from an environment snapshot.
    pub fn new(env: Env) -> Result<World, HomeError> {
        let home = Home::from_env(&env)?;
        let proc = Proc::new(&env);
        let git = Git::new(&proc, &env, &home);
        let http = Http::new(&env, home.downloads_configuration());
        Ok(World { env, home, proc, git, http, clock: Clock })
    }
}
