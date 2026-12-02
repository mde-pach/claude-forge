//! The extensions of the `supply-chain` pack: the registries.

use forge_core::Report;
use forge_core::builtin::Builtin;

use crate::Ext;
use crate::support::accepting;

pub mod new_deps;

/// `forge_new_deps <pypi|npm> <cooldown seconds>`: new dependency names exist on their registry,
/// are not deprecated, and are not too new.
pub fn new_deps(x: &Ext<'_>, args: &[String]) -> Report {
    // the half of the engine's helper the ecosystem picks (`new_deps.py`, `new_deps.mjs`)
    let mut a: Vec<String> = Vec::with_capacity(args.len());
    match args.first().map(String::as_str) {
        Some("pypi") => a.push("new_deps.py".into()),
        Some("npm") => a.push("new_deps.mjs".into()),
        _ => {}
    }
    let rest = if a.is_empty() { args } else { &args[1..] };
    a.extend(rest.iter().cloned());
    let r = new_deps::NewDeps::new(x.opts.registries.clone()).run(x.ctx, &a);
    accepting::filter(x.ctx, r, &[])
}
