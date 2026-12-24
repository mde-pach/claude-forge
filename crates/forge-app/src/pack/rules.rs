//! The rule cases of `forge pack test`: each prepared, grouped into the repositories they share, run on a pool of
//! workers.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use forge_project::packs::model::items::{Rule, RuleCase};
use forge_sdk::ecosystem::TestPackage;
use forge_tools::audit::Expect;

use super::test::pool;
use super::{CaseLine, Prepared, RuleCases, Shared};
use forge_project::{PROJECT_FILE, Repository};

/// The most cases one case repository runs: a larger group is split over several repositories (each with its own
/// type services) so that the workers share it.
const CASES_PER_REPOSITORY: usize = 32;

/// The repositories the prepared cases run in: the cases sharing one, in a set order, a large group split; a case
/// of its own alone. The longest first, so that no worker starts a long one last.
fn shards(prepared: Vec<Prepared<'_>>) -> Vec<Vec<Prepared<'_>>> {
    let mut groups: BTreeMap<String, Vec<Prepared<'_>>> = BTreeMap::new();
    let mut shards: Vec<Vec<Prepared<'_>>> = Vec::new();
    for p in prepared {
        match p.shared.clone() {
            Some(key) => groups.entry(key).or_default().push(p),
            None => shards.push(vec![p]),
        }
    }
    for mut group in groups.into_values() {
        group.sort_by(|a, b| (a.rule.id.as_str(), a.expect, a.index).cmp(&(b.rule.id.as_str(), b.expect, b.index)));
        let parts = group.len().div_ceil(CASES_PER_REPOSITORY);
        let size = group.len().div_ceil(parts);
        while !group.is_empty() {
            let rest = group.split_off(size.min(group.len()));
            shards.push(std::mem::replace(&mut group, rest));
        }
    }
    shards.sort_by_key(|s| std::cmp::Reverse(s.len()));
    shards
}

impl RuleCases<'_> {
    /// The cases of `rules`, each line handed to `emit` as its case ends (in no set order). The cases of one
    /// language and set of declared packages share a repository, run in sequence there with one type service per
    /// unit; a large group is split over several repositories; the repositories run on a pool of workers, one per
    /// core.
    pub(super) fn run(&self, rules: &[&Rule], emit: &mut dyn FnMut(CaseLine)) {
        let all: Vec<(&Rule, Expect, usize, &RuleCase)> = rules
            .iter()
            .flat_map(|&rule| {
                let matching = rule.tests.matching.iter().enumerate().map(move |(i, c)| (rule, Expect::Match, i, c));
                let not = rule.tests.not_matching.iter().enumerate().map(move |(i, c)| (rule, Expect::NoMatch, i, c));
                let fails = rule.tests.failing.iter().enumerate().map(move |(i, (c, _))| (rule, Expect::Fails, i, c));
                matching.chain(not).chain(fails)
            })
            .collect();
        // Prepared on the pool too: a case's installs may take a while.
        let prepared: Mutex<Vec<Prepared<'_>>> = Mutex::default();
        let chunks: Vec<Vec<_>> = all.chunks(16).map(<[_]>::to_vec).collect();
        pool(
            chunks,
            &|chunk, send| {
                for (rule, expect, index, case) in chunk {
                    match self.prepare(rule, expect, index, case) {
                        Ok(p) => {
                            if let Ok(mut v) = prepared.lock() {
                                v.push(p);
                            }
                        }
                        Err(detail) => send(CaseLine::failed(rule.id.to_string(), index, expect, detail)),
                    }
                }
            },
            emit,
        );
        let numbered: Vec<_> = shards(prepared.into_inner().unwrap_or_default()).into_iter().enumerate().collect();
        pool(numbered, &|(n, shard), send| self.run_group(&self.scratch.join(format!("repo-{n}")), shard, send), emit);
    }

    /// One case's head, change and installs (04.83), and the repository it may share.
    fn prepare<'r>(
        &self,
        rule: &'r Rule,
        expect: Expect,
        index: usize,
        case: &RuleCase,
    ) -> Result<Prepared<'r>, String> {
        let (mut head, mut files) = match case {
            RuleCase::Text { path, text } => (BTreeMap::new(), BTreeMap::from([(path.clone(), text.clone())])),
            RuleCase::Fixture { head, files } => (head.clone(), files.clone()),
        };
        let own = |m: &BTreeMap<String, String>| m.keys().any(|k| k == PROJECT_FILE || k.starts_with(".forge/"));
        let fresh = own(&head) || own(&files);
        let mut packages: Vec<_> = rule
            .tests
            .deps
            .iter()
            .map(|d| (d.ecosystem.clone(), TestPackage { name: d.name.clone(), version: d.version.clone() }))
            .collect();
        let typed = self.type_project(rule, &mut packages, &mut head, &files)?;
        let reads = self.read_ecosystems(rule, typed.as_ref(), &packages);
        let installed = self.declare_deps(&packages, &reads, &mut head, &mut files)?;
        let language = rule.scope.language.as_ref().map(ToString::to_string).unwrap_or_default();
        let mut key: Vec<String> = packages.iter().map(|(e, p)| format!("{e}:{}@{}", p.name, p.version)).collect();
        key.sort();
        key.extend(installed.iter().map(|i| i.at.display().to_string()));
        let shared = (!fresh).then(|| format!("{language}\0{}", key.join("\0")));
        Ok(Prepared { rule, expect, index, head, files, installed, shared })
    }

    /// The cases of one repository, in sequence: each case's files written, run and removed; the type services
    /// they started stopped at the end, and the repository removed.
    fn run_group(&self, dir: &Path, group: Vec<Prepared<'_>>, send: &dyn Fn(CaseLine)) {
        let made = std::fs::create_dir_all(dir).map_err(|e| e.to_string());
        let found = made.and_then(|()| Repository::at(dir.to_path_buf()).map_err(|e| e.to_string()));
        let repository = match found {
            Ok(repository) => repository,
            Err(why) => {
                for case in group {
                    send(CaseLine::failed(case.rule.id.to_string(), case.index, case.expect, why.clone()));
                }
                return;
            }
        };
        let mut shared =
            Shared { repository, previous: BTreeMap::new(), typed: Default::default(), socket: None, ready: false };
        for case in group {
            if self.started.closed() {
                break;
            }
            let id = case.rule.id.to_string();
            send(CaseLine::timed(id, case.index, case.expect, || self.judge(&case, &mut shared)));
        }
        // The repository's type service goes with it.
        if let Some(socket) = self.types_socket(&shared) {
            self.started.stop(&socket);
        }
        let _ = std::fs::remove_dir_all(self.ctx.world.home.repo_state_dir(&shared.repository.id));
        let _ = std::fs::remove_dir_all(dir);
    }
}
