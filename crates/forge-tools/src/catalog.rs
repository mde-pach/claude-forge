//! The tools Forge provisions: the built-in adapters' `provision` sections (§16.2, §17), indexed
//! by forge-packs at build time ([`forge_packs::provision::builtin_pins`]), and what `forge
//! apply` writes into `forge.lock`'s tool pins ([`lock_pins`]).
//!
//! Versions follow Forge's pinning rule: the newest release older than 14 days when the pin was
//! taken (an exception says why at its adapter). The sha256 of each download asset was computed
//! from the asset and checked against the release's own checksum file.

use std::collections::BTreeMap;

pub use forge_packs::provision::{Asset, Installs, Package, Pin, Release, Source};

/// A set of tool pins. [`Catalog::builtin`] is Forge's; tests build their own.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub tools: Vec<Pin>,
}

impl Catalog {
    pub fn builtin() -> Catalog {
        Catalog {
            tools: forge_packs::provision::builtin_pins().to_vec(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Pin> {
        self.tools.iter().find(|t| t.tool == name)
    }

    /// The pinned tool that installs `ecosystem`'s packages (`pypi`, `npm`).
    pub fn installer(&self, ecosystem: &str) -> Option<&Pin> {
        self.tools
            .iter()
            .find(|t| t.installs.is_some_and(|i| i.ecosystem == ecosystem))
    }

    /// Every executable the pinned tools put in Forge's PATH directory.
    /// Each tool with executables on the PATH, and their names: `<cache>/path/<tool>/<name>`.
    pub fn path_tools(&self) -> Vec<(&'static str, &'static [&'static str])> {
        self.tools
            .iter()
            .filter(|t| !t.path.is_empty())
            .map(|t| (t.tool, t.path))
            .collect()
    }

    pub fn path_names(&self) -> Vec<&'static str> {
        self.tools
            .iter()
            .flat_map(|t| t.path.iter().copied())
            .collect()
    }

    /// `name → version` for every pin, plus the installers' runtimes (`python`).
    pub fn pins(&self) -> BTreeMap<String, String> {
        let mut m: BTreeMap<String, String> = self
            .tools
            .iter()
            .map(|t| (t.tool.to_owned(), t.version.to_owned()))
            .collect();
        for (name, version) in self.tools.iter().filter_map(|t| t.installs?.runtime) {
            m.insert(name.to_owned(), version.to_owned());
        }
        m
    }
}

/// The capability engine's model (§20.3): a versioned id, never an alias, so its answers change
/// only with Forge. Nothing is downloaded for it; it is pinned with the tools. Forge's own, not a
/// tool's: it stays here.
pub const CAPABILITY_MODEL: &str = "jev-1.14.0";

/// `name → version` for every pinned tool, plus the installers' runtimes (`python`) and the
/// capability engine's model (`jev`): what `forge apply` writes into `forge.lock`'s `[tools]`
/// table.
pub fn lock_pins() -> BTreeMap<String, String> {
    let mut m = Catalog::builtin().pins();
    m.insert("jev".to_owned(), CAPABILITY_MODEL.to_owned());
    m
}

/// The pins in a lock that differ from this Forge's table: `(tool, locked, this Forge's)`.
/// A difference means the lock was written by another Forge version; `forge apply`
/// rewrites it.
pub fn pin_differences(locked: &BTreeMap<String, String>) -> Vec<(String, String, String)> {
    let ours = lock_pins();
    let mut out = Vec::new();
    for (name, v) in locked {
        match ours.get(name) {
            Some(o) if o == v => {}
            Some(o) => out.push((name.clone(), v.clone(), o.clone())),
            None => out.push((name.clone(), v.clone(), String::new())),
        }
    }
    for (name, o) in &ours {
        if !locked.contains_key(name) {
            out.push((name.clone(), String::new(), o.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_well_formed() {
        let mut names = std::collections::HashSet::new();
        let cat = Catalog::builtin();
        for t in &cat.tools {
            assert!(names.insert(t.tool), "duplicate {}", t.tool);
            forge_home::check_version(t.version).unwrap();
            if let Source::Release(r) = t.source {
                assert!(r.url.starts_with("https://github.com/") && r.url.ends_with('/'));
                assert!(
                    r.url.contains(t.version),
                    "{}: url names another version",
                    t.tool
                );
            }
        }
        // one installer per ecosystem a package names
        for t in &cat.tools {
            if let Source::Package(p) = t.source {
                assert!(cat.installer(p.ecosystem).is_some(), "{}", t.tool);
            }
        }
        let pins = lock_pins();
        assert_eq!(pins["python"], "3.12");
        assert_eq!(pins["uv"], cat.get("uv").unwrap().version);
        assert!(pin_differences(&pins).is_empty());
        assert_eq!(cat.path_names(), ["ty", "uv", "uvx"]);
    }

    #[test]
    fn musl_lookup_prefers_musl_assets() {
        let cat = Catalog::builtin();
        let keys = vec!["Linux-x86_64-musl".to_owned(), "Linux-x86_64".to_owned()];
        let bun = cat.get("bun").unwrap();
        assert_eq!(
            bun.asset_for(&keys).unwrap().1.file,
            "bun-linux-x64-musl-baseline.zip"
        );
        let uv = cat.get("uv").unwrap();
        assert_eq!(
            uv.asset_for(&keys).unwrap().1.file,
            "uv-x86_64-unknown-linux-musl.tar.gz"
        );
    }
}
