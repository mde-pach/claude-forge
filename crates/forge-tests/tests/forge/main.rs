//! Forge's behaviours, through the real binary and the hook protocol: one module per spec chapter, each test named
//! `sNN_M_<slug>` after spec behaviour NN.M. See crates/forge-tests/README.md.

// Tests drive the real binary; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

mod s02_packs;
mod s03_conditions;
mod s04_rules;
mod s05_norms_capabilities_setups;
mod s06_tools;
mod s07_decisions;
mod s08_runs;
mod s09_session;
mod s10_apply;
mod s11_outputs_cli;
mod s12_distribution;

use forge_tests::Project;

/// The binary under test runs at all: `claude-forge --version` exits 0 and names the program.
#[test]
fn smoke_version() {
    let p = Project::without_git();
    p.forge(["--version"]).success().stdout_has("claude-forge");
}

/// The crate map (ARCHITECTURE.md): layers point down only. A crate depends (normal dependencies) on crates of a lower layer,
/// or of its own layer listed before it in the map; pack code (forge-ecosystems, forge-extensions) only on forge-sdk
/// and forge-core; the launcher only on forge-core; this suite on no Forge crate. A new crate must be placed here.
#[test]
fn crates_depend_down_the_layers_only() {
    // (crate, layer), in the map's order.
    const MAP: &[(&str, u8)] = &[
        ("forge-core", 0),
        ("forge-launcher", 1),
        ("forge-packs", 1),
        ("forge-model", 2),
        ("forge-guard", 2),
        ("forge-sdk", 3),
        ("forge-ecosystems", 3),
        ("forge-extensions", 3),
        ("forge-tools", 4),
        ("forge-services", 4),
        ("forge-check", 4),
        ("forge-capabilities", 4),
        ("forge-apply", 4),
        ("forge-hooks", 5),
        ("forge-app", 5),
        ("forge-cli", 6),
        ("forge-tests", 7),
    ];
    const ONLY: &[(&str, &[&str])] = &[
        ("forge-ecosystems", &["forge-core", "forge-sdk"]),
        ("forge-extensions", &["forge-core", "forge-sdk"]),
        ("forge-launcher", &["forge-core"]),
        ("forge-tests", &[]),
    ];
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = std::process::Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1", "--offline"])
        .current_dir(forge_tests::paths::workspace_root())
        .output()
        .expect("cargo metadata runs");
    assert!(out.status.success(), "cargo metadata: {}", String::from_utf8_lossy(&out.stderr));
    let meta: forge_tests::Value = serde_json::from_slice(&out.stdout).expect("cargo metadata prints JSON");
    let place = |name: &str| MAP.iter().position(|(c, _)| *c == name).map(|i| (MAP[i].1, i));
    let mut wrong = Vec::new();
    for package in meta["packages"].as_array().into_iter().flatten() {
        let name = package["name"].as_str().unwrap_or_default();
        let Some((layer, order)) = place(name) else {
            wrong.push(format!("{name}: not in the crate map (ARCHITECTURE.md); place it in this test"));
            continue;
        };
        let only = ONLY.iter().find(|(c, _)| *c == name).map(|(_, deps)| *deps);
        for dep in package["dependencies"].as_array().into_iter().flatten() {
            let target = dep["name"].as_str().unwrap_or_default();
            if !dep["kind"].is_null() || !target.starts_with("forge-") {
                continue;
            }
            let allowed = match (only, place(target)) {
                (Some(deps), _) => deps.contains(&target),
                (None, Some((l, o))) => l < layer || (l == layer && o < order),
                (None, None) => false,
            };
            if !allowed {
                wrong.push(format!("{name} (layer {layer}) depends on {target}"));
            }
        }
    }
    assert!(wrong.is_empty(), "dependencies the crate map (ARCHITECTURE.md) forbids:\n{}", wrong.join("\n"));
}
