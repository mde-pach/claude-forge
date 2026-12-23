//! npm: a new dependency with a registry spec, looked up on the npm registry.

use forge_sdk::action::NewDependency;
use forge_sdk::files::FileView;
use forge_sdk::version::{Version, VersionRange};
use serde_json::Value;

use super::{Declared, Run, date_of, parse_iso8601};
use crate::support::text::{dir_of, join};
use crate::support::{Call, ExtError, regex};

/// The registry name and range of a spec; `None` when it is not a registry spec.
fn registry_spec(name: &str, spec: &str) -> Option<(String, String)> {
    let s = spec.trim();
    if s.starts_with("npm:") {
        let c = regex!(r"^npm:((?:@[^/@]+/)?[^@]+)(?:@(.*))?$").captures(s)?;
        let range = c.get(2).map(|m| m.as_str()).filter(|r| !r.is_empty()).unwrap_or("*");
        return Some((c[1].to_owned(), range.to_owned()));
    }
    if regex!(r"^(workspace|file|link|portal|patch|catalog|git|git\+[a-z]+|github|gitlab|bitbucket|https?):")
        .is_match(s)
        || regex!(r"^[^@\s]+/\S+$").is_match(s)
        || s.starts_with('.')
        || s.starts_with('/')
    {
        return None;
    }
    Some((name.to_owned(), if s.is_empty() { "*" } else { s }.to_owned()))
}

/// The registries `.npmrc` names: the default one, and each scope's.
#[derive(Default)]
struct NpmRegistries {
    default: Option<String>,
    scopes: Vec<(String, String)>,
}

/// The `.npmrc` of the package's directory, then the repository's.
fn npm_registries(call: &Call<'_>, dir: &str) -> Result<NpmRegistries, ExtError> {
    let mut out = NpmRegistries::default();
    let repo = FileView::new(&call.req.root);
    let own = join(dir, ".npmrc").map(|p| call.read(&p)).transpose()?.flatten();
    for text in [own, repo.read_text(".npmrc")?].into_iter().flatten() {
        for raw in text.lines() {
            let l = regex!(r"[#;].*$").replace(raw, "");
            let l = l.trim();
            if let Some(c) = regex!(r"^(@[^:\s]+):registry\s*=\s*(\S+)").captures(l)
                && !out.scopes.iter().any(|(s, _)| s == &c[1])
            {
                out.scopes.push((c[1].to_owned(), c[2].to_owned()));
            }
            if let Some(c) = regex!(r"^registry\s*=\s*(\S+)").captures(l)
                && out.default.is_none()
            {
                out.default = Some(c[1].to_owned());
            }
        }
    }
    Ok(out)
}

impl NpmRegistries {
    /// Whether `name` is looked up at npm's public registry: its scope's registry, else the default one, is npm's.
    fn public(&self, name: &str) -> bool {
        let scope = name.starts_with('@').then(|| name.split('/').next().unwrap_or(""));
        let url =
            scope.and_then(|s| self.scopes.iter().find(|(k, _)| k == s).map(|(_, v)| v)).or(self.default.as_ref());
        url.is_none_or(|u| is_npmjs(u))
    }
}

/// Whether a registry URL is npm's public one.
fn is_npmjs(url: &str) -> bool {
    regex!(r"^https?://registry\.npmjs\.(org|com)/?$").is_match(url)
        || regex!(r"^https?://registry\.yarnpkg\.com/?$").is_match(url)
}

/// What npm says of a package: each version's deprecation, its dist-tags, when it was created.
struct NpmFacts {
    versions: Vec<(String, Option<String>)>,
    tags: Vec<(String, String)>,
    created: Option<u64>,
}

fn npm_facts(doc: &Value) -> NpmFacts {
    let obj = |k: &str| doc.get(k).and_then(Value::as_object);
    let versions = obj("versions")
        .into_iter()
        .flatten()
        .map(|(v, m)| (v.clone(), m.get("deprecated").and_then(Value::as_str).map(str::to_owned)))
        .collect();
    let tags =
        obj("dist-tags").into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect();
    let created = obj("time").and_then(|t| t.get("created")).and_then(Value::as_str).and_then(parse_iso8601);
    NpmFacts { versions, tags, created }
}

/// The newest version the range allows, as npm installs it: the newest release, else the newest pre-release.
fn newest<'v>(versions: &'v [(String, Option<String>)], range: &str) -> Option<&'v str> {
    let range = VersionRange::parse(range).ok()?;
    let allowed = versions.iter().filter_map(|(v, _)| Some((Version::read(v)?, v.as_str())));
    allowed.filter(|(v, _)| range.contains(v)).max_by_key(|(v, _)| (!v.is_prerelease(), v.clone())).map(|x| x.1)
}

/// Looks a new dependency up, unless one of its specs or its registry is not npm's.
pub(super) fn look_up(run: &mut Run<'_>, declared: &Declared<'_>) -> Result<(), ExtError> {
    let dep = declared.first;
    let spec = |d: &NewDependency| registry_spec(&d.written, d.value.as_str()?);
    let Some((name, range)) = spec(dep).filter(|_| declared.all().all(|d| spec(d).is_some())) else {
        return Ok(());
    };
    if !npm_registries(run.call, dir_of(&dep.file))?.public(&name) {
        return Ok(());
    }
    let url = format!("{}/{}", run.base, name.replacen('/', "%2f", 1));
    run.look_up(&url, dep, (&name, "the npm registry"), |doc, run| npm_findings(&npm_facts(doc), &name, &range, run));
    Ok(())
}

/// What npm's facts of a new dependency report: the version its range takes deprecated, no version matching, a
/// package too new.
fn npm_findings(f: &NpmFacts, name: &str, range: &str, run: &Run<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let v = f.tags.iter().find(|(t, _)| t == range).map(|(_, v)| v.as_str()).or_else(|| newest(&f.versions, range));
    let deprecated = v.and_then(|v| f.versions.iter().find(|(x, _)| x == v)).and_then(|(_, d)| d.as_deref());
    if let (Some(v), Some(dep)) = (v, deprecated.filter(|d| !d.is_empty())) {
        out.push(format!("{name}@{v} is deprecated: {}", dep.split_whitespace().collect::<Vec<_>>().join(" ")));
    }
    if v.is_none() && !f.versions.is_empty() {
        out.push(format!("{name}: no published version matches {range}"));
    }
    if let Some(created) = f.created.filter(|t| run.recent(*t)) {
        out.push(format!(
            "{name} was first published {}, less than {} days ago; a new package needs the user's review before it is used",
            date_of(created),
            run.cooldown_days()
        ));
    }
    out
}
