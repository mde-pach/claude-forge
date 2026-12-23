//! Which repository files each role holds (03.48): computed once per role definition, kept between commands, and
//! read by every site that asks about roles.
//!
//! A file's roles depend only on its path, the roles' effective patterns, the units and the vendored directories.
//! Those make the index's key: while it holds, the kept memberships stand and only files listed since are matched.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use forge_core::hash::Sha256Hex;
use forge_packs::ids::RoleName;
use forge_packs::model::support::RoleMarker;

use super::Roles;
use crate::files::RepoFiles;
use crate::memory::KeptRoles;
use crate::units::Units;

/// A set of roles, by their position in the index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct RoleSet(Vec<u64>);

impl RoleSet {
    fn insert(&mut self, i: usize) {
        if self.0.len() <= i / 64 {
            self.0.resize(i / 64 + 1, 0);
        }
        self.0[i / 64] |= 1 << (i % 64);
    }

    fn contains(&self, i: usize) -> bool {
        self.0.get(i / 64).is_some_and(|w| w & (1 << (i % 64)) != 0)
    }

    fn meets(&self, other: &RoleSet) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }

    fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        self.0
            .iter()
            .enumerate()
            .flat_map(|(w, bits)| (0..64).filter(move |b| bits & (1 << b) != 0).map(move |b| w * 64 + b))
    }
}

/// The roles of every repository file.
#[derive(Debug, Clone, Default)]
pub(crate) struct RoleIndex {
    /// The roles, by position.
    position: BTreeMap<RoleName, usize>,
    /// Each repository file's roles, in the order of [`RepoFiles::paths`].
    of_file: Vec<RoleSet>,
    /// Each role's files, as positions in [`RepoFiles::paths`].
    members: Vec<Vec<usize>>,
    /// The roles carrying each marker.
    marked: BTreeMap<RoleMarker, RoleSet>,
}

impl RoleIndex {
    /// The index of `files`: the memberships the files' memory kept under the same key, plus the files listed since.
    pub(crate) fn build(roles: &Roles, files: &RepoFiles, units: &Units) -> RoleIndex {
        let all: Vec<_> = roles.all().collect();
        let position: BTreeMap<RoleName, usize> = all.iter().enumerate().map(|(i, r)| (r.name().clone(), i)).collect();
        let mut marked: BTreeMap<RoleMarker, RoleSet> = BTreeMap::new();
        for (i, role) in all.iter().enumerate() {
            for m in role.markers() {
                marked.entry(*m).or_default().insert(i);
            }
        }
        let key = key(roles, files, units);
        let kept = files.kept_roles(&key).map(|k| recalled(k, &position));
        let mut of_file = Vec::with_capacity(files.paths().len());
        let mut matched = 0;
        for path in files.paths() {
            let set = kept.as_ref().and_then(|k| k.get(path.as_str())).cloned().unwrap_or_else(|| {
                matched += 1;
                let mut set = RoleSet::default();
                let unit = units.get(units.of_path(path)).dir();
                for (i, role) in all.iter().enumerate() {
                    if role.matches(files.vendored(), unit, path) {
                        set.insert(i);
                    }
                }
                set
            });
            of_file.push(set);
        }
        let mut members = vec![Vec::new(); all.len()];
        for (f, set) in of_file.iter().enumerate() {
            for r in set.ones() {
                members[r].push(f);
            }
        }
        let index = RoleIndex { position, of_file, members, marked };
        let gone = kept.is_some_and(|k| k.len() + matched != files.paths().len());
        if matched > 0 || gone {
            files.keep_roles(index.kept(key, files));
        }
        index
    }

    /// Whether the repository file at `at` (its position in [`RepoFiles::paths`]) has the role; `None` for a role
    /// the catalog does not define.
    pub(crate) fn has(&self, at: usize, role: &RoleName) -> Option<bool> {
        let r = *self.position.get(role)?;
        Some(self.of_file.get(at).is_some_and(|s| s.contains(r)))
    }

    /// Whether the repository file at `at` has a role carrying `marker`.
    pub(crate) fn is_marked(&self, at: usize, marker: RoleMarker) -> bool {
        self.marked.get(&marker).is_some_and(|m| self.of_file.get(at).is_some_and(|s| s.meets(m)))
    }

    /// The role's files, as positions in [`RepoFiles::paths`] (sorted); empty for a role the catalog does not
    /// define.
    pub(crate) fn members(&self, role: &RoleName) -> &[usize] {
        self.position.get(role).map_or(&[], |r| &self.members[*r])
    }

    /// What the memory keeps: the key, the role names, then each file with its roles' positions.
    fn kept(&self, key: String, files: &RepoFiles) -> KeptRoles {
        let mut names: Vec<(&RoleName, usize)> = self.position.iter().map(|(n, i)| (n, *i)).collect();
        names.sort_by_key(|(_, i)| *i);
        let position = |r: usize| u16::try_from(r).unwrap_or(u16::MAX);
        KeptRoles {
            key,
            names: names.iter().map(|(n, _)| n.as_str().to_owned()).collect(),
            files: files
                .paths()
                .iter()
                .zip(&self.of_file)
                .map(|(p, s)| (p.clone(), s.ones().map(position).collect()))
                .collect(),
        }
    }
}

/// The memberships kept: each file's roles, by path, the roles read back by name.
fn recalled(kept: KeptRoles, position: &BTreeMap<RoleName, usize>) -> BTreeMap<String, RoleSet> {
    let names: Vec<Option<usize>> =
        kept.names.iter().map(|n| RoleName::parse(n).ok().and_then(|n| position.get(&n).copied())).collect();
    kept.files
        .into_iter()
        .map(|(path, roles)| {
            let mut set = RoleSet::default();
            for r in roles.into_iter().filter_map(|r| names.get(usize::from(r)).copied().flatten()) {
                set.insert(r);
            }
            (path, set)
        })
        .collect()
}

/// What a file's roles depend on, besides its path: every role's effective patterns and markers, the units and
/// the vendored directories.
fn key(roles: &Roles, files: &RepoFiles, units: &Units) -> String {
    let mut text = format!("forge {}\n", forge_core::FORGE_VERSION);
    for role in roles.all() {
        let _ = writeln!(text, "role {} {:?}", role.name(), role.markers());
        for p in role.patterns() {
            let _ = writeln!(text, "  {}", p.pattern);
        }
    }
    for unit in units.all() {
        let _ = writeln!(text, "unit {}", unit.dir());
    }
    for dir in files.vendored().dirs() {
        let _ = writeln!(text, "vendored {dir}");
    }
    Sha256Hex::of_bytes(text.as_bytes()).as_str().to_owned()
}
