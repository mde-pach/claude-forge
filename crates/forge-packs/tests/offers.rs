//! Offer files (§3.5): the built-in ones, the vocabulary's checks, local ones and their selection.

use std::path::Path;

use forge_packs::{ErrorKind, Level, Options, Origin};

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let p = dir.path().join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

fn load(root: &Path) -> Result<forge_packs::PackSet, forge_packs::LoadError> {
    forge_packs::load(Some(root), Options::default())
}

// Every built-in offer loads: its id is <pack>/<file name>, its templates exist, and no rule id
// it names is unknown.
#[test]
fn the_builtin_offers_load() {
    let set = forge_packs::load_builtin(Options::default()).unwrap();
    let rules: Vec<&str> = set
        .packs
        .values()
        .flat_map(|p| p.rules.iter().map(|r| r.id.as_str()))
        .collect();
    let offers: Vec<_> = set.packs.values().flat_map(|p| &p.offers).collect();
    for id in [
        "python/ruff-config",
        "python/uv/setup",
        "python/pytest/setup",
        "typescript/npm/setup",
        "typescript/test-runner",
        "docker/dockerignore",
        "github-actions/dependabot-cooldown",
        "typescript/bun/text-lock",
    ] {
        assert!(offers.iter().any(|o| o.id == id), "{id}");
    }
    let tmp = tempfile::tempdir().unwrap();
    for o in offers {
        assert_eq!(o.origin, Origin::Pack);
        let named = o
            .when
            .iter()
            .chain(o.steps.iter().filter_map(|s| s.when.as_ref()))
            .flat_map(|w| &w.rules)
            .chain(
                o.steps
                    .iter()
                    .filter_map(|s| s.pytest.as_ref())
                    .flat_map(|p| p.filterwarnings.keys()),
            )
            .chain(
                o.steps
                    .iter()
                    .filter_map(|s| s.test_runners.as_ref())
                    .flat_map(|t| t.runners.iter().map(|r| &r.rule)),
            );
        for r in named {
            assert!(rules.contains(&r.as_str()), "{}: unknown rule {r}", o.id);
        }
        let templates = o
            .steps
            .iter()
            .filter_map(|s| s.template.as_ref().map(|t| t.from.clone()))
            .chain(
                o.steps
                    .iter()
                    .filter_map(|s| s.test_runners.as_ref())
                    .flat_map(|t| t.runners.iter().map(|r| r.setup.template.clone())),
            );
        for t in templates {
            assert!(
                forge_packs::offer_file(o, tmp.path(), &t).is_some(),
                "{}: {t}",
                o.id
            );
        }
    }
}

const PACK: &str =
    "id: acme\ndescription: Acme's conventions.\nlevel: project\ndetect: {always: true}\n";

// A step names one action; `after` names an earlier step; a template is a file beside the offer.
#[test]
fn the_vocabulary_is_checked() {
    let offer = |steps: &str| format!("id: acme/setup\nname: Acme\norder: 1\nsteps:\n{steps}");
    let cases = [
        (
            "  - run: [make, setup]\n    delete: x\n",
            "give exactly one action",
        ),
        (
            "  - run: [make]\n    when: {after: [later]}\n  - id: later\n    delete: x\n",
            "no earlier step has id later",
        ),
        (
            "  - template: {file: a.txt, from: ../a.txt}\n",
            "is a file name beside the offer",
        ),
        ("  - frobnicate: true\n", "invalid offer"),
        (
            "  - json: {file: package.json, key: a, value: \"{not json\"}\n",
            "/steps/0/json/value",
        ),
    ];
    for (steps, want) in cases {
        let r = repo(&[
            (".forge/packs/acme/pack.yaml", PACK),
            (".forge/packs/acme/offers/setup.yaml", &offer(steps)),
        ]);
        let e = load(r.path()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Schema, "{steps}: {e:?}");
        assert!(e.message.contains(want), "{steps}: {}", e.message);
    }
    // the id is the pack's and the file's
    let r = repo(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (
            ".forge/packs/acme/offers/setup.yaml",
            &offer("  - delete: x\n").replace("acme/setup", "acme/other"),
        ),
    ]);
    assert_eq!(load(r.path()).unwrap_err().kind, ErrorKind::Layout);
}

// A local offer (.forge/offers/) adds one, or replaces the pack offer with its id; one for a known
// pack that is not active is left out. They are asked in `order`.
#[test]
fn local_offers_add_and_replace() {
    let r = repo(&[
        (".forge/packs/acme/pack.yaml", PACK),
        (
            ".forge/packs/acme/offers/setup.yaml",
            "id: acme/setup\nname: Acme\norder: 5\nsteps:\n  - delete: a\n",
        ),
        (
            ".forge/offers/setup.yaml",
            "id: acme/setup\nname: Acme's own\norder: 5\nsteps:\n  - delete: b\n",
        ),
        (
            ".forge/offers/gitattributes.yaml",
            "id: local/gitattributes\nname: git\norder: 1\nsteps:\n  - lines: {file: .gitattributes, groups: [{add: [\"* text=auto\"]}]}\n    what: normalize line endings in {files}\n",
        ),
        (
            ".forge/offers/rust.yaml",
            "id: rust/setup\nname: Rust\norder: 1\nsteps:\n  - delete: c\n",
        ),
    ]);
    let set = load(r.path()).unwrap();
    assert_eq!(set.local_offers.len(), 3);
    assert!(set.is_offer("acme/setup") && set.is_offer("local/gitattributes"));
    let picked = set.select_offers(&["acme"], Level::Project);
    let shown: Vec<(&str, &str)> = picked
        .iter()
        .map(|o| (o.id.as_str(), o.name.as_str()))
        .collect();
    assert_eq!(
        shown,
        [("local/gitattributes", "git"), ("acme/setup", "Acme's own")]
    );
    assert_eq!(picked[1].origin, Origin::Local);
    assert!(set.select_offers(&["acme"], Level::User).is_empty());
}
