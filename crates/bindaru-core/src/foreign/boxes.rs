//! The container fallback: a .deb or .rpm with no Arch equivalent runs in a Distrobox of its own
//! family, one shared box per family (`uq-ubuntu`, `uq-fedora`). This file only plans: argv
//! lists and the record of what is installed where. `distrobox` itself runs in the CLI, as the
//! user (rootless Podman), never through bindaru's root helper.
use super::Kind;
use serde::{Deserialize, Serialize};

pub struct Family {
    pub box_name: &'static str,
    pub image: &'static str,
    pub label: &'static str,
    /// Install a local file inside the box (`{}` = the file's path as the box sees it).
    pub install: &'static [&'static str],
    pub remove: &'static [&'static str],
    /// Refresh the box's package lists and print what can be updated (`updates_from` reads it).
    pub check: &'static [&'static str],
    /// Rough size of a new box with its desktop integration, for the "about 1.3 GB" line.
    pub first_size_mb: u32,
}

pub const UBUNTU: Family = Family {
    box_name: "uq-ubuntu",
    image: "docker.io/library/ubuntu:24.04",
    label: "Ubuntu 24.04",
    install: &[
        "sudo",
        "env",
        "DEBIAN_FRONTEND=noninteractive",
        "apt-get",
        "install",
        "-y",
        "{}",
    ],
    remove: &[
        "sudo",
        "env",
        "DEBIAN_FRONTEND=noninteractive",
        "apt-get",
        "remove",
        "-y",
        "--",
    ],
    check: &[
        "sh",
        "-c",
        "sudo -n apt-get update -qq >/dev/null 2>&1; apt list --upgradable 2>/dev/null",
    ],
    first_size_mb: 900,
};

pub const FEDORA: Family = Family {
    box_name: "uq-fedora",
    image: "registry.fedoraproject.org/fedora-toolbox:45",
    label: "Fedora 45",
    install: &["sudo", "dnf", "install", "-y", "{}"],
    remove: &["sudo", "dnf", "remove", "-y", "--"],
    // check-update exits 100 when there is something to update.
    check: &[
        "sh",
        "-c",
        "dnf -q check-update --refresh 2>/dev/null; true",
    ],
    first_size_mb: 1100,
};

pub fn family(kind: Kind) -> &'static Family {
    match kind {
        Kind::Deb => &UBUNTU,
        Kind::Rpm => &FEDORA,
    }
}

pub fn family_of_box(name: &str) -> Option<&'static Family> {
    [&UBUNTU, &FEDORA].into_iter().find(|f| f.box_name == name)
}

/// One app installed in a box (bindaru's record, `~/.local/share/bindaru/boxes.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoxApp {
    pub box_name: String,
    /// The package's own name inside the box (`google-chrome-stable`).
    pub package: String,
    pub version: String,
    /// Exported menu entries, as file names in ~/.local/share/applications.
    pub entries: Vec<String>,
}

fn enter(box_name: &str) -> Vec<String> {
    ["distrobox", "enter", "-n", box_name, "--"]
        .map(String::from)
        .to_vec()
}

/// `distrobox create` for a family's box: no menu entry for the box itself.
pub fn create(f: &Family) -> Vec<String> {
    [
        "distrobox",
        "create",
        "--yes",
        "--no-entry",
        "--name",
        f.box_name,
        "--image",
        f.image,
    ]
    .map(String::from)
    .to_vec()
}

/// Install `host_path` (absolute) inside the box; the box sees the host's root under /run/host.
pub fn install(f: &Family, host_path: &str) -> Vec<String> {
    let inside = format!("/run/host{host_path}");
    let mut v = enter(f.box_name);
    v.extend(f.install.iter().map(|a| {
        if *a == "{}" {
            inside.clone()
        } else {
            a.to_string()
        }
    }));
    v
}

/// Put one of the box's apps (its desktop id, without `.desktop`) in uQ's app menu, unlabelled:
/// the exported file is `<box>-<id>.desktop`.
pub fn export(box_name: &str, desktop_id: &str, delete: bool) -> Vec<String> {
    let mut v = enter(box_name);
    v.extend(
        [
            "distrobox-export",
            "--app",
            desktop_id,
            "--export-label",
            "none",
        ]
        .map(String::from),
    );
    if delete {
        v.push("--delete".into());
    }
    v
}

pub fn exported_file(box_name: &str, desktop_id: &str) -> String {
    format!("{box_name}-{desktop_id}.desktop")
}

pub fn remove(f: &Family, package: &str) -> Vec<String> {
    let mut v = enter(f.box_name);
    v.extend(f.remove.iter().map(|s| s.to_string()));
    v.push(package.to_string());
    v
}

/// `distrobox rm` once the box holds no app of ours any more.
pub fn remove_box(box_name: &str) -> Vec<String> {
    ["distrobox", "rm", "--force", box_name]
        .map(String::from)
        .to_vec()
}

/// What can be updated in a box, from its `check` output: `name version` per package.
/// apt: `google-chrome-stable/stable 160.0-1 amd64 [upgradable from: 159.0-1]`.
/// dnf: `google-chrome-stable.x86_64   160.0-1   google-chrome`.
pub fn updates_from(f: &Family, text: &str) -> Vec<String> {
    let apt = f.box_name == UBUNTU.box_name;
    text.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let (name, version) = if apt {
                let (name, _) = w.first()?.split_once('/')?;
                (name, w.get(1).filter(|_| l.contains("[upgradable from:"))?)
            } else {
                let (name, _) = w.first()?.rsplit_once('.')?;
                (
                    name,
                    w.get(1).filter(|_| w.len() == 3 && !l.starts_with(' '))?,
                )
            };
            (!name.is_empty()).then(|| format!("{name} {version}"))
        })
        .collect()
}

/// A box's output line without terminal colours (distrobox colours its own lines).
pub fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // CSI: ESC [ params final-byte (@ to ~).
            if chars.next() == Some('[') {
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Ask one box what can be updated (run as the user, like every box command).
pub fn check(f: &Family) -> Vec<String> {
    let mut v = enter(f.box_name);
    v.extend(f.check.iter().map(|s| s.to_string()));
    v
}

/// bindleUP's step: update only uQ's own boxes (packages and the vendors' own update sources).
pub fn upgrade(boxes: &[String]) -> Vec<String> {
    let mut v = vec!["distrobox".to_string(), "upgrade".to_string()];
    v.extend(boxes.iter().cloned());
    v
}

/// The box an app menu entry runs in, from its `Exec=` line (`distrobox-enter -n BOX -- …` or
/// `distrobox enter -n BOX -- …`). uQ's app menu uses this to send "Uninstall…" to bindaru.
pub fn box_of_exec(exec: &str) -> Option<String> {
    let words: Vec<&str> = exec.split_whitespace().collect();
    let at = words
        .iter()
        .position(|w| w.ends_with("distrobox-enter") || *w == "enter")?;
    let n = words[at..]
        .iter()
        .position(|w| *w == "-n" || *w == "--name")?;
    let name = words.get(at + n + 1)?;
    (!name.is_empty() && !name.starts_with('-')).then(|| name.to_string())
}

/// Which recorded app owns an exported entry file name, if any.
pub fn owner_of<'a>(apps: &'a [BoxApp], entry: &str) -> Option<&'a BoxApp> {
    apps.iter().find(|a| a.entries.iter().any(|e| e == entry))
}

#[cfg(test)]
#[path = "boxes_tests.rs"]
mod tests;
