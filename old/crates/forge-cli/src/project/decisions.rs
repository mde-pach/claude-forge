//! Who each rule is enforced for (§5.1): `forge apply` asks about the active rules nobody decided,
//! a pack at a time (a pack's rules one by one on request), and records the answers: the
//! project's in `forge.yaml`, this person's in `.forge/local/forge.yaml`, which is never
//! committed.

use std::collections::BTreeMap;
use std::path::Path;

use super::io::Error;
use forge_packs::LOCAL_CONFIG;

use super::engine_setup::Person;
use super::{Ctx, FORGE_VERSION, Flags};
use crate::project::io::stdin_is_terminal;
use forge_packs::model::Level;

/// One answer: for the project, for this person only, or off with a reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Project,
    JustMe,
    Off(String),
}

/// Asks about the undecided rules at the terminal and records the answers. Without a terminal,
/// with `--yes` or `--dry-run`, nothing is asked: the undecided rules stay enforced for the
/// project. Whether anything was recorded (the plan is then made again).
pub fn ask(ctx: &Ctx, flags: &Flags) -> Result<bool, Error> {
    if ctx.level != Level::Project
        || flags.yes
        || flags.dry_run
        || ctx.plan.undecided.is_empty()
        || !stdin_is_terminal()
    {
        return Ok(false);
    }
    let answers = ask_with(ctx, &mut super::engine_setup::Terminal);
    record(&ctx.base, &answers)?;
    Ok(!answers.is_empty())
}

/// The questions, of `person`: the undecided rules grouped by their pack, a child pack before its
/// parent (a pack's entry also decides its child packs' rules that have none of their own).
pub fn ask_with(ctx: &Ctx, person: &mut dyn Person) -> Vec<(String, Answer)> {
    let mut by_pack: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for st in ctx
        .plan
        .active
        .iter()
        .filter(|st| ctx.plan.undecided.contains(&st.rule.id))
    {
        by_pack
            .entry(st.rule.pack.clone())
            .or_default()
            .push((st.rule.id.clone(), st.rule.description.clone()));
    }
    let mut packs: Vec<(String, Vec<(String, String)>)> = by_pack.into_iter().collect();
    packs.sort_by_key(|(p, _)| std::cmp::Reverse(p.matches('/').count()));
    let mut out = Vec::new();
    println!("forge: what the active packs enforce, and who for:");
    for (pack, rules) in packs {
        println!();
        println!("{pack} ({} rule{})", rules.len(), plural(rules.len()));
        for (id, description) in &rules {
            println!("  {id:<34} {}", short(description));
        }
        let q = "Enforce them? [p]roject / [l]ocal (just me) / [o]ff / [c]hoose per rule: ";
        match choice(person, q, true) {
            Some('c') => {
                for (id, description) in &rules {
                    println!("  {id}: {}", short(description));
                    let q = "  [p]roject / [l]ocal (just me) / [o]ff: ";
                    if let Some(a) = choice(person, q, false).and_then(|c| answer(person, c)) {
                        out.push((id.clone(), a));
                    }
                }
            }
            Some(c) => {
                if let Some(a) = answer(person, c) {
                    out.push((pack.clone(), a));
                }
            }
            None => {}
        }
    }
    out
}

/// The letter answered (`p`, `l`, `o`, and `c` where `per_rule`), asked again on anything else;
/// none on an empty answer (the rules stay undecided).
fn choice(person: &mut dyn Person, question: &str, per_rule: bool) -> Option<char> {
    loop {
        let a = person.answer(question).trim().to_lowercase();
        match a.chars().next() {
            None => return None,
            Some(c @ ('p' | 'l' | 'o')) => return Some(c),
            Some('c') if per_rule => return Some('c'),
            Some(_) => println!("  answer p, l, o{}", if per_rule { " or c" } else { "" }),
        }
    }
}

/// The answer a letter stands for; `o` asks the reason, which the project records.
fn answer(person: &mut dyn Person, c: char) -> Option<Answer> {
    match c {
        'p' => Some(Answer::Project),
        'l' => Some(Answer::JustMe),
        'o' => loop {
            let r = person.answer("  why does the project not enforce it? ");
            let r = r.trim();
            if !r.is_empty() {
                return Some(Answer::Off(r.to_string()));
            }
        },
        _ => None,
    }
}

/// Writes the answers: each in forge.yaml's `enforce` (`project`, `local`, `{off: <reason>}`),
/// and a `local` one also in this person's `.forge/local/forge.yaml`, with a `.gitignore` that
/// keeps that directory out of the repository.
pub fn record(base: &Path, answers: &[(String, Answer)]) -> Result<(), Error> {
    if answers.is_empty() {
        return Ok(());
    }
    let project: Vec<String> = answers
        .iter()
        .map(|(id, a)| {
            let v = match a {
                Answer::Project => "project".to_string(),
                Answer::JustMe => "local".to_string(),
                Answer::Off(r) => format!("{{off: {}}}", serde_json::to_string(r).expect("JSON")),
            };
            format!("  {id}: {v}")
        })
        .collect();
    write_entries(&base.join("forge.yaml"), &project, true)?;
    let mine: Vec<String> = answers
        .iter()
        .filter(|(_, a)| *a == Answer::JustMe)
        .map(|(id, _)| format!("  {id}: local"))
        .collect();
    if !mine.is_empty() {
        local_dir(base)?;
        write_entries(&base.join(LOCAL_CONFIG), &mine, false)?;
    }
    Ok(())
}

/// `.forge/local/`, this person's, made with the `.gitignore` that keeps it out of the
/// repository.
pub fn local_dir(base: &Path) -> Result<std::path::PathBuf, Error> {
    let dir = base.join(LOCAL_CONFIG);
    let dir = dir.parent().expect("a directory").to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|e| Error::new(format!("forge: {e}")))?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "# this person's own: never committed\n*\n")
            .map_err(|e| Error::new(format!("forge: {e}")))?;
    }
    Ok(dir)
}

/// Adds `entries` (indented `id: value` lines) to the `enforce:` block of the YAML file `path`,
/// creating the block, or the file (a forge.yaml with its `forge:` version when `forge_yaml`).
/// An `enforce` written another way (a flow mapping) is not rewritten: the lines are printed for
/// the person to add.
fn write_entries(path: &Path, entries: &[String], forge_yaml: bool) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::new(format!("forge: {}: {e}", path.display()));
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let version = FORGE_VERSION
                .split('.')
                .take(2)
                .collect::<Vec<_>>()
                .join(".");
            let head = if forge_yaml {
                format!("forge: \"{version}\"\n")
            } else {
                "# what I enforce on this repository beyond the project (forge apply)\n".into()
            };
            String::new() + &head
        }
        Err(e) => return Err(io(e)),
    };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    match lines.iter().position(|l| l.trim_end() == "enforce:") {
        Some(at) => {
            let mut end = at + 1;
            while end < lines.len() && (lines[end].starts_with(' ') || lines[end].starts_with('\t'))
            {
                end += 1;
            }
            for (i, e) in entries.iter().enumerate() {
                lines.insert(end + i, e.clone());
            }
        }
        None if lines.iter().any(|l| l.starts_with("enforce:")) => {
            println!(
                "forge: {} writes enforce another way; add these entries to it:",
                path.display()
            );
            for e in entries {
                println!("{e}");
            }
            return Ok(());
        }
        None => {
            lines.push("enforce:".into());
            lines.extend(entries.iter().cloned());
        }
    }
    std::fs::write(path, lines.join("\n") + "\n").map_err(io)
}

fn short(s: &str) -> String {
    let s = s.trim();
    match s.char_indices().nth(90) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The answers go where they belong: the project's in forge.yaml's enforce block (kept below
    // what it already holds), this person's in .forge/local/forge.yaml with its .gitignore.
    #[test]
    fn answers_are_recorded_where_they_belong() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("forge.yaml"),
            "forge: \"0.6\"\nenforce:\n  python: project\naccept: []\n",
        )
        .unwrap();
        record(
            d.path(),
            &[
                ("python/django".into(), Answer::JustMe),
                (
                    "docker/no-latest-tag".into(),
                    Answer::Off("we pin by digest".into()),
                ),
            ],
        )
        .unwrap();
        let project = std::fs::read_to_string(d.path().join("forge.yaml")).unwrap();
        assert_eq!(
            project,
            "forge: \"0.6\"\nenforce:\n  python: project\n  python/django: local\n  docker/no-latest-tag: {off: \"we pin by digest\"}\naccept: []\n"
        );
        let mine = std::fs::read_to_string(d.path().join(LOCAL_CONFIG)).unwrap();
        assert!(
            mine.ends_with("enforce:\n  python/django: local\n"),
            "{mine}"
        );
        let ignore = std::fs::read_to_string(d.path().join(".forge/local/.gitignore")).unwrap();
        assert!(ignore.ends_with("*\n"));
        // both files load as Forge reads them
        let c = forge_packs::load_project_config(d.path()).unwrap().unwrap();
        assert_eq!(
            c.decided("python/django/ruff"),
            forge_packs::model::Decided::JustMe
        );
        assert_eq!(
            c.decided("docker/no-latest-tag"),
            forge_packs::model::Decided::Off("we pin by digest".into())
        );
        assert_eq!(
            c.decided("python/ruff"),
            forge_packs::model::Decided::Project
        );
    }

    // Without a forge.yaml, the answers create one with its version.
    #[test]
    fn a_missing_forge_yaml_is_created() {
        let d = tempfile::tempdir().unwrap();
        record(d.path(), &[("python".into(), Answer::Project)]).unwrap();
        let project = std::fs::read_to_string(d.path().join("forge.yaml")).unwrap();
        assert!(project.starts_with("forge: \""), "{project}");
        assert!(
            project.ends_with("enforce:\n  python: project\n"),
            "{project}"
        );
        assert!(!d.path().join(LOCAL_CONFIG).exists());
    }
}
