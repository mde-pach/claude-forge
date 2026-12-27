//! What the bundled ecosystems read of what a manifest declares (03.25, 03.77, 03.78): each way they write a range,
//! with a version it allows and one it does not.

use std::ffi::OsString;
use std::sync::LazyLock;

use forge_check::AstGrammars;
use forge_core::version::{DepVersion, Version, VersionRange};
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_model::Declaration;
use forge_packs::Catalog;
use forge_project::{Project, Repository};
use forge_sdk::{Built, Registry};
use rstest::rstest;

/// The bundled packs and their code, loaded once for every case.
static BUNDLED: LazyLock<(Registry, Catalog)> = LazyLock::new(|| {
    let catalog = forge_test_packs::Load::new().catalog().unwrap_or_else(|e| panic!("the packs load: {e:?}"));
    (forge_test_packs::registry(), catalog)
});

/// Every package the bundled packs read in `text`, the manifest `file`, in order.
fn packages(file: &str, text: &str) -> Vec<Declaration> {
    let dir = tempfile::tempdir().expect("tempdir");
    let vars: Vec<(OsString, OsString)> = vec![
        ("FORGE_HOME".into(), dir.path().join("cache").into_os_string()),
        ("PATH".into(), Env::from_process().get_os("PATH").map(OsString::from).unwrap_or_default()),
    ];
    let world = World::new(Env::from_vars(vars, Some(dir.path().to_path_buf()))).expect("a world");
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).expect("the repository");
    world.git.repo(root.clone()).run(&["init", "-q"]).expect("git init");
    let (registry, catalog) = &*BUNDLED;
    let code = Built { registry, grammars: &AstGrammars };
    let project = Project::case(&world, code, catalog, &Repository::at(root).expect("a repository"));
    let sources = &catalog.ecosystems().dependencies;
    let read = forge_model::declarations_in(sources, project.host(), file, text).expect("a manifest that parses");
    read.into_iter().flat_map(|(_, found)| found).collect()
}

/// The names of these packages, as written.
fn names(file: &str, text: &str) -> Vec<String> {
    packages(file, text).into_iter().map(|d| d.written).collect()
}

/// The version and the range of the one package `text`, the manifest `file`, declares.
fn declared(file: &str, text: &str) -> (DepVersion, Option<VersionRange>) {
    let mut found = packages(file, text).into_iter();
    let one = found.next().unwrap_or_else(|| panic!("{file} declares nothing: {text}"));
    assert!(found.next().is_none(), "{file} declares one package: {text}");
    (one.version, one.range)
}

/// `inside` is a version the range declared allows, `outside` one it does not.
fn allows(file: &str, text: &str, inside: &str, outside: &str) {
    let (version, range) = declared(file, text);
    // without a range, the one version
    let holds = |v: &str| match &range {
        Some(range) => range.contains(&Version::parse(v).expect("a version")),
        None => version.to_string() == v,
    };
    assert!(holds(inside), "{text}, read as {version} {range:?}, allows {inside}");
    assert!(!holds(outside), "{text}, read as {version} {range:?}, does not allow {outside}");
}

fn unreadable(file: &str, text: &str) {
    let (version, range) = declared(file, text);
    assert_eq!((version, range), (DepVersion::Unreadable, None), "{text}");
}

#[rstest]
#[case("^1.2.0", "1.9.0", "2.0.0")]
#[case("~1.2.0", "1.2.9", "1.3.0")]
#[case("1.x || >=3", "3.4.0", "2.0.0")]
#[case("1.2.3", "1.2.3", "1.2.4")]
#[case::alias("npm:other@^6.0.2", "6.1.0", "7.0.0")]
#[case::scoped_alias("npm:@scope/other@~2.1.0", "2.1.4", "2.2.0")]
fn s03_78_npm(#[case] range: &str, #[case] inside: &str, #[case] outside: &str) {
    allows("package.json", &format!(r#"{{"dependencies": {{"left": "{range}"}}}}"#), inside, outside);
}

#[rstest]
#[case("workspace:*")]
#[case("npm:other")]
#[case("file:../left")]
#[case("git+https://example.com/left.git")]
fn s03_78_npm_unreadable(#[case] range: &str) {
    unreadable("package.json", &format!(r#"{{"dependencies": {{"left": "{range}"}}}}"#));
}

#[rstest]
#[case("left>=1.2,<2", "1.9.0", "2.0.0")]
#[case("left[extra] ~= 1.4", "1.9.0", "2.0.0")]
#[case("left==1.2.*; python_version > '3.8'", "1.2.7", "1.3.0")]
#[case("left>=2.0rc1", "2.0.0", "1.9.0")]
fn s03_78_python(#[case] requirement: &str, #[case] inside: &str, #[case] outside: &str) {
    allows("pyproject.toml", &format!("[project]\ndependencies = [\"{requirement}\"]\n"), inside, outside);
    allows("requirements.txt", &format!("{requirement}  # why\n"), inside, outside);
}

#[rstest]
#[case("\"^1.2\"", "1.9.0", "2.0.0")]
#[case("\"1.2.3\"", "1.2.3", "1.2.4")]
#[case("{version = \"~1.4\", extras = [\"x\"]}", "1.4.9", "1.5.0")]
#[case("[{version = \"^1.0\", python = \"<3.9\"}, {version = \"^2.0\"}]", "1.5.0", "2.5.0")]
#[case::texts("[\"^1.0\", \"^2.0\"]", "1.5.0", "2.5.0")]
fn s03_78_poetry(#[case] constraint: &str, #[case] inside: &str, #[case] outside: &str) {
    allows("pyproject.toml", &format!("[tool.poetry.dependencies]\nleft = {constraint}\n"), inside, outside);
}

#[rstest]
#[case("pyproject.toml", "[project]\ndependencies = [\"left @ https://example.com/left.whl\"]\n")]
#[case("pyproject.toml", "[tool.poetry.dependencies]\nleft = {git = \"https://example.com/left.git\"}\n")]
#[case("requirements.txt", "left @ https://example.com/left.whl\n")]
// of several, the first
#[case(
    "pyproject.toml",
    "[tool.poetry.dependencies]\nleft = [{git = \"https://example.com/left.git\"}, {version = \"^2.0\"}]\n"
)]
fn s03_78_python_unreadable(#[case] file: &str, #[case] text: &str) {
    unreadable(file, text);
}

/// 06.158: the language, from what each manifest says of it.
#[rstest]
#[case("pyproject.toml", "[project]\nrequires-python = \">=3.9,<3.13\"\n", "3.12.0", "3.13.0")]
#[case("pyproject.toml", "[tool.poetry.dependencies]\npython = \"^3.9\"\n", "3.12.0", "4.0.0")]
#[case("setup.cfg", "[options]\npython_requires = >=3.9\n", "3.12.0", "3.8.0")]
#[case(
    "setup.cfg",
    "[metadata]\nclassifiers =\n    Programming Language :: Python :: 3.9\n    Programming Language :: Python :: 3.10\n",
    "3.10.4",
    "3.11.0"
)]
#[case("setup.py", "setup(\n    name='x',\n    python_requires='>=3.9',\n)\n", "3.12.0", "3.8.0")]
#[case("setup.py", "setup(classifiers=['Programming Language :: Python :: 3.9'])\n", "3.9.2", "3.10.0")]
fn s03_78_the_python_a_project_runs_on(
    #[case] file: &str,
    #[case] text: &str,
    #[case] inside: &str,
    #[case] outside: &str,
) {
    allows(file, text, inside, outside);
}

#[rstest]
#[case::alone("require example.com/left v1.2.3\n", "1.2.3")]
#[case::in_a_block("require (\n\texample.com/left v1.2.3 // why\n\texample.com/other v1.0.0 // indirect\n)\n", "1.2.3")]
#[case::pseudo_version(
    "require example.com/left v0.0.0-20230101120000-abcdef123456\n",
    "0.0.0-20230101120000-abcdef123456"
)]
#[case::before_modules("require example.com/left v2.0.0+incompatible\n", "2.0.0+incompatible")]
#[case::not_the_replaced(
    "require example.com/left v1.2.3\n\nreplace (\n\texample.com/left v1.2.3 => example.com/fork v1.9.0\n)\n",
    "1.2.3"
)]
#[case::not_the_excluded("exclude (\n\texample.com/other v1.1.0\n)\n\nrequire example.com/left v1.2.3\n", "1.2.3")]
fn s03_77_go(#[case] requires: &str, #[case] version: &str) {
    let (read, _) = declared("go.mod", &format!("module example.com/app\n\ngo 1.24\n\n{requires}"));
    assert_eq!(read.to_string(), version);
}

#[rstest]
#[case("left = \"1.2\"", "1.9.0", "2.0.0")]
#[case("left = \"0.4\"", "0.4.9", "0.5.0")]
#[case("left = \">= 1.2, < 1.5\"", "1.4.0", "1.5.0")]
#[case("left = \"=1.2.3\"", "1.2.3", "1.2.4")]
#[case("left = \"~1.2\"", "1.2.9", "1.3.0")]
#[case("left = \"1.*\"", "1.9.0", "2.0.0")]
#[case::any_patch("left = \"1.2.*\"", "1.2.9", "1.3.0")]
#[case("left = \">1.2\"", "1.3.0", "1.2.9")]
#[case("left = \"1.0.0-rc.1\"", "1.0.0", "2.0.0")]
#[case("left = {version = \"1.2\", features = [\"x\"]}", "1.9.0", "2.0.0")]
#[case::renamed("other = {package = \"left\", version = \"1.2\"}", "1.9.0", "2.0.0")]
fn s03_78_cargo(#[case] dependency: &str, #[case] inside: &str, #[case] outside: &str) {
    allows("Cargo.toml", &format!("[dependencies]\n{dependency}\n"), inside, outside);
    allows("Cargo.toml", &format!("[target.'cfg(unix)'.dev-dependencies]\n{dependency}\n"), inside, outside);
}

#[rstest]
#[case("left = {git = \"https://example.com/left\"}")]
#[case("left = {path = \"../left\"}")]
#[case("left.workspace = true")]
fn s03_78_cargo_unreadable(#[case] dependency: &str) {
    unreadable("Cargo.toml", &format!("[dependencies]\n{dependency}\n"));
}

#[rstest]
#[case("\"~> 7.1\"", "7.9.0", "8.0.0")]
#[case("\"~> 0.2\"", "0.9.0", "1.0.0")]
#[case("\"~> 1.2.3\"", "1.2.9", "1.3.0")]
#[case("'~> 2'", "2.9.0", "3.0.0")]
#[case("\">= 1.2\", \"< 3\"", "2.9.0", "3.0.0")]
#[case::alone_is_exact("\"1.2\"", "1.2.0", "1.2.1")]
#[case::four_numbers("\"1.2.3.4\"", "1.2.3", "1.2.4")]
#[case::above("\"> 1.2\"", "1.2.1", "1.2.0")]
#[case::up_to("\"<= 1.2\"", "1.2.0", "1.2.1")]
#[case::prerelease("\">= 7.1.0.rc1\"", "7.1.0", "7.0.9")]
fn s03_78_gems(#[case] versions: &str, #[case] inside: &str, #[case] outside: &str) {
    allows(
        "Gemfile",
        &format!("source \"https://rubygems.org\"\n\ngem \"left\", {versions}, require: false\n"),
        inside,
        outside,
    );
    let gemspec = format!("Gem::Specification.new do |s|\n  s.add_dependency(\"left\", {versions})\nend\n");
    allows("left.gemspec", &gemspec, inside, outside);
}

#[rstest]
#[case::no_version("gem \"left\"")]
#[case::git("gem \"left\", git: \"https://example.com/left.git\"")]
#[case::but_one("gem \"left\", \">= 1.0\", \"!= 1.5\"")]
#[case::from_four_numbers("gem \"left\", \">= 1.2.3.4\"")]
fn s03_78_gems_unreadable(#[case] line: &str) {
    unreadable("Gemfile", &format!("{line}\n"));
}

#[rstest]
#[case("^10.0", "10.9.0", "11.0.0")]
#[case("^10.0|^11.0", "11.2.0", "12.0.0")]
#[case("~1.2", "1.9.0", "2.0.0")]
#[case("~0.2", "0.9.0", "1.0.0")]
#[case("~1.2.3", "1.2.9", "1.3.0")]
#[case("1.0.*", "1.0.9", "1.1.0")]
#[case("1.0 - 2.0", "2.0.9", "2.1.0")]
#[case(">=1.0, <2.0", "1.9.0", "2.0.0")]
#[case::alone_is_exact("1.2", "1.2.0", "1.2.1")]
#[case::above("> 1.2", "1.2.1", "1.2.0")]
#[case::up_to("<=1.2", "1.2.0", "1.2.1")]
#[case::stability("^1.0@dev", "1.9.0", "2.0.0")]
#[case::with_a_v("v1.2", "1.2.0", "1.2.1")]
#[case::above_with_a_v(">v1.2, <=v2", "1.2.1", "1.2.0")]
fn s03_78_composer(#[case] constraint: &str, #[case] inside: &str, #[case] outside: &str) {
    let manifest = format!(r#"{{"require": {{"php": ">=8.2", "ext-json": "*", "acme/left": "{constraint}"}}}}"#);
    allows("composer.json", &manifest, inside, outside);
}

#[rstest]
#[case("dev-main")]
#[case("dev-main#c0ffee")]
#[case("self.version")]
#[case("dev-fix as 1.0.x-dev")]
#[case(">=1.0 !=1.5")]
fn s03_78_composer_unreadable(#[case] constraint: &str) {
    unreadable("composer.json", &format!(r#"{{"require-dev": {{"acme/left": "{constraint}"}}}}"#));
}

/// 03.24: the last of a file wins, and what says which Pythons the project runs on is read after what only describes it.
#[rstest]
#[case(
    "pyproject.toml",
    "[project]\nrequires-python = \">=3.11\"\nclassifiers = [\"Programming Language :: Python :: 3.9\"]\n"
)]
#[case(
    "setup.cfg",
    "[metadata]\nclassifiers =\n    Programming Language :: Python :: 3.9\n[options]\npython_requires = >=3.11\n"
)]
#[case("setup.py", "setup(python_requires='>=3.11', classifiers=['Programming Language :: Python :: 3.9'])\n")]
fn s03_24_requires_python_wins_over_the_classifiers(#[case] file: &str, #[case] text: &str) {
    let last = packages(file, text).pop().expect("the language");
    assert_eq!(last.version.to_string(), "3.11.0", "{last:?}");
}

/// 03.77: what a manifest names, and what only looks like it.
#[rstest]
#[case::a_comment_of_the_template(
    "left.gemspec",
    "Gem::Specification.new do |spec|\n  # spec.add_dependency \"example-gem\", \"~> 1.0\"\n  spec.add_dependency \"left\"\nend\n",
    &["left"]
)]
#[case::a_windows_path("requirements.txt", "dir\\left.whl\nleft==1.2 \\\n    --hash=sha256:00\n", &["left"])]
#[case::go_tools(
    "go.mod",
    "module example.com/app\n\ngo 1.24\n\ntool example.com/gen\n\ntool (\n\texample.com/lint/cmd/lint // why\n)\n\nrequire (\n\texample.com/gen v1.2.3 // indirect\n\texample.com/lint v1.0.0 // indirect\n)\n",
    &["example.com/gen", "example.com/lint/cmd/lint"]
)]
fn s03_77_what_a_manifest_names(#[case] file: &str, #[case] text: &str, #[case] want: &[&str]) {
    assert_eq!(names(file, text), want);
}

/// 03.77, 04.72: `pinned-requirements` compares the lines of a file git has, so it reads them itself: as `python/pip` does.
#[test]
fn s03_77_a_requirements_line_reads_the_same_in_the_rule_on_pins() {
    let lines = [
        "left",
        "left[x]>=1",
        "left == 1.2 ; python_version > '3'",
        "left @ https://example.com/l.whl",
        "left # why",
        "left==1.0 --hash=sha256:00",
        "left --hash=sha256:00",
        "left==1.0 \\",
        "left \\",
        "./left",
        "dir/left",
        "dir\\left.whl",
        "-e .",
        "--index-url x",
        "https://example.com/l.whl",
        "git+https://example.com/l.git#egg=l",
        "",
        "# left",
        "left (>=1)",
        "left.whl/x",
    ];
    for line in lines {
        let of_rule = forge_sdk::version::Requirement::of_line(line).map(|r| r.name);
        assert_eq!(names("requirements.txt", line), Vec::from_iter(of_rule), "{line}");
    }
}
