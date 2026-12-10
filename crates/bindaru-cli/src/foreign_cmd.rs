//! `bindaru open FILE` (what a .deb or .rpm is and where to get the same app for Arch) and
//! `bindaru box …` (the container fallback). The box commands run as the user, never through the
//! root helper: rootless Podman keeps the box's "root" the user's own account.
use crate::exec::Failure;
use crate::foreign_sys as fs;
use bindaru_core::foreign::{
    Kind,
    boxes::{self, BoxApp},
    matching::{self, Source},
};
use clap::Subcommand;
use serde_json::json;

#[cfg(test)]
mod tests {
    #[test]
    fn app_ids() {
        assert!(super::valid_app_id("com.google.Chrome"));
        assert!(super::valid_app_id("us.zoom.Zoom"));
        assert!(!super::valid_app_id("zoom"));
        assert!(!super::valid_app_id("com..x"));
        assert!(!super::valid_app_id("com.x.y;rm"));
    }
}

#[derive(Subcommand)]
pub enum BoxCmd {
    /// Install a .deb or .rpm in uQ's box for its family and add its apps to the menu.
    Install {
        file: String,
        /// Install even though oysterAV couldn't scan the file.
        #[arg(long)]
        no_scan: bool,
    },
    /// Remove an app installed in a box (by its package name, or by one of its menu entries as
    /// uQ's app menu knows it); the box goes with its last app.
    Remove {
        package: Option<String>,
        /// A menu entry's file name (`uq-ubuntu-google-chrome.desktop`).
        #[arg(long, conflicts_with = "package")]
        entry: Option<String>,
    },
    /// Apps installed in boxes.
    List,
    /// What can be updated in uQ's boxes (bindleUP's check): `package version [box]` per line,
    /// or with --json `{"boxes": [names], "updates": [{"box", "package", "version"}]}`.
    Updates,
    /// Update uQ's boxes (bindleUP's step): packages and the vendors' own update sources.
    Upgrade,
    /// Which box app owns a menu entry (a file name in ~/.local/share/applications).
    Owner { entry: String },
}

fn records_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/share")))
        .unwrap_or_else(|| "/tmp".into());
    base.join("bindaru/boxes.json")
}

pub fn records() -> Vec<BoxApp> {
    std::fs::read_to_string(records_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save(apps: &[BoxApp]) -> Result<(), String> {
    let p = records_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(apps).expect("serializes"),
    )
    .and_then(|_| std::fs::rename(&tmp, &p))
    .map_err(|e| format!("{}: {e}", p.display()))
}

/// The file as an absolute path, if it is a regular .deb or .rpm.
fn checked(file: &str) -> Result<(String, Kind), String> {
    let p = std::fs::canonicalize(file).map_err(|e| format!("{file}: {e}"))?;
    let s = p
        .to_str()
        .ok_or("the file's path isn't valid text")?
        .to_string();
    let kind = Kind::from_path(&s).ok_or("not a .deb or .rpm file")?;
    if !p.is_file() {
        return Err(format!("{s}: not a file"));
    }
    Ok((s, kind))
}

/// Distrobox needs a container engine as well: Podman (uQ's pick) or Docker.
fn have_distrobox() -> bool {
    let on = |p: &str| std::path::Path::new(p).exists();
    on("/usr/bin/distrobox") && (on("/usr/bin/podman") || on("/usr/bin/docker"))
}

/// uQ's own boxes that exist now (never the user's other boxes); none without distrobox.
fn our_boxes() -> Vec<String> {
    if !have_distrobox() {
        return vec![];
    }
    fs::existing_boxes()
        .into_iter()
        .filter(|b| boxes::family_of_box(b).is_some())
        .collect()
}

pub fn open(file: &str, offline: bool, json_out: bool) -> Result<(), Failure> {
    let (path, kind) = checked(file)?;
    let read = fs::read(&path, kind)?;
    let pkg = &read.pkg;
    let names = matching::names_to_try(pkg);
    let mut matches = matching::match_packages(pkg, Source::Repo, &fs::repo_candidates(&names));
    let mut unreachable = Vec::new();
    if !offline {
        match fs::aur_candidates(&names) {
            Ok(c) => matches.extend(matching::match_packages(pkg, Source::Aur, &c)),
            Err(e) => unreachable.push(e),
        }
        match fs::flathub_candidates(&matching::base_name(pkg)) {
            Ok(c) => matches.extend(matching::match_flathub(pkg, &c)),
            Err(e) => unreachable.push(e),
        }
    }
    let matches = matching::order(matches);
    let fam = boxes::family(kind);
    let in_box = records().into_iter().find(|a| a.package == pkg.name);
    let doc = json!({
        "file": path, "kind": kind, "package": pkg, "findings": read.findings,
        "matches": matches, "unreachable": unreachable, "installed_in_box": in_box,
        "box": {
            "name": fam.box_name, "label": fam.label, "image": fam.image,
            "exists": have_distrobox() && fs::existing_boxes().iter().any(|b| b == fam.box_name),
            "first_size_mb": fam.first_size_mb, "distrobox": have_distrobox(),
        },
    });
    if json_out {
        println!("{doc}");
        return Ok(());
    }
    println!(
        "{} {} ({:?}) from {}",
        pkg.name, pkg.version, kind, pkg.vendor
    );
    for f in &read.findings {
        println!("  as root: {} [{} line {}]", f.text, f.source, f.line);
    }
    if matches.is_empty() {
        println!(
            "No Arch equivalent found. `bindaru box install {path}` runs it in {}.",
            fam.label
        );
    }
    for m in &matches {
        println!(
            "  {:?} {} {} ({:?} version; {})",
            m.source, m.name, m.version, m.compared, m.why
        );
    }
    unreachable.iter().for_each(|u| println!("  ({u})"));
    Ok(())
}

/// A Flathub app id: reverse-domain words (`com.google.Chrome`), at least three of them.
pub fn valid_app_id(id: &str) -> bool {
    id.split('.').count() >= 3
        && id.len() <= 255
        && id.split('.').all(|w| {
            !w.is_empty()
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// Install a Flathub app for this user (the same place uQ's app menu uninstalls user apps from).
pub fn flatpak(app_id: &str, ndjson: bool) -> Result<(), Failure> {
    if !valid_app_id(app_id) {
        return Err(format!("not a Flathub app id: {app_id:?}").into());
    }
    if !std::path::Path::new("/usr/bin/flatpak").exists() {
        return Err("Flatpak isn't installed; install the flatpak package first"
            .to_string()
            .into());
    }
    let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    run_step(
        ndjson,
        "remote",
        "Add Flathub for your account",
        &s(&[
            "flatpak",
            "remote-add",
            "--user",
            "--if-not-exists",
            "flathub",
            "https://dl.flathub.org/repo/flathub.flatpakrepo",
        ]),
    )?;
    let title = format!("Install {app_id} from Flathub");
    run_step(
        ndjson,
        "install",
        &title,
        &s(&[
            "flatpak",
            "install",
            "--user",
            "--noninteractive",
            "flathub",
            app_id,
        ]),
    )?;
    Ok(())
}

fn step(ndjson: bool, id: &str, title: &str, state: &str, detail: &str) {
    if ndjson {
        println!(
            "{}",
            json!({"event": "step", "id": id, "title": title, "state": state, "detail": detail})
        );
    } else if state == "start" {
        println!("==> {title}");
    } else if state == "output" {
        println!("    {detail}");
    }
}

fn run_step(ndjson: bool, id: &str, title: &str, argv: &[String]) -> Result<(), String> {
    step(ndjson, id, title, "start", "");
    let r = fs::run_argv(argv, &mut |l| {
        step(ndjson, id, title, "output", &boxes::plain(l))
    });
    step(
        ndjson,
        id,
        title,
        if r.is_ok() { "done" } else { "failed" },
        "",
    );
    r
}

pub fn run(cmd: BoxCmd, json_out: bool, ndjson: bool) -> Result<(), Failure> {
    match cmd {
        BoxCmd::List => {
            let apps = records();
            if json_out || ndjson {
                println!("{}", json!(apps));
            } else {
                apps.iter()
                    .for_each(|a| println!("{} {} [{}]", a.package, a.version, a.box_name));
            }
        }
        BoxCmd::Owner { entry } => {
            let apps = records();
            let a = boxes::owner_of(&apps, &entry);
            println!("{}", json!(a));
        }
        BoxCmd::Updates => {
            let mine = our_boxes();
            let found: Vec<serde_json::Value> = mine
                .iter()
                .filter_map(|b| boxes::family_of_box(b))
                .flat_map(|f| {
                    fs::box_updates(f).into_iter().map(move |u| {
                        let (package, version) = u.split_once(' ').unwrap_or((&u, ""));
                        json!({"box": f.box_name, "package": package, "version": version})
                    })
                })
                .collect();
            if json_out || ndjson {
                println!("{}", json!({"boxes": mine, "updates": found}));
            } else {
                for u in &found {
                    let s = |k: &str| u[k].as_str().unwrap_or("").to_string();
                    println!("{} {} [{}]", s("package"), s("version"), s("box"));
                }
            }
        }
        BoxCmd::Upgrade => {
            let mine = our_boxes();
            if !mine.is_empty() {
                run_step(
                    ndjson,
                    "upgrade",
                    "Update container apps",
                    &boxes::upgrade(&mine),
                )?;
            }
        }
        BoxCmd::Install { file, no_scan } => install(&file, no_scan, ndjson)?,
        BoxCmd::Remove { package, entry } => {
            let package = match (package, entry) {
                (Some(p), None) => p,
                (None, Some(e)) => boxes::owner_of(&records(), &e)
                    .map(|a| a.package.clone())
                    .ok_or_else(|| format!("{e}: not an app bindaru installed in a box"))?,
                _ => {
                    return Err("say which app: a package name or --entry FILE"
                        .to_string()
                        .into());
                }
            };
            remove(&package, ndjson)?
        }
    }
    Ok(())
}

fn install(file: &str, no_scan: bool, ndjson: bool) -> Result<(), String> {
    if !have_distrobox() {
        return Err(
            "container apps need distrobox and podman; install them first \
(`bindaru install distrobox podman`)"
                .into(),
        );
    }
    let (path, kind) = checked(file)?;
    let read = fs::read(&path, kind)?;
    let fam = boxes::family(kind);
    step(ndjson, "scan", "Scan the file with oysterAV", "start", "");
    match fs::scan_file(&path) {
        Ok(true) => step(ndjson, "scan", "Scan the file with oysterAV", "done", ""),
        Ok(false) => {
            return Err("oysterAV found a threat in this file; nothing was installed".into());
        }
        Err(e) if no_scan => step(ndjson, "scan", "Scan the file with oysterAV", "skipped", &e),
        Err(e) => return Err(format!("{e}. Install anyway with --no-scan")),
    }
    if !fs::existing_boxes().iter().any(|b| b == fam.box_name) {
        let title = format!("Set up the {} box (once)", fam.label);
        run_step(ndjson, "create", &title, &boxes::create(fam))?;
    }
    let title = format!("Install {} in the {} box", read.pkg.name, fam.label);
    run_step(ndjson, "install", &title, &boxes::install(fam, &path))?;
    let mut entries = Vec::new();
    for id in &read.pkg.desktop_ids {
        let t = format!("Add {id} to the app menu");
        if run_step(
            ndjson,
            "export",
            &t,
            &boxes::export(fam.box_name, id, false),
        )
        .is_ok()
        {
            entries.push(boxes::exported_file(fam.box_name, id));
        }
    }
    let mut apps = records();
    apps.retain(|a| !(a.package == read.pkg.name && a.box_name == fam.box_name));
    apps.push(BoxApp {
        box_name: fam.box_name.into(),
        package: read.pkg.name.clone(),
        version: read.pkg.version.clone(),
        entries,
    });
    save(&apps)
}

fn remove(package: &str, ndjson: bool) -> Result<(), String> {
    let mut apps = records();
    let app = apps
        .iter()
        .find(|a| a.package == package)
        .cloned()
        .ok_or_else(|| format!("{package} isn't installed in a box"))?;
    let fam = boxes::family_of_box(&app.box_name).ok_or("not one of uQ's boxes")?;
    for e in &app.entries {
        let id = e
            .trim_start_matches(&format!("{}-", app.box_name))
            .trim_end_matches(".desktop");
        let t = format!("Take {id} off the app menu");
        run_step(
            ndjson,
            "unexport",
            &t,
            &boxes::export(&app.box_name, id, true),
        )?;
    }
    let title = format!("Remove {package} from the {} box", fam.label);
    run_step(ndjson, "remove", &title, &boxes::remove(fam, package))?;
    apps.retain(|a| a.package != package);
    save(&apps)?;
    if !apps.iter().any(|a| a.box_name == app.box_name) {
        let t = format!("Remove the {} box (no apps left in it)", fam.label);
        run_step(ndjson, "rm-box", &t, &boxes::remove_box(&app.box_name))?;
    }
    Ok(())
}
