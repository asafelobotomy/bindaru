//! Packages made for other distributions (.deb, .rpm): what one is, read from its metadata without
//! running anything. `scripts` says what it would do as root, `matching` finds the same app for
//! Arch, and `boxes` plans the container fallback. Reading the files is the CLI's job (`sys`).
pub mod boxes;
pub mod matching;
pub mod scripts;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Deb,
    Rpm,
}

impl Kind {
    /// By file name: `.deb` or `.rpm`, any case. Anything else is not a foreign package.
    pub fn from_path(path: &str) -> Option<Kind> {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".deb") {
            Some(Kind::Deb)
        } else if lower.ends_with(".rpm") {
            Some(Kind::Rpm)
        } else {
            None
        }
    }
}

/// One foreign package, from its control file (deb) or header (rpm) and its file list.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Foreign {
    pub kind: Option<Kind>,
    pub name: String,
    pub version: String,
    pub arch: String,
    pub summary: String,
    pub vendor: String,
    pub homepage: String,
    /// Dependency names as the other distribution spells them (shown, never translated).
    pub depends: Vec<String>,
    /// AppStream ids from usr/share/metainfo or usr/share/appdata (`.desktop` suffix dropped).
    pub appstream_ids: Vec<String>,
    /// `.desktop` file names under usr/share/applications, without `.desktop`.
    pub desktop_ids: Vec<String>,
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.eq_ignore_ascii_case(key) && !l.starts_with([' ', '\t'])).then_some(v.trim())
    })
}

/// A Debian `control` file. `Depends: a (>= 1), b | c` keeps `a`, `b | c` as written.
pub fn parse_deb_control(text: &str) -> Foreign {
    let get = |k| field(text, k).unwrap_or("").to_string();
    let depends = get("Depends")
        .split(',')
        .map(|d| d.split('(').next().unwrap_or("").trim().to_string())
        .filter(|d| !d.is_empty())
        .collect();
    let vendor = field(text, "Maintainer")
        .map(|m| m.split('<').next().unwrap_or(m).trim().to_string())
        .unwrap_or_default();
    Foreign {
        kind: Some(Kind::Deb),
        name: get("Package"),
        version: get("Version"),
        arch: get("Architecture"),
        summary: get("Description"),
        vendor,
        homepage: get("Homepage"),
        depends,
        ..Foreign::default()
    }
}

/// The query format the CLI passes to `rpm -qp --qf`; `parse_rpm_query` reads its answer.
pub const RPM_QUERY: &str = "Name: %{NAME}\nVersion: %{VERSION}-%{RELEASE}\nArch: %{ARCH}\n\
Summary: %{SUMMARY}\nVendor: %{VENDOR}\nURL: %{URL}\n[Requires: %{REQUIRENAME}\n]";

pub fn parse_rpm_query(text: &str) -> Foreign {
    let get = |k| field(text, k).unwrap_or("").to_string();
    let none = |v: String| if v == "(none)" { String::new() } else { v };
    let depends = text
        .lines()
        .filter_map(|l| l.strip_prefix("Requires: "))
        .map(str::trim)
        .filter(|d| !d.starts_with("rpmlib(") && !d.starts_with('/') && !d.is_empty())
        .map(str::to_string)
        .collect();
    Foreign {
        kind: Some(Kind::Rpm),
        name: get("Name"),
        version: get("Version"),
        arch: get("Arch"),
        summary: none(get("Summary")),
        vendor: none(get("Vendor")),
        homepage: none(get("URL")),
        depends,
        ..Foreign::default()
    }
}

/// Fills `appstream_ids` and `desktop_ids` from the package's file list (one path per line, with
/// or without a leading `./` or `/`).
pub fn add_file_list(f: &mut Foreign, files: &str) {
    for p in files
        .lines()
        .map(|l| l.trim_start_matches("./").trim_start_matches('/'))
    {
        let Some(base) = p.rsplit('/').next() else {
            continue;
        };
        if (p.starts_with("usr/share/metainfo/") || p.starts_with("usr/share/appdata/"))
            && (base.ends_with(".metainfo.xml") || base.ends_with(".appdata.xml"))
        {
            let id = base
                .trim_end_matches(".metainfo.xml")
                .trim_end_matches(".appdata.xml");
            push_unique(&mut f.appstream_ids, id.trim_end_matches(".desktop"));
        } else if p.starts_with("usr/share/applications/") && base.ends_with(".desktop") {
            push_unique(&mut f.desktop_ids, base.trim_end_matches(".desktop"));
        }
    }
}

/// The `<id>` of an AppStream file, which can differ from its file name.
pub fn appstream_id(xml: &str) -> Option<String> {
    let start = xml.find("<id>")? + 4;
    let end = start + xml[start..].find("</id>")?;
    let id = xml[start..end].trim().trim_end_matches(".desktop");
    (!id.is_empty()).then(|| id.to_string())
}

pub fn push_unique(v: &mut Vec<String>, s: &str) {
    if !s.is_empty() && !v.iter().any(|x| x == s) {
        v.push(s.to_string());
    }
}

#[cfg(test)]
mod tests;
