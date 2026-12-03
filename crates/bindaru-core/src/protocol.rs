//! JSON-lines protocol between the user-side client and the root helper (`pkexec bindaru helper`).
//! The helper trusts nothing in a request: it validates here, then builds argv itself.
use crate::names::check_names;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    /// Version handshake; the helper answers with its own version.
    Hello { version: String },
    /// `pacman -S --needed` for repo packages, one transaction.
    Install { names: Vec<String> },
    /// `pacman -S --needed --asdeps`: repository packages an AUR build needs. Marked as
    /// dependencies, so what only the build needed counts as left over afterwards.
    InstallDeps { names: Vec<String> },
    /// `pacman -Rns`. `typed`: held packages (pacman's `HoldPkg`) among `names` whose name the
    /// user typed to confirm; pacman's own question about them is then answered yes.
    Remove {
        names: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        typed: Vec<String>,
    },
    /// `pacman -U` of package files the user built under their bindaru build cache.
    InstallFiles { paths: Vec<String> },
    /// Add a repository to bindaru's own pacman drop-in (HTTPS, signatures required).
    AddRepo { name: String, server: String },
    /// Remove a repository bindaru added.
    RemoveRepo { name: String },
    /// Switch an official optional repository (multilib, testing) on or off.
    SetOfficialRepo { name: String, enabled: bool },
    /// Receive a signing key by its full fingerprint and locally sign it (`pacman-key`).
    TrustKey { fingerprint: String },
    /// `pacman -Sy`: refresh the package databases (after changing repositories).
    Sync,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Event {
    Hello { version: String },
    Output { line: String },
    Done { ok: bool, code: Option<i32> },
    Error { message: String },
}

/// Where a user's builds live, relative to their home.
pub const BUILD_CACHE: &str = ".cache/bindaru/build";

fn clean_abs(p: &str) -> Option<PathBuf> {
    let path = Path::new(p);
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return None;
    }
    Some(path.to_path_buf())
}

pub fn is_package_file(name: &str) -> bool {
    [".pkg.tar.zst", ".pkg.tar.xz"]
        .iter()
        .any(|e| name.ends_with(e))
        && !name.starts_with('-')
}

/// Check that every path is a package file inside `<home>/.cache/bindaru/build/`.
pub fn check_files(paths: &[String], home: &Path) -> Result<Vec<PathBuf>, String> {
    if paths.is_empty() {
        return Err("no package files".into());
    }
    let root = home.join(BUILD_CACHE);
    paths
        .iter()
        .map(|p| {
            let path = clean_abs(p).ok_or_else(|| format!("not a clean absolute path: {p:?}"))?;
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !path.starts_with(&root) || !is_package_file(name) {
                return Err(format!(
                    "not a package file under {}: {p:?}",
                    root.display()
                ));
            }
            Ok(path)
        })
        .collect()
}

/// The user's home from `/etc/passwd` text, by uid.
pub fn passwd_home(passwd: &str, uid: u32) -> Option<PathBuf> {
    passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 6 && f[2].parse() == Ok(uid)).then(|| PathBuf::from(f[5]))
    })
}

/// What the helper types into the command's questions: yes to pacman's HoldPkg question and to
/// its "remove these packages?" when held packages were confirmed by name, nothing otherwise.
pub fn answers(req: &Request) -> &'static str {
    match req {
        Request::Remove { typed, .. } if !typed.is_empty() => "y\ny\n",
        _ => "",
    }
}

/// The argv the helper runs for a request, once validated. `staged` are root-owned copies.
pub fn argv(req: &Request, staged: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = Vec::new();
    match req {
        Request::Hello { .. } => return Err("hello runs no command".into()),
        Request::Install { names } => {
            check_names(names)?;
            if names.is_empty() {
                return Err("nothing to install".into());
            }
            v.extend(["/usr/bin/pacman", "-S", "--needed", "--noconfirm", "--"].map(String::from));
            v.extend(names.iter().cloned());
        }
        Request::InstallDeps { names } => {
            check_names(names)?;
            if names.is_empty() {
                return Err("nothing to install".into());
            }
            v.extend(
                [
                    "/usr/bin/pacman",
                    "-S",
                    "--needed",
                    "--asdeps",
                    "--noconfirm",
                    "--",
                ]
                .map(String::from),
            );
            v.extend(names.iter().cloned());
        }
        Request::Remove { names, typed } => {
            check_names(names)?;
            if names.is_empty() {
                return Err("nothing to remove".into());
            }
            if typed.iter().any(|t| !names.contains(t)) {
                return Err("a typed name isn't among the packages to remove".into());
            }
            // `--noconfirm` answers no to pacman's HoldPkg question: with a typed name the
            // helper answers its questions itself (`answers`).
            let confirm: &[&str] = if typed.is_empty() {
                &["--noconfirm"]
            } else {
                &[]
            };
            v.extend(["/usr/bin/pacman", "-Rns"].map(String::from));
            v.extend(confirm.iter().map(|s| s.to_string()));
            v.push("--".into());
            v.extend(names.iter().cloned());
        }
        Request::TrustKey { .. }
        | Request::AddRepo { .. }
        | Request::RemoveRepo { .. }
        | Request::SetOfficialRepo { .. } => {
            return Err("this request edits files and runs no single command".into());
        }
        Request::Sync => v.extend(["/usr/bin/pacman", "-Sy"].map(String::from)),
        Request::InstallFiles { .. } => {
            v.extend(["/usr/bin/pacman", "-U", "--noconfirm", "--"].map(String::from));
            v.extend(staged.iter().map(|p| p.display().to_string()));
        }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_roundtrip() {
        let r = Request::Install {
            names: vec!["htop".into()],
        };
        let j = serde_json::to_string(&r).unwrap();
        assert_eq!(j, r#"{"op":"install","names":["htop"]}"#);
        assert_eq!(serde_json::from_str::<Request>(&j).unwrap(), r);
        assert!(serde_json::from_str::<Request>(r#"{"op":"shell","cmd":"id"}"#).is_err());
    }
    #[test]
    fn argv_validates_names() {
        assert!(
            argv(
                &Request::Install {
                    names: vec!["--overwrite=*".into()]
                },
                &[]
            )
            .is_err()
        );
        let a = argv(
            &Request::Remove {
                names: vec!["htop".into()],
                typed: vec![],
            },
            &[],
        )
        .unwrap();
        assert_eq!(a, ["/usr/bin/pacman", "-Rns", "--noconfirm", "--", "htop"]);
        // A held package confirmed by name: pacman asks, and the helper answers.
        let held = Request::Remove {
            names: vec!["oysterav".into()],
            typed: vec!["oysterav".into()],
        };
        assert_eq!(
            argv(&held, &[]).unwrap(),
            ["/usr/bin/pacman", "-Rns", "--", "oysterav"]
        );
        assert_eq!((answers(&held), answers(&Request::Sync)), ("y\ny\n", ""));
        let stray = Request::Remove {
            names: vec!["htop".into()],
            typed: vec!["glibc".into()],
        };
        assert!(argv(&stray, &[]).is_err());
        let d = argv(
            &Request::InstallDeps {
                names: vec!["fzf".into()],
            },
            &[],
        )
        .unwrap();
        assert!(d.contains(&"--asdeps".to_string()) && d.last().unwrap() == "fzf");
    }
    #[test]
    fn files_must_be_in_the_users_build_cache() {
        let home = Path::new("/home/u");
        let ok = "/home/u/.cache/bindaru/build/foo/foo-1-1-x86_64.pkg.tar.zst".to_string();
        assert!(check_files(&[ok], home).is_ok());
        for bad in [
            "/etc/passwd",
            "/home/u/.cache/bindaru/build/../../x.pkg.tar.zst",
            "/home/u/.cache/bindaru/build/foo/evil.sh",
            "/home/other/.cache/bindaru/build/a.pkg.tar.zst",
            "rel.pkg.tar.zst",
        ] {
            assert!(check_files(&[bad.to_string()], home).is_err(), "{bad}");
        }
        assert!(check_files(&[], home).is_err());
    }
    #[test]
    fn passwd_lookup() {
        let p = "root:x:0:0::/root:/bin/bash\nme:x:1000:1000:Me:/home/me:/bin/zsh\n";
        assert_eq!(passwd_home(p, 1000), Some(PathBuf::from("/home/me")));
        assert_eq!(passwd_home(p, 5), None);
    }
}
