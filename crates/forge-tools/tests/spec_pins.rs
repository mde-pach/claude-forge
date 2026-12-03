//! spec/17-tool-provisioning.md's table of pinned tools is rendered from the built-in adapters'
//! `provision` sections (the catalog forge-packs indexes), so the two cannot drift.
//! `FORGE_BLESS=1 cargo test -p forge-tools --test spec_pins` rewrites the table.

use std::path::PathBuf;

use forge_tools::Catalog;
use forge_tools::catalog::{CAPABILITY_MODEL, Source};

const BEGIN: &str = "<!-- generated: tool pins (crates/forge-tools/tests/spec_pins.rs; FORGE_BLESS=1 rewrites it) -->";
const END: &str = "<!-- end generated -->";

fn spec_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/17-tool-provisioning.md")
}

fn platforms<'a>(keys: impl Iterator<Item = &'a str>) -> String {
    keys.map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn table() -> String {
    let cat = Catalog::builtin();
    let mut out = String::from("| Tool | Version | From | Checked against |\n|---|---|---|---|\n");
    for t in &cat.tools {
        let (from, checked) = match t.source {
            Source::Release(r) => (
                format!("release asset, `{}`", r.url),
                format!(
                    "pinned sha256 per platform: {}",
                    platforms(r.assets.iter().map(|a| a.platform))
                ),
            ),
            Source::Package(p) => {
                let by = cat.installer(p.ecosystem).map_or("", |i| i.tool);
                (
                    format!("{} `{}`, installed by Forge's {by}", p.ecosystem, p.name),
                    if p.sha256.is_empty() {
                        "the version only".to_owned()
                    } else {
                        format!(
                            "the upstream binary's sha256 per platform: {}",
                            platforms(p.sha256.iter().map(|(k, _)| *k))
                        )
                    },
                )
            }
        };
        out.push_str(&format!(
            "| {} | {} | {from} | {checked} |\n",
            t.tool, t.version
        ));
    }
    for t in &cat.tools {
        if let Some(i) = t.installs
            && let Some((name, version)) = i.runtime
        {
            out.push_str(&format!(
                "| {name} | {version} | {}'s managed runtime, for the {} packages | {}'s own checks |\n",
                t.tool, i.ecosystem, t.tool
            ));
        }
    }
    out.push_str(&format!(
        "| jev | {CAPABILITY_MODEL} | the capability engine's model (§20.3), named in each request; nothing is downloaded | none |\n"
    ));
    out
}

#[test]
fn the_spec_table_of_pins_is_the_catalog() {
    let path = spec_file();
    let text = std::fs::read_to_string(&path).unwrap();
    let (head, rest) = text.split_once(BEGIN).expect("begin marker");
    let (_, tail) = rest.split_once(END).expect("end marker");
    let want = format!("{head}{BEGIN}\n{}{END}{tail}", table());
    if std::env::var_os("FORGE_BLESS").is_some_and(|v| v == "1") {
        std::fs::write(&path, &want).unwrap();
        return;
    }
    assert!(
        text == want,
        "spec/17's tool pins differ from the adapters' provision: run FORGE_BLESS=1 cargo test -p forge-tools --test spec_pins"
    );
}
