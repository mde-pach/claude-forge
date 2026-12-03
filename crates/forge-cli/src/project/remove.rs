//! `forge remove`: deletes exactly what the lock records, and the entries this machine's local
//! record says apply added to `.claude/settings.local.json`.

use forge_packs::model::Level;
use forge_render::changes::{owned_hash, read_lock};
use forge_render::lock::is_machine_entry;
use forge_render::plan::{LOCAL_SETTINGS_FILE, display_path, lock_path};
use forge_render::precommit::{block_hash, has_block, only_forge, remove_block};
use forge_render::settings::remove_entries;

use super::io::{Error, confirm, delete_path, prune_dirs, show_diff, write_settings, write_text};
use super::{Flags, base_of, local_record_path, read_local_record};

pub fn remove(flags: &Flags) -> Result<u8, Error> {
    let level = if flags.user {
        Level::User
    } else {
        Level::Project
    };
    let base = base_of(level)?;
    let lock_file = lock_path(level);
    let lock = read_lock(&base, level, lock_file)
        .map_err(|e| Error::new(format!("forge: {e}")))?
        .ok_or_else(|| {
            Error::new(format!(
                "forge: no {}; nothing to remove",
                display_path(level, &base, lock_file)
            ))
        })?;
    let read = |p: &str| std::fs::read_to_string(base.join(p)).ok();
    let show = |rel: &str| display_path(level, &base, rel);

    // the lock's entries, and this machine's from the local record (§12)
    let mut entries = lock.settings.clone();
    let mut record = None;
    if level == Level::Project {
        let path = local_record_path(&base)?;
        match read_local_record(&base)? {
            Some(r) => {
                for e in r {
                    if !entries.iter().any(|x| x.key() == e.key()) {
                        entries.push(e);
                    }
                }
                record = Some(path);
            }
            None if read(LOCAL_SETTINGS_FILE).is_some()
                && !lock.settings.iter().any(is_machine_entry) =>
            {
                eprintln!(
                    "forge: note: this machine has no record of the entries forge added to {LOCAL_SETTINGS_FILE} ({} is missing), so that file is left as it is; check it and remove forge's entries yourself",
                    path.display()
                );
            }
            None => {}
        }
    }

    let mut settings: Vec<(String, String, Option<String>)> = Vec::new();
    let mut files_seen: Vec<&str> = Vec::new();
    for e in &entries {
        if files_seen.contains(&e.file.as_str()) {
            continue;
        }
        files_seen.push(&e.file);
        let Some(before) = read(&e.file) else {
            continue;
        };
        let mine: Vec<_> = entries
            .iter()
            .filter(|x| x.file == e.file)
            .cloned()
            .collect();
        let after = remove_entries(&before, &mine)
            .map_err(|err| Error::new(format!("forge: {}: {err}; fix it and re-run", e.file)))?;
        settings.push((e.file.clone(), before, after));
    }
    let files: Vec<&String> = lock
        .files
        .keys()
        .filter(|f| base.join(f).exists())
        .collect();
    // what a .gitignore of Forge's ignores in its directory is the runtime state of the tool it
    // set up there (Serena's `.serena/cache/`): Forge's to remove with it
    let state = ignored_state(&base, &lock.files.keys().cloned().collect::<Vec<_>>());
    let mut blocks = Vec::new();
    let mut stuck = Vec::new();
    for b in &lock.blocks {
        let Some(before) = read(&b.file).filter(|t| has_block(t)) else {
            continue;
        };
        match remove_block(&base, &b.kind, &before) {
            None => stuck.push(b.file.clone()),
            Some(after) => {
                let after = (!(b.created && only_forge(&after))).then_some(after);
                blocks.push((b.clone(), before, after));
            }
        }
    }
    for f in &stuck {
        eprintln!(
            "forge: {f}: forge's pre-commit block cannot be removed safely (its begin/end markers were changed, or entries were added inside it); remove the lines between \"# forge: begin\" and \"# forge: end\" yourself"
        );
    }
    if flags.dry_run {
        for f in &files {
            println!("--- {f} (deleted)");
        }
        for f in &state {
            println!("--- {f} (deleted)");
        }
        println!("--- {} (deleted)", show(lock_file));
        for (file, before, after) in &settings {
            show_diff(Some(before), after.as_deref(), &show(file));
        }
        for (b, before, after) in &blocks {
            show_diff(Some(before), after.as_deref(), &b.file);
        }
        return Ok(0);
    }
    for (file, before, after) in &settings {
        if file.ends_with("settings.local.json") || Some(before) == after.as_ref() {
            continue;
        }
        show_diff(Some(before), after.as_deref(), &show(file));
        if !confirm(
            &format!("apply these changes to {}?", show(file)),
            flags.yes,
        )? {
            return Err(Error::new("forge: cancelled; nothing removed"));
        }
    }
    for f in &files {
        if read(f).is_some_and(|t| owned_hash(&t) != lock.files[*f]) {
            eprintln!("forge: {f} was modified since the last apply; removing it anyway");
        }
        delete_path(&base, f)?;
    }
    for f in &state {
        delete_path(&base, f)?;
    }
    // a directory Forge set up a tool in (its .gitignore): left empty, it goes too
    for d in lock
        .files
        .keys()
        .filter_map(|f| f.strip_suffix("/.gitignore"))
    {
        remove_empty_dirs(&base.join(d));
        prune_dirs(&base.join(d), &base);
    }
    for (file, _, after) in &settings {
        write_settings(&base, file, after.as_deref())?;
        if let Some(dir) = base.join(file).parent() {
            prune_dirs(dir, &base);
        }
    }
    for (b, before, after) in &blocks {
        if block_hash(before).as_deref() != Some(b.hash.as_str()) {
            eprintln!(
                "forge: {}: forge's pre-commit block was modified since the last apply; removing it anyway",
                b.file
            );
        }
        match after {
            None => delete_path(&base, &b.file)?,
            Some(t) => write_text(&base.join(&b.file), t, false)?,
        }
    }
    delete_path(&base, lock_file)?;
    if let Some(path) = &record {
        let _ = std::fs::remove_file(path);
    }
    if level == Level::Project {
        super::apply::plugins_back(&base);
    }
    // the review agent apply writes into Claude Code's user config: shared by every project, so
    // only the user level's remove deletes it
    let mut agents = 0;
    if level == Level::User
        && let Ok(dir) = super::claude_config_dir()
    {
        for p in forge_hooks::agents::uninstall(&dir).unwrap_or_default() {
            println!("forge: removed {}", p.display());
            agents += 1;
        }
    }
    let n = entries.len();
    let from: Vec<&str> = blocks.iter().map(|(b, _, _)| b.file.as_str()).collect();
    println!(
        "forge: removed {} file(s) and {n} settings entr{}{}",
        files.len() + agents,
        if n == 1 { "y" } else { "ies" },
        if from.is_empty() {
            String::new()
        } else {
            format!(", and the pre-commit block from {}", from.join(", "))
        }
    );
    Ok(u8::from(!stuck.is_empty()))
}

/// The paths a `.gitignore` Forge wrote ignores in its directory, that exist: its literal
/// patterns (`/cache`, `/project.local.yml`), read before the file is deleted.
fn ignored_state(base: &std::path::Path, owned: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for f in owned.iter().filter(|f| f.ends_with("/.gitignore")) {
        let dir = f.trim_end_matches(".gitignore");
        let Ok(text) = std::fs::read_to_string(base.join(f)) else {
            continue;
        };
        for l in text.lines().map(str::trim) {
            if l.is_empty()
                || l.starts_with('#')
                || l.starts_with('!')
                || l.contains(['*', '?', '['])
            {
                continue;
            }
            let rel = format!("{dir}{}", l.trim_matches('/'));
            if !rel.contains("..") && base.join(&rel).exists() && !owned.contains(&rel) {
                out.push(rel);
            }
        }
    }
    out
}

/// Removes the empty directories under `dir` (deepest first) and `dir` itself when it is left
/// empty; a directory holding a file is kept.
fn remove_empty_dirs(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() && !p.is_symlink() {
            remove_empty_dirs(&p);
        }
    }
    let _ = std::fs::remove_dir(dir);
}
