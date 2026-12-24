//! 10 "The record" and "`forge diff` and `--dry-run`": 10.52–10.59.

use std::fs;

use super::*;

#[test]
fn s10_52_each_record_lists_its_audience_exactly() {
    let p = fresh();
    p.apply();
    let shared = recorded_files(&p.path("forge.lock"));
    let machine = recorded_files(&p.machine_record());
    assert!(shared.iter().any(|f| f.starts_with(".claude/rules/forge-")), "{shared:?}");
    assert!(!shared.iter().any(|f| f.contains(".git/hooks") || f.contains("quality-reviewer")), "{shared:?}");
    assert!(machine.contains(&".git/hooks/pre-commit".to_string()), "{machine:?}");
    assert!(!machine.iter().any(|f| f.starts_with(".claude/rules/")), "{machine:?}");
    let shared_entries = record_table(&p.path("forge.lock"), "entries");
    assert!(shared_entries.iter().all(|e| text_of(e, "file") != Some(".claude/settings.local.json")));
}

// The other shared artifacts: s10_4. Here, the record: its first lines, and no path of the machine.
#[test]
fn s10_53_the_shared_record_is_the_same_on_every_machine() {
    let a = fresh();
    let b = fresh();
    a.apply();
    b.apply();
    assert_eq!(a.read("forge.lock"), b.read("forge.lock"));
    let lock = a.read("forge.lock");
    assert!(lock.starts_with("# Generated file: do not edit.\nforge = \""), "{lock}");
    assert!(!lock.contains(&a.sandbox().display().to_string()), "a machine path in the shared record:\n{lock}");
}

#[test]
fn s10_54_a_record_listing_nothing_is_deleted() {
    let p = fresh();
    p.apply();
    p.assert_exists("forge.lock");
    assert!(p.machine_record().exists());
    p.forge(["remove", "--yes"]).success();
    p.assert_absent("forge.lock");
    assert!(!p.machine_record().exists(), "an empty machine record was kept");
}

#[test]
fn s10_55_a_record_that_does_not_parse_fails_every_reader() {
    let p = fresh();
    p.apply();
    p.file("forge.lock", "# Generated file: do not edit.\nforge = \"0.7.0\"\n[[files]\npath = \n");
    for args in [&["status"][..], &["diff"], &["remove", "--yes"], &["apply", "--yes"]] {
        let run = p.forge(args.iter().copied());
        run.exit(2)
            .stderr_has("forge.lock: ")
            .stderr_has("; restore it from git, or delete it and run `claude-forge apply`");
    }
}

#[test]
fn s10_56_a_record_with_a_bad_entry_is_refused_whole() {
    // A well-formed hash, so the path is the one problem refused.
    let hash = "0".repeat(64);
    let p = fresh();
    p.apply();
    let lock = p.read("forge.lock");
    let mut accepted = Vec::new();
    for extra in [
        "mystery = 1\n".to_string(),
        format!("[[files]]\npath = \"../outside.txt\"\nhash = \"{hash}\"\n"),
        format!("[[files]]\npath = \"a/./b.txt\"\nhash = \"{hash}\"\n"),
        format!("[[files]]\npath = \"a//b.txt\"\nhash = \"{hash}\"\n"),
        format!("[[files]]\npath = \"a\\\\b.txt\"\nhash = \"{hash}\"\n"),
        format!("[[files]]\npath = \"README.txt\"\nhash = \"{hash}\"\n"),
    ] {
        p.file("forge.lock", &format!("{lock}{extra}"));
        let run = p.forge(["status"]);
        if !(run.code == 2 && run.stderr.contains("forge.lock: refused: ")) {
            accepted.push(format!("{extra}=> exit {}: {}", run.code, run.stderr.trim()));
        }
    }
    assert!(accepted.is_empty(), "not refused as a whole:\n{}", accepted.join("\n"));
}

#[test]
fn s10_57_remove_reads_only_the_record_and_the_disk() {
    let p = fresh();
    p.apply();
    p.remove(".forge");
    p.forge(["remove", "--yes"]).success();
    p.assert_absent(NORMS).assert_absent("forge.lock").assert_absent(".claude/settings.json");
}

#[test]
fn s10_58_apply_dry_run_prints_the_diff_and_writes_nothing() {
    let p = fresh();
    let before = tree(p.root(), &[".git"]);
    let dry = p.forge(["apply", "--dry-run"]);
    dry.success();
    assert_eq!(dry.stdout, p.forge(["diff"]).stdout);
    assert_eq!(tree(p.root(), &[".git"]), before);
    assert!(!p.user_claude_dir().join("agents").exists());
}

#[test]
fn s10_59_remove_dry_run_prints_the_empty_change_set() {
    let p = fresh();
    p.apply();
    let before = tree(p.root(), &[".git"]);
    let dry = p.forge(["remove", "--dry-run"]);
    dry.success();
    assert!(dry.stdout.contains(NORMS) && dry.stdout.contains(".claude/settings.json"), "{}", dry.stdout);
    assert_eq!(tree(p.root(), &[".git"]), before);
    assert!(fs::metadata(p.path(".git/hooks/pre-commit")).is_ok());
}
