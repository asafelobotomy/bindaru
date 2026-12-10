//! The only place that starts processes: pacman and curl, run unprivileged with LC_ALL=C.
use bindaru_core::{aur, names::is_valid_pkg_name, parse, pkg::Package};
use std::process::Command;

fn out(prog: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(prog)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("{prog}: {e}"))?;
    // pacman -Ss exits 1 when nothing matches; that is an empty result, not a failure.
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The text of a gzip file (the AppStream catalogue ships as `.xml.gz`).
pub fn unzip(path: &str) -> Result<String, String> {
    out("/usr/bin/zcat", &["--", path])
}

pub fn search_repo(q: &str) -> Result<Vec<Package>, String> {
    Ok(parse::parse_search(&out(
        "/usr/bin/pacman",
        &["-Ss", "--", q],
    )?))
}

pub fn installed() -> Result<Vec<Package>, String> {
    Ok(parse::parse_info(&out("/usr/bin/pacman", &["-Qi"])?, true))
}

pub fn search_aur(q: &str) -> Result<Vec<Package>, String> {
    let url = format!(
        "https://aur.archlinux.org/rpc/v5/search/{}?by=name-desc",
        q.replace(
            |c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_',
            ""
        )
    );
    let body = out("/usr/bin/curl", &["-fsS", "--max-time", "10", &url])?;
    if body.is_empty() {
        return Err("could not reach the AUR".into());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok(aur::parse_reply(&body)?
        .into_iter()
        .filter(|a| is_valid_pkg_name(&a.name))
        .map(|a| {
            let mut p = Package::new(&a.name, &a.version, "aur");
            p.votes = a.num_votes;
            p.popularity = a.popularity;
            p.risky = aur::flags(&a, now)
                .iter()
                .any(|f| f.severity == aur::Severity::Warn);
            p.description = a.description.clone().unwrap_or_default();
            p
        })
        .collect())
}

/// Names of packages that did not come from a sync repository (the AUR and manual installs).
pub fn foreign_names() -> Result<Vec<String>, String> {
    Ok(out("/usr/bin/pacman", &["-Qqm"])?
        .lines()
        .map(str::to_string)
        .filter(|n| is_valid_pkg_name(n))
        .collect())
}

pub fn installed_names() -> Result<Vec<String>, String> {
    Ok(out("/usr/bin/pacman", &["-Qq"])?
        .lines()
        .map(str::to_string)
        .filter(|n| is_valid_pkg_name(n))
        .collect())
}

/// `pacman -Ql` for these packages (names are validated by the caller).
pub fn files_of(names: &[String]) -> Result<Vec<String>, String> {
    let mut args = vec!["-Ql", "--"];
    args.extend(names.iter().map(String::as_str));
    Ok(bindaru_core::scan::package_files(&out(
        "/usr/bin/pacman",
        &args,
    )?))
}

pub fn read_conf() -> (String, String) {
    (
        std::fs::read_to_string("/etc/pacman.conf").unwrap_or_default(),
        std::fs::read_to_string(bindaru_core::repos::DROPIN_PATH).unwrap_or_default(),
    )
}

/// One package for the inspector: repo sync entry, else the installed entry, else the AUR's.
pub fn details(name: &str) -> Result<serde_json::Value, String> {
    if !is_valid_pkg_name(name) {
        return Err(format!("not a valid package name: {name:?}"));
    }
    let installed = parse::parse_info(&out("/usr/bin/pacman", &["-Qi", "--", name])?, true)
        .into_iter()
        .next();
    let repo = parse::parse_info(&out("/usr/bin/pacman", &["-Si", "--", name])?, false)
        .into_iter()
        .next();
    if let Some(mut p) = repo.or(installed.clone()) {
        if let Some(i) = installed {
            // Only the local database knows what depends on it here.
            p.required_by = i.required_by;
            p.optional_for = i.optional_for;
        }
        p.installed = out("/usr/bin/pacman", &["-Qq", "--", name])
            .map(|o| !o.trim().is_empty())
            .unwrap_or(false);
        return Ok(serde_json::json!({"package": p, "aur": null}));
    }
    let url = format!("https://aur.archlinux.org/rpc/v5/info?arg[]={name}");
    let body = out("/usr/bin/curl", &["-fsS", "--max-time", "10", &url])?;
    let a = aur::parse_reply(&body)?
        .into_iter()
        .next()
        .ok_or_else(|| format!("{name}: not found"))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut p = Package::new(&a.name, &a.version, "aur");
    p.description = a.description.clone().unwrap_or_default();
    p.depends = a.depends.clone();
    p.opt_depends = a.opt_depends.clone();
    p.make_depends = a
        .make_depends
        .iter()
        .chain(&a.check_depends)
        .cloned()
        .collect();
    p.installed = out("/usr/bin/pacman", &["-Qq", "--", name])
        .map(|o| !o.trim().is_empty())
        .unwrap_or(false);
    Ok(
        serde_json::json!({"package": p, "aur": {"maintainer": a.maintainer, "votes": a.num_votes, "popularity": a.popularity, "flags": aur::flags(&a, now)}}),
    )
}

/// Installed packages the package lists hold a newer version of (`pacman -Qu`: no network).
pub fn waiting_upgrades() -> Vec<String> {
    bindaru_core::guard::waiting(&out("/usr/bin/pacman", &["-Qu"]).unwrap_or_default())
}

/// pacman's held packages (`HoldPkg`), one name a line.
pub fn held_packages() -> String {
    out("/usr/bin/pacman-conf", &["HoldPkg"]).unwrap_or_default()
}

/// Installed packages that come from the repository `repo`.
pub fn installed_from(repo: &str) -> Vec<String> {
    let names = out("/usr/bin/pacman", &["-Slq", "--", repo]).unwrap_or_default();
    bindaru_core::guard::installed_from(&names, &installed_names().unwrap_or_default())
}

/// What the recipe in `dir` needs that isn't installed, as names pacman can install. Fails when
/// some of it is in no repository (AUR packages, each with a review of its own).
pub fn missing_build_needs(pkg: &str, dir: &std::path::Path) -> Result<Vec<String>, String> {
    use bindaru_core::guard;
    let info = Command::new("/usr/bin/makepkg")
        .arg("--printsrcinfo")
        .current_dir(dir)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("makepkg: {e}"))?;
    if !info.status.success() {
        return Err(format!("{pkg}'s recipe could not be read"));
    }
    let needs = guard::build_needs(&String::from_utf8_lossy(&info.stdout));
    if needs.is_empty() {
        return Ok(vec![]);
    }
    // `pacman -T` prints the ones nothing installed satisfies.
    let mut args = vec!["-T", "--"];
    args.extend(needs.iter().map(String::as_str));
    let missing: Vec<String> = out("/usr/bin/pacman", &args)?
        .lines()
        .map(|l| guard::bare(l).to_string())
        .filter(|n| is_valid_pkg_name(n))
        .collect();
    // Something a repository package provides installs by that name; the rest is AUR-only.
    let absent: Vec<String> = missing
        .iter()
        .filter(|n| {
            out(
                "/usr/bin/pacman",
                &["-Sp", "--print-format", "%n", "--", n.as_str()],
            )
            .map(|o| o.trim().is_empty())
            .unwrap_or(true)
        })
        .cloned()
        .collect();
    match guard::needs_aur_first(pkg, &absent) {
        Some(why) => Err(why),
        None => Ok(missing),
    }
}

/// Installed packages that own a kernel image (`/usr/lib/modules/<version>/vmlinuz`).
pub fn kernels() -> Vec<String> {
    let images: Vec<String> = std::fs::read_dir("/usr/lib/modules")
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path().join("vmlinuz"))
        .filter(|p| p.is_file())
        .map(|p| p.display().to_string())
        .collect();
    if images.is_empty() {
        return vec![];
    }
    let mut args = vec!["-Qqo", "--"];
    args.extend(images.iter().map(String::as_str));
    let mut names: Vec<String> = out("/usr/bin/pacman", &args)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .filter(|n| is_valid_pkg_name(n))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// `-jN` for a build when neither the environment nor makepkg.conf chose: makepkg builds on one
/// core by default. The same rule Bindle's AUR builds follow.
pub fn parallel_make() -> Option<String> {
    if std::env::var_os("MAKEFLAGS").is_some() {
        return None;
    }
    let conf = std::fs::read_to_string("/etc/makepkg.conf").unwrap_or_default();
    if conf
        .lines()
        .any(|l| l.trim_start().starts_with("MAKEFLAGS="))
    {
        return None;
    }
    let n = std::thread::available_parallelism().map_or(1, |n| n.get());
    (n > 1).then(|| format!("-j{n}"))
}

/// Run `cmd` with its stdout and stderr read line by line into `out`, as they arrive.
pub fn run_lines(
    cmd: &mut Command,
    out: &mut dyn FnMut(&str),
) -> std::io::Result<std::process::ExitStatus> {
    use std::io::BufRead;
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let readers: Vec<_> = [
        Box::new(child.stdout.take().expect("piped")) as Box<dyn std::io::Read + Send>,
        Box::new(child.stderr.take().expect("piped")),
    ]
    .into_iter()
    .map(|r| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in std::io::BufReader::new(r).lines().map_while(Result::ok) {
                // A progress meter (curl, git) redraws its line with \r: keep what a terminal
                // would show, the last thing drawn.
                let shown = l.rsplit('\r').find(|p| !p.trim().is_empty()).unwrap_or("");
                let _ = tx.send(shown.to_string());
            }
        })
    })
    .collect();
    drop(tx);
    for l in rx {
        out(&l);
    }
    for r in readers {
        let _ = r.join();
    }
    child.wait()
}
