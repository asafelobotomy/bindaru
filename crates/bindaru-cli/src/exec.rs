//! Runs a plan: user steps here, root steps through the helper session. AUR installs stop at
//! the review step unless `ack` is the hash of exactly the recipe that was reviewed.
use bindaru_core::failure;
use bindaru_core::plan::{Plan, Step, Who};
use bindaru_core::protocol::{BUILD_CACHE, Event, Request, VERSION};
use bindaru_core::review;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

pub const REVIEW_REQUIRED: u8 = 3;

pub struct Opts {
    pub ndjson: bool,
    pub ack: Option<String>,
}

pub enum Failure {
    Msg(String),
    ReviewRequired,
}

impl From<String> for Failure {
    fn from(s: String) -> Self {
        Failure::Msg(s)
    }
}

struct Helper {
    child: Child,
    /// `None` once closed. The helper runs as root, so we can't signal it: closing its stdin
    /// is what ends it, and must happen before we wait for it.
    stdin: Option<ChildStdin>,
    out: BufReader<std::process::ChildStdout>,
}

impl Helper {
    fn start() -> Result<Helper, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut child = Command::new("/usr/bin/pkexec")
            .arg(exe)
            .arg("helper")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("pkexec: {e}"))?;
        let stdin = child.stdin.take().expect("piped");
        let out = BufReader::new(child.stdout.take().expect("piped"));
        let mut h = Helper {
            child,
            stdin: Some(stdin),
            out,
        };
        h.request(
            &Request::Hello {
                version: VERSION.into(),
            },
            &mut |_| {},
        )?;
        Ok(h)
    }

    fn request(&mut self, req: &Request, on_out: &mut dyn FnMut(&str)) -> Result<(), String> {
        let stdin = self.stdin.as_mut().ok_or("the helper is closed")?;
        writeln!(stdin, "{}", serde_json::to_string(req).expect("serializes"))
            .map_err(|e| e.to_string())?;
        let mut line = String::new();
        loop {
            line.clear();
            if self.out.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                return Err("the helper stopped (was the password dialog cancelled?)".into());
            }
            match serde_json::from_str::<Event>(&line).map_err(|e| format!("helper: {e}"))? {
                Event::Hello { version } if version != VERSION => {
                    return Err(format!("helper is {version}, expected {VERSION}"));
                }
                Event::Hello { .. } => return Ok(()),
                Event::Output { line } => on_out(&line),
                Event::Done { ok: true, .. } => return Ok(()),
                Event::Done { code, .. } => {
                    return Err(match code {
                        Some(c) => format!("pacman exited with code {c}"),
                        None => "pacman was stopped by a signal".into(),
                    });
                }
                Event::Error { message } => return Err(message),
            }
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // EOF on stdin ends the helper's request loop. Killing it would fail (it is root's),
        // and waiting with stdin still open would wait forever.
        drop(self.stdin.take());
        let _ = self.child.wait();
    }
}

fn cache_dir(pkg: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("no HOME")?;
    Ok(Path::new(&home).join(BUILD_CACHE).join(pkg))
}

fn pkg_of<'a>(step: &'a Step, prefix: &str) -> &'a str {
    step.id.strip_prefix(prefix).unwrap_or("")
}

/// Hash of everything the user must have read: the PKGBUILD and any `*.install` script.
pub fn recipe_hash(dir: &Path) -> Result<(String, String, String), String> {
    let mut text =
        std::fs::read_to_string(dir.join("PKGBUILD")).map_err(|e| format!("PKGBUILD: {e}"))?;
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".install"))
        .collect();
    files.sort_by_key(|e| e.file_name());
    for f in files {
        text.push_str(&format!(
            "\n# --- {} ---\n",
            f.file_name().to_string_lossy()
        ));
        text.push_str(&std::fs::read_to_string(f.path()).map_err(|e| e.to_string())?);
    }
    let hash = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((hash, text.clone(), text))
}

/// Download an AUR recipe fresh into the build cache; returns its folder. The AUR drops
/// connections when it is busy, so it gets a second try, then Arch's GitHub copy of the AUR (one
/// branch per package, the same commits): the same order Bindle downloads recipes in. Whatever
/// arrives is what the review shows.
pub fn fetch(pkg: &str) -> Result<PathBuf, String> {
    let dir = cache_dir(pkg)?;
    std::fs::create_dir_all(dir.parent().expect("has parent")).map_err(|e| e.to_string())?;
    let sources = bindaru_core::aur::clone_sources(pkg);
    for (i, src) in sources.iter().enumerate() {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_secs(3 * i as u64));
        }
        let _ = std::fs::remove_dir_all(&dir);
        let st = Command::new("/usr/bin/git")
            .args(["clone", "--quiet", "--depth", "1"])
            .args(src)
            .arg(&dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("git: {e}"))?;
        if st.success() {
            return Ok(dir);
        }
    }
    Err(format!(
        "could not download {pkg} from the AUR or its GitHub copy; check the network and try again"
    ))
}

fn say(o: &Opts, step: &Step, state: &str, detail: &str) {
    if o.ndjson {
        println!(
            "{}",
            serde_json::json!({"event": "step", "id": step.id, "title": step.title, "state": state, "detail": detail})
        );
    } else if state == "start" {
        println!("==> {}", step.title);
    } else if state == "output" {
        println!("    {detail}");
    }
}

fn confirm_on_tty(r: &review::Review, hash: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    for f in &r.findings {
        eprintln!(
            "{:?} line {}: {}\n    {}",
            f.severity, f.line, f.text, f.snippet
        );
    }
    eprint!(
        "Review {} (recipe {}). Type the package name to install it: ",
        r.package,
        &hash[..12]
    );
    let mut a = String::new();
    std::io::stdin().read_line(&mut a).is_ok() && a.trim() == r.package
}

/// Say why nothing ran, as the `failed` event a page turns into its message.
pub fn refuse(o: &Opts, why: &failure::Explained) -> Failure {
    if o.ndjson {
        println!(
            "{}",
            serde_json::json!({"event": "failed", "message": why.message, "needs_upgrade": why.needs_upgrade})
        );
    }
    Failure::Msg(why.message.clone())
}

pub fn run(plan: &Plan, o: &Opts) -> Result<(), Failure> {
    if let Some(why) = crate::checks::refusal(plan) {
        return Err(refuse(o, &why));
    }
    let mut helper: Option<Helper> = None;
    for step in &plan.steps {
        say(o, step, "start", "");
        let mut out = |l: &str| say(o, step, "output", l);
        match (step.id.split('-').next().unwrap_or(""), step.who) {
            ("fetch", _) => {
                fetch(pkg_of(step, "fetch-"))?;
            }
            ("review", _) => {
                let pkg = pkg_of(step, "review-");
                let (hash, text, _) = recipe_hash(&cache_dir(pkg)?)?;
                let r = review::review(pkg, &text, None);
                if o.ack.as_deref() != Some(hash.as_str()) && !confirm_on_tty(&r, &hash) {
                    if o.ndjson {
                        println!(
                            "{}",
                            serde_json::json!({"event": "review-required", "hash": hash, "review": r})
                        );
                    } else {
                        eprintln!(
                            "bindaru: review required for {pkg}; run `bindaru review --aur {pkg}`, read it, then rerun with --ack {hash}"
                        );
                    }
                    return Err(Failure::ReviewRequired);
                }
            }
            ("deps", _) => {
                let pkg = pkg_of(step, "deps-");
                let names = crate::sys::missing_build_needs(pkg, &cache_dir(pkg)?)?;
                if !names.is_empty() {
                    out(&format!("needs {}", names.join(", ")));
                    send(&mut helper, &Request::InstallDeps { names }, o, &mut out)?;
                }
            }
            ("build", _) => {
                if std::env::var("USER").as_deref() == Ok("root") {
                    return Err("refusing to build as root".to_string().into());
                }
                let dir = cache_dir(pkg_of(step, "build-"))?;
                let mut make = Command::new("/usr/bin/makepkg");
                make.arg("--noconfirm").current_dir(&dir);
                if let Some(flags) = crate::sys::parallel_make() {
                    make.env("MAKEFLAGS", flags);
                }
                // makepkg's lines (stdout and stderr) are passed on as they come (output events
                // for the window) and the last ones kept to say why a build failed.
                let mut tail: std::collections::VecDeque<String> = Default::default();
                let st = crate::sys::run_lines(&mut make, &mut |l: &str| {
                    if tail.len() == 40 {
                        tail.pop_front();
                    }
                    tail.push_back(l.to_string());
                    if o.ndjson { out(l) } else { eprintln!("{l}") }
                })
                .map_err(|e| format!("makepkg: {e}"))?;
                if !st.success() {
                    let pkg = pkg_of(step, "build-");
                    let why = failure::explain_build(pkg, &Vec::from(tail));
                    if o.ndjson {
                        println!(
                            "{}",
                            serde_json::json!({"event": "failed", "message": why, "needs_upgrade": false})
                        );
                    }
                    return Err(why.into());
                }
            }
            ("install", Who::Root) if step.id.starts_with("install-") => {
                let pkg = pkg_of(step, "install-");
                let dir = cache_dir(pkg)?;
                let paths: Vec<String> = std::fs::read_dir(&dir)
                    .map_err(|e| e.to_string())?
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| bindaru_core::aur::is_built_package(n, pkg))
                    })
                    .map(|p| p.display().to_string())
                    .collect();
                send(&mut helper, &Request::InstallFiles { paths }, o, &mut out)?;
            }
            (_, Who::Root) => {
                let req = step
                    .request
                    .clone()
                    .ok_or_else(|| format!("step {} has no request", step.id))?;
                if let Err(e) = send(&mut helper, &req, o, &mut out) {
                    return Err(undo_added_repo(plan, step, &mut helper, o, e).into());
                }
            }
            _ => return Err(format!("unknown step {}", step.id).into()),
        }
        say(o, step, "done", "");
    }
    Ok(())
}

/// A repository that was just added but can't be read would make every later refresh fail
/// (bindleUP's too): when the refresh after adding it fails, take it out again and say so.
fn undo_added_repo(
    plan: &Plan,
    step: &Step,
    helper: &mut Option<Helper>,
    o: &Opts,
    why: String,
) -> String {
    let added = plan.steps.iter().find_map(|s| match &s.request {
        Some(Request::AddRepo { name, .. }) => Some(name.clone()),
        _ => None,
    });
    let Some(name) = added.filter(|_| step.id == "repo-sync") else {
        return why;
    };
    let undo = Request::RemoveRepo { name: name.clone() };
    let msg = match send(helper, &undo, o, &mut |_| {}) {
        Ok(()) => format!("{why} {name} was not added, so nothing else is affected."),
        Err(e) => format!(
            "{why} {name} could not be taken out again ({e}): remove it on the Repositories page."
        ),
    };
    if o.ndjson {
        println!(
            "{}",
            serde_json::json!({"event": "failed", "message": msg, "needs_upgrade": false})
        );
    }
    msg
}

/// Send one request to the helper. When pacman fails, its output is turned into a plain reason
/// (pacman's own last line, "Errors occurred, no packages were upgraded.", says nothing).
fn send(
    h: &mut Option<Helper>,
    req: &Request,
    o: &Opts,
    out: &mut dyn FnMut(&str),
) -> Result<(), String> {
    if h.is_none() {
        *h = Some(Helper::start()?);
    }
    let mut lines: Vec<String> = Vec::new();
    let result = h.as_mut().expect("started").request(req, &mut |l| {
        lines.push(l.to_string());
        out(l)
    });
    result.map_err(|e| match failure::explain(&lines).map(crate::checks::worded) {
        Some(x) => {
            if o.ndjson {
                println!(
                    "{}",
                    serde_json::json!({"event": "failed", "message": x.message, "needs_upgrade": x.needs_upgrade})
                );
            }
            x.message
        }
        None => e,
    })
}
