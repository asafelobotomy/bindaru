//! Processes for foreign packages (.deb, .rpm): reading them with bsdtar or rpm, asking pacman,
//! the AUR and Flathub about equivalents, and running distrobox as the user. Like `sys`, the only
//! other place that starts processes; every argv is a list, never a shell line.
use bindaru_core::foreign::{self, Foreign, Kind, boxes, matching::Candidate, scripts};
use bindaru_core::{aur, names::is_valid_pkg_name, parse};
use std::io::Write;
use std::process::{Command, Stdio};

fn output(prog: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut child = Command::new(prog)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{prog}: {e}"))?;
    if let Some(bytes) = stdin {
        let mut w = child.stdin.take().expect("piped");
        let bytes = bytes.to_vec();
        // Written from a thread: a large input and a large output would otherwise block each other.
        std::thread::spawn(move || {
            let _ = w.write_all(&bytes);
        });
    }
    let o = child
        .wait_with_output()
        .map_err(|e| format!("{prog}: {e}"))?;
    Ok(o.stdout)
}

fn text(b: Vec<u8>) -> String {
    String::from_utf8_lossy(&b).into_owned()
}

const BSDTAR: &str = "/usr/bin/bsdtar";

/// Member names of a .deb (an `ar` archive): `control.tar.xz`, `data.tar.zst`, ...
fn deb_members(path: &str) -> Result<Vec<String>, String> {
    Ok(text(output(BSDTAR, &["-tf", path], None)?)
        .lines()
        .map(str::to_string)
        .collect())
}

fn member(members: &[String], prefix: &str) -> Result<String, String> {
    members
        .iter()
        .find(|m| m.starts_with(prefix))
        .cloned()
        .ok_or_else(|| format!("this .deb has no {prefix}* member; is it damaged?"))
}

/// Everything shown before installing: metadata, ids, and what its scripts do as root.
pub struct Read {
    pub pkg: Foreign,
    pub findings: Vec<scripts::Finding>,
}

pub fn read(path: &str, kind: Kind) -> Result<Read, String> {
    match kind {
        Kind::Deb => read_deb(path),
        Kind::Rpm => read_rpm(path),
    }
}

fn read_deb(path: &str) -> Result<Read, String> {
    let members = deb_members(path)?;
    let control_tar = output(
        BSDTAR,
        &["-xOf", path, &member(&members, "control.tar")?],
        None,
    )?;
    let from_control = |name: &str| -> String {
        let a = text(output(BSDTAR, &["-xOf", "-", name], Some(&control_tar)).unwrap_or_default());
        if a.is_empty() {
            let b = format!("./{name}");
            text(output(BSDTAR, &["-xOf", "-", &b], Some(&control_tar)).unwrap_or_default())
        } else {
            a
        }
    };
    let control = from_control("control");
    if control.trim().is_empty() {
        return Err("this .deb has no control file; is it damaged?".into());
    }
    let mut pkg = foreign::parse_deb_control(&control);
    let mut findings = Vec::new();
    for s in scripts::DEB_SCRIPTS {
        findings.extend(scripts::scan_script(s, &from_control(s)));
    }
    let data = member(&members, "data.tar")?;
    // The data archive is decompressed through a pipe, never written to disk.
    let mut lister = Command::new(BSDTAR)
        .args(["-xOf", path, &data])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("bsdtar: {e}"))?;
    let listing = Command::new(BSDTAR)
        .args(["-tf", "-"])
        .stdin(lister.stdout.take().expect("piped"))
        .output()
        .map_err(|e| format!("bsdtar: {e}"))?;
    let _ = lister.wait();
    let files = text(listing.stdout);
    foreign::add_file_list(&mut pkg, &files);
    findings.extend(scripts::scan_files(&files));
    Ok(Read { pkg, findings })
}

fn read_rpm(path: &str) -> Result<Read, String> {
    const RPM: &str = "/usr/bin/rpm";
    if !std::path::Path::new(RPM).exists() {
        return Err("reading .rpm files needs rpm-tools; install it from bindaru first".into());
    }
    let q = text(output(
        RPM,
        &[
            "-qp",
            "--nosignature",
            "--qf",
            foreign::RPM_QUERY,
            "--",
            path,
        ],
        None,
    )?);
    let mut pkg = foreign::parse_rpm_query(&q);
    if pkg.name.is_empty() {
        return Err("this .rpm could not be read; is it damaged?".into());
    }
    let s = text(output(
        RPM,
        &["-qp", "--nosignature", "--scripts", "--", path],
        None,
    )?);
    let mut findings = scripts::scan_script("scriptlets", &s);
    let files = text(output(RPM, &["-qpl", "--nosignature", "--", path], None)?);
    foreign::add_file_list(&mut pkg, &files);
    findings.extend(scripts::scan_files(&files));
    Ok(Read { pkg, findings })
}

/// Repository packages with these exact names (`pacman -Si`; missing names are skipped).
pub fn repo_candidates(names: &[String]) -> Vec<Candidate> {
    let installed = text(output("/usr/bin/pacman", &["-Qq"], None).unwrap_or_default());
    names
        .iter()
        .filter(|n| is_valid_pkg_name(n))
        .flat_map(|n| {
            let o = text(output("/usr/bin/pacman", &["-Si", "--", n], None).unwrap_or_default());
            parse::parse_info(&o, false)
        })
        .map(|p| Candidate {
            installed: installed.lines().any(|l| l == p.name),
            url: p.url.clone().unwrap_or_default(),
            name: p.name,
            version: p.version,
            ..Candidate::default()
        })
        .collect()
}

pub fn aur_candidates(names: &[String]) -> Result<Vec<Candidate>, String> {
    let args: String = names
        .iter()
        .filter(|n| is_valid_pkg_name(n))
        .map(|n| format!("arg[]={n}"))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("https://aur.archlinux.org/rpc/v5/info?{args}");
    let body = text(output(
        "/usr/bin/curl",
        &["-fsS", "--max-time", "10", &url],
        None,
    )?);
    if body.is_empty() {
        return Err("could not reach the AUR".into());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    Ok(aur::parse_reply(&body)?
        .into_iter()
        .map(|a| Candidate {
            risky: aur::flags(&a, now)
                .iter()
                .any(|f| f.severity >= aur::Severity::Warn),
            url: a.url.clone().unwrap_or_default(),
            votes: a.num_votes,
            name: a.name,
            version: a.version,
            ..Candidate::default()
        })
        .collect())
}

/// Flathub search hits for the package's name (`POST /api/v2/search`).
pub fn flathub_candidates(query: &str) -> Result<Vec<Candidate>, String> {
    let body = serde_json::json!({ "query": query }).to_string();
    let reply = text(output(
        "/usr/bin/curl",
        &[
            "-fsS",
            "--max-time",
            "10",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "https://flathub.org/api/v2/search",
        ],
        Some(body.as_bytes()),
    )?);
    let v: serde_json::Value =
        serde_json::from_str(&reply).map_err(|_| "could not reach Flathub".to_string())?;
    Ok(v["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .take(10)
        .filter_map(|h| {
            Some(Candidate {
                name: h["app_id"].as_str()?.to_string(),
                verified: h["verification_verified"].as_bool().unwrap_or(false),
                ..Candidate::default()
            })
        })
        .collect())
}

/// Run a planned argv as the user, streaming its lines.
pub fn run_argv(argv: &[String], line: &mut dyn FnMut(&str)) -> Result<(), String> {
    let (prog, args) = argv.split_first().ok_or("nothing to run")?;
    let status = crate::sys::run_lines(Command::new(prog).args(args), line)
        .map_err(|e| format!("{prog}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "`{}` failed",
            argv.iter().take(4).cloned().collect::<Vec<_>>().join(" ")
        ))
    }
}

/// Names of the boxes that exist (`distrobox list --no-color`: `ID | NAME | STATUS | IMAGE`).
pub fn existing_boxes() -> Vec<String> {
    text(output("/usr/bin/distrobox", &["list", "--no-color"], None).unwrap_or_default())
        .lines()
        .skip(1)
        .filter_map(|l| l.split('|').nth(1).map(|n| n.trim().to_string()))
        .collect()
}

/// What can be updated in one of uQ's boxes (refreshes its package lists first).
pub fn box_updates(f: &boxes::Family) -> Vec<String> {
    let argv = boxes::check(f);
    let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
    let out = output("/usr/bin/distrobox", &args, None)
        .map(text)
        .unwrap_or_default();
    boxes::updates_from(f, &out)
}

/// oysterAV's verdict on one file (`oyst-cli scan --ndjson`, read by uQ's uq-handoff kit):
/// Ok(true) clean, Ok(false) threats found, Err when it can't give a verdict (not installed,
/// still busy after the contract's wait, the scan failed).
pub fn scan_file(path: &str) -> Result<bool, String> {
    use bindaru_core::uq_handoff::{self as h, ScanAnswer};
    if !std::path::Path::new(h::OYST_CLI).exists() {
        return Err(h::OYST_MISSING.into());
    }
    for _ in 0..h::OYST_BUSY_TRIES {
        let o = Command::new(h::OYST_CLI)
            .args(["scan", "--ndjson", "--", path])
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("oyst-cli: {e}"))?;
        let out = String::from_utf8_lossy(&o.stdout);
        let err = String::from_utf8_lossy(&o.stderr);
        match h::read_scan(o.status.code(), &out, &err) {
            ScanAnswer::Clean => return Ok(true),
            ScanAnswer::Threats(_) => return Ok(false),
            ScanAnswer::Failed(why) => return Err(why),
            ScanAnswer::Busy => std::thread::sleep(h::OYST_BUSY_DELAY),
        }
    }
    Err("oysterAV stayed busy with another scan".into())
}
