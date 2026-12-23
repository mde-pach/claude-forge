//! Project-sourced npm tools in a fixture: the project's `package.json` dependencies installed into its
//! `node_modules` with the Bun Forge pins ([`crate::pinned`]), the way the typescript ecosystem's `install` installs
//! an example project. Bundled formatters such as Biome and Prettier are `source: project`, so a test of them needs
//! this. The packages come through the release mirror ([`crate::http::package_mirrors`]).

use crate::paths;
use crate::pinned::pinned;
use crate::project::Project;

impl Project {
    /// Installs the project's `package.json` dependencies into `node_modules` with the pinned Bun
    /// (`bun install --silent`, the typescript ecosystem's `install`), so its project-sourced npm tools
    /// (`node_modules/.bin/<tool>`) are installed in the project. Bun's download cache is shared by every
    /// test. `node` in the sandbox's `bin/` is the same Bun, so the tools' Node launchers run. Write a `.gitignore`
    /// naming `node_modules` before committing.
    pub fn install_npm_tools(&self) -> &Self {
        let bun = pinned("bun");
        let node = self.sandbox_bin().join("node");
        if !node.exists() {
            std::os::unix::fs::symlink(&bun, &node).unwrap_or_else(|e| panic!("cannot link {}: {e}", node.display()));
        }
        self.program(bun)
            .args(["install", "--silent"])
            .env("BUN_INSTALL_CACHE_DIR", paths::shared_cache().join("harness/bun-cache").display().to_string())
            .run()
            .success();
        self
    }
}
