//! Finding the same app for Arch: names to look up, and which answers really are that app. Order
//! of preference: official repositories, the AUR, verified Flathub apps, other Flathub apps.
use super::Foreign;
use crate::names::is_valid_pkg_name;
use serde::Serialize;
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Repo,
    Aur,
    Flathub,
}

/// One answer from a lookup, before deciding whether it is the same app.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Candidate {
    pub name: String,
    pub version: String,
    pub url: String,
    pub votes: u32,
    pub verified: bool,
    pub installed: bool,
    pub risky: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Version {
    Same,
    Newer,
    Older,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Match {
    pub source: Source,
    pub name: String,
    pub version: String,
    /// How the match's version compares with the file's.
    pub compared: Version,
    pub why: String,
    pub verified: bool,
    pub installed: bool,
    pub risky: bool,
    pub votes: u32,
}

/// Kept in line with uQ's duplicate-app keys (uq-core `dupe_apps::keys::package_key`).
const SUFFIXES: &[&str] = &[
    "-stable",
    "-desktop",
    "-bin",
    "-git",
    "-appimage",
    "-app",
    "-client",
];

/// The package name without a packaging suffix (`google-chrome-stable` -> `google-chrome`).
pub fn base_name(f: &Foreign) -> String {
    let name = f.name.to_ascii_lowercase();
    SUFFIXES
        .iter()
        .find_map(|s| name.strip_suffix(s))
        .unwrap_or(&name)
        .to_string()
}

/// Package names worth asking the repositories and the AUR about, best first.
pub fn names_to_try(f: &Foreign) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut add = |s: String| {
        if is_valid_pkg_name(&s) && !v.contains(&s) {
            v.push(s)
        }
    };
    let name = f.name.to_ascii_lowercase();
    let base = base_name(f);
    add(name.clone());
    add(base.clone());
    add(format!("{base}-bin"));
    add(format!("{name}-bin"));
    for id in f.desktop_ids.iter().chain(&f.appstream_ids) {
        let id = id.to_ascii_lowercase();
        if !id.contains('.') {
            add(id);
        }
    }
    v
}

/// The site a URL belongs to: host without `www.`, last two labels (`dl.google.com` -> `google.com`).
pub fn site(url: &str) -> Option<String> {
    let host = url.split("://").nth(1)?.split(['/', ':', '?']).next()?;
    let labels: Vec<&str> = host.trim_start_matches("www.").split('.').collect();
    (labels.len() >= 2).then(|| labels[labels.len() - 2..].join(".").to_ascii_lowercase())
}

/// Package-style candidates (repo or AUR): a name from `names_to_try`, confirmed by the same
/// home page when both sides have one.
pub fn match_packages(f: &Foreign, source: Source, cands: &[Candidate]) -> Vec<Match> {
    let tried = names_to_try(f);
    let own = site(&f.homepage);
    let mut out: Vec<(usize, Match)> = Vec::new();
    for c in cands {
        let Some(rank) = tried.iter().position(|n| *n == c.name) else {
            continue;
        };
        let theirs = site(&c.url);
        let why = match (&own, &theirs) {
            (Some(a), Some(b)) if a != b => continue,
            (Some(_), Some(_)) => "Same name and home page",
            _ => "Same name",
        };
        out.push((rank, to_match(f, source, c, why)));
    }
    out.sort_by_key(|(rank, _)| *rank);
    out.into_iter().map(|(_, m)| m).collect()
}

/// Flathub search hits (`name` = app id): the file's AppStream or desktop id, else the same app
/// name under the vendor's own reversed domain (`zoom.us` -> `us.zoom.Zoom`).
pub fn match_flathub(f: &Foreign, hits: &[Candidate]) -> Vec<Match> {
    let ids: Vec<String> = f
        .appstream_ids
        .iter()
        .chain(&f.desktop_ids)
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let base = base_name(f);
    let vendor = site(&f.homepage).map(|s| s.split('.').rev().collect::<Vec<_>>().join("."));
    let mut out = Vec::new();
    for h in hits {
        let id = h.name.to_ascii_lowercase();
        let why = if ids.contains(&id) {
            "Same app id"
        } else if id.rsplit('.').next() == Some(base.as_str())
            && vendor
                .as_ref()
                .is_some_and(|v| id.starts_with(&format!("{v}.")))
        {
            "Same app from the same vendor"
        } else {
            continue;
        };
        out.push(to_match(f, Source::Flathub, h, why));
    }
    out
}

fn to_match(f: &Foreign, source: Source, c: &Candidate, why: &str) -> Match {
    Match {
        source,
        name: c.name.clone(),
        version: c.version.clone(),
        compared: compare(&c.version, &f.version),
        why: why.to_string(),
        verified: c.verified,
        installed: c.installed,
        risky: c.risky,
        votes: c.votes,
    }
}

/// Best first: by source preference, then verified Flathub apps before others.
pub fn order(mut all: Vec<Match>) -> Vec<Match> {
    all.sort_by(|a, b| a.source.cmp(&b.source).then(b.verified.cmp(&a.verified)));
    all
}

/// Upstream version without packaging parts: Arch `1:2.3-4` and Debian `2.3-1ubuntu1` -> `2.3`.
fn upstream(v: &str) -> &str {
    let v = v.split_once(':').map_or(v, |(_, r)| r);
    v.rsplit_once('-').map_or(v, |(u, _)| u)
}

fn parts(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap_or(u64::MAX))
        .collect()
}

/// How `theirs` compares with `ours` on upstream numbers only; good enough to say "same version".
/// When one version is the other plus more numbers, they count as the same release.
pub fn compare(theirs: &str, ours: &str) -> Version {
    let (a, b) = (parts(upstream(theirs)), parts(upstream(ours)));
    if a.is_empty() || b.is_empty() {
        return Version::Unknown;
    }
    // AUR packages often drop a vendor's build number: 7.2.5 and 7.2.5.6661 are one release.
    let n = a.len().min(b.len());
    if a[..n] == b[..n] {
        return Version::Same;
    }
    match a.cmp(&b) {
        Ordering::Equal => Version::Same,
        Ordering::Greater => Version::Newer,
        Ordering::Less => Version::Older,
    }
}

#[cfg(test)]
#[path = "matching_tests.rs"]
mod tests;
