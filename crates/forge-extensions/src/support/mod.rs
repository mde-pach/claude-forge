//! What the extensions share: the views of their check they were written against (`data`'s
//! [`data::Run`], `cx`'s [`cx::Cx`], `project_tools`' run of a project's whole-project tool, the
//! checker's context `extra`), readers (`util`, `git`, `pyast`), the `.env` template core of the
//! two `env_example` extensions (`env`), and the accepted changes of the ones ported from the
//! engine's helpers (`accepting`).
//!
//! Through here an extension reaches only what its pack declared (§6.4): [`data_of`] reads the
//! builtin data it lists, and [`Declared`] runs the tools it lists (a tool no adapter knows, a
//! tflint ruleset, is the extension's own data).

pub mod accepting;
pub mod cx;
pub mod data;
pub mod env;
pub mod extra;
pub mod git;
pub mod pinned;
pub mod project_tools;
pub mod pyast;
pub mod util;

use std::path::Path;
use std::sync::Arc;

use forge_check::builtins::{BuiltinTools, CheckCtx, ToolRun};
use forge_check::tools::ToolResolver;
use forge_core::builtin::BuiltinCtx;
use forge_packs::extension::BuiltinExtension;

use crate::Options;

/// The file role of test files (§15.4): what extensions leave out of the code they judge.
pub const TEST_FILES: &str = "test-files";

/// The builtin data `name` for the repository at `root` (§6.4: the packs' `builtins/<name>.yaml`,
/// the project's `.forge/builtins/<name>.yaml` keys replacing theirs), read as `T`; Err (for a
/// Forge failure note) when the running extension does not declare it.
pub fn data_of<T: serde::de::DeserializeOwned>(
    opts: &Options,
    root: &Path,
    name: &str,
) -> Result<T, String> {
    if let Some(e) = opts.ext
        && !e.data.contains(&name)
    {
        return Err(format!(
            "extension {} reads builtin data {name}, which pack {} does not declare for it (§6.4)",
            e.name, e.pack
        ));
    }
    forge_packs::builtin_data::read(name, Some(root))
}

/// Whether the running extension may run `tool`: it declares it, or no adapter knows the tool.
fn allowed(ext: Option<&BuiltinExtension>, tool: &str) -> Result<(), String> {
    match ext {
        Some(e)
            if !e.tools.contains(&tool)
                && forge_packs::adapter::builtin_index()
                    .iter()
                    .any(|a| a.tool == tool) =>
        {
            Err(format!(
                "extension {} runs {tool}, which pack {} does not declare for it (§6.4)",
                e.name, e.pack
            ))
        }
        _ => Ok(()),
    }
}

/// [`forge_check::builtins::read_op`] for the running extension: `op` of a tool it declares.
pub fn read_op(
    opts: &Options,
    ctx: &BuiltinCtx,
    check: &CheckCtx,
    tool: &str,
    op: &str,
    call: &forge_check::readers::Call,
) -> forge_check::readers::Read {
    if let Err(why) = allowed(opts.ext, tool) {
        return forge_check::readers::Read {
            hits: Vec::new(),
            notes: vec![forge_check::builtins::rule_note(
                ctx,
                forge_core::NoteKind::ForgeFailure,
                why,
            )],
            ..Default::default()
        };
    }
    forge_check::builtins::read_op(opts.tools.as_ref(), ctx, check, tool, op, call)
}

/// The tools of one extension: the ones its pack declares for it.
pub struct Declared {
    pub inner: Arc<dyn BuiltinTools>,
    pub ext: &'static BuiltinExtension,
}

impl BuiltinTools for Declared {
    fn run(&self, root: &Path, cwd: &Path, tool: &str, op: &str, args: &[String]) -> ToolRun {
        match allowed(Some(self.ext), tool) {
            Ok(()) => self.inner.run(root, cwd, tool, op, args),
            Err(why) => ToolRun::Unsupported(why),
        }
    }

    fn run_env(
        &self,
        root: &Path,
        cwd: &Path,
        tool: &str,
        op: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> ToolRun {
        match allowed(Some(self.ext), tool) {
            Ok(()) => self.inner.run_env(root, cwd, tool, op, args, env),
            Err(why) => ToolRun::Unsupported(why),
        }
    }

    fn pinned(&self, tool: &str) -> Result<Vec<String>, String> {
        allowed(Some(self.ext), tool)?;
        self.inner.pinned(tool)
    }

    fn available(&self, root: &Path, cwd: &Path, tool: &str, op: &str) -> bool {
        allowed(Some(self.ext), tool).is_ok() && self.inner.available(root, cwd, tool, op)
    }

    fn resolver(&self) -> Option<&dyn ToolResolver> {
        self.inner.resolver()
    }
}
