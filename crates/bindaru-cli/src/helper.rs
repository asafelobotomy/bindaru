//! `bindaru helper`: runs as root under pkexec. Reads one JSON request per line on stdin and
//! answers with JSON events on stdout. Every request is validated by `bindaru_core::protocol`;
//! package files are copied into a root-owned directory before `pacman -U` sees them.
use bindaru_core::protocol::{self, Event, Request};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const STAGE: &str = "/var/lib/bindaru/stage";

/// Runs a command and reports its output lines; abstracted so tests need no root or pacman.
pub trait Runner {
    /// `input`: what to type into the command's questions (empty: it gets none to read).
    fn run(
        &mut self,
        argv: &[String],
        input: &str,
        out: &mut dyn FnMut(String),
    ) -> Result<Option<i32>, String>;
}

pub struct Real;

impl Runner for Real {
    fn run(
        &mut self,
        argv: &[String],
        input: &str,
        out: &mut dyn FnMut(String),
    ) -> Result<Option<i32>, String> {
        // pacman's stderr is merged into stdout through the shell-less `2>&1` equivalent below.
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .env_clear()
            .env("LC_ALL", "C")
            .env("PATH", "/usr/bin")
            .stdin(if input.is_empty() {
                Stdio::null()
            } else {
                Stdio::piped()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", argv[0]))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
        let stderr = child.stderr.take().expect("piped");
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let tx2 = tx.clone();
        let t = std::thread::spawn(move || {
            std::io::BufReader::new(stderr)
                .lines()
                .map_while(Result::ok)
                .for_each(|l| {
                    let _ = tx2.send(l);
                })
        });
        let stdout = child.stdout.take().expect("piped");
        let t2 = std::thread::spawn(move || {
            std::io::BufReader::new(stdout)
                .lines()
                .map_while(Result::ok)
                .for_each(|l| {
                    let _ = tx.send(l);
                })
        });
        for l in rx {
            out(l);
        }
        let _ = (t.join(), t2.join());
        Ok(child.wait().map_err(|e| e.to_string())?.code())
    }
}

fn send(w: &mut impl Write, e: &Event) {
    let _ = writeln!(w, "{}", serde_json::to_string(e).expect("serializes"));
    let _ = w.flush();
}

/// Copy the user's package files to a root-owned directory and return the copies.
fn stage(files: &[PathBuf], stage_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let _ = std::fs::remove_dir_all(stage_dir);
    std::fs::create_dir_all(stage_dir).map_err(|e| format!("{}: {e}", stage_dir.display()))?;
    let mut out = Vec::new();
    for f in files {
        let meta = std::fs::symlink_metadata(f).map_err(|e| format!("{}: {e}", f.display()))?;
        if !meta.is_file() {
            return Err(format!("{} is not a regular file", f.display()));
        }
        let dest = stage_dir.join(f.file_name().expect("checked"));
        std::fs::copy(f, &dest).map_err(|e| format!("{}: {e}", f.display()))?;
        out.push(dest);
    }
    Ok(out)
}

const CONF: &str = "/etc/pacman.conf";

/// Apply a repository edit to the two files. Each file is replaced atomically (write a temp file
/// beside it, then rename) after the old pacman.conf is kept as `pacman.conf.bindaru.bak`.
pub fn edit_repos(req: &Request, conf_path: &Path, dropin_path: &Path) -> Result<(), String> {
    use bindaru_core::repos::{self, NewRepo};
    let conf =
        std::fs::read_to_string(conf_path).map_err(|e| format!("{}: {e}", conf_path.display()))?;
    let dropin = std::fs::read_to_string(dropin_path).unwrap_or_default();
    let existing = repos::list(&conf, &dropin);
    let mut managed = repos::parse_dropin(&dropin);
    let mut new_conf = None;
    match req {
        Request::AddRepo { name, server } => {
            let r = NewRepo {
                name: name.clone(),
                server: server.clone(),
            };
            repos::check_new(&r, &existing)?;
            managed.push(r);
            new_conf = repos::with_include(&conf);
        }
        Request::RemoveRepo { name } => {
            let before = managed.len();
            managed.retain(|r| &r.name != name);
            if managed.len() == before {
                return Err(format!("{name} isn't a repository bindaru added"));
            }
            // The Include line can be gone (pacman.conf restored from an older copy, by
            // `bindle undo` for one): the repositories that stay need it back.
            if !managed.is_empty() {
                new_conf = repos::with_include(&conf);
            }
        }
        Request::SetOfficialRepo { name, enabled } => {
            new_conf = repos::set_official(&conf, name, *enabled)?
        }
        _ => return Err("not a repository request".into()),
    }
    if !matches!(req, Request::SetOfficialRepo { .. }) {
        write_atomic(dropin_path, &repos::render_dropin(&managed))?;
    }
    if let Some(c) = new_conf {
        // Only the system's own file: its Include lines name real paths, a test's don't.
        if conf_path == Path::new(CONF) {
            check(&c, conf_path)?;
        }
        let bak = conf_path.with_extension("conf.bindaru.bak");
        std::fs::copy(conf_path, &bak).map_err(|e| format!("{}: {e}", bak.display()))?;
        write_atomic(conf_path, &c)?;
    }
    Ok(())
}

/// Refuse an edited pacman.conf that pacman can't read, before it replaces the real one (as
/// Bindle's helper does for its own edits). Without `pacman-conf` there is nothing to ask.
fn check(text: &str, conf_path: &Path) -> Result<(), String> {
    let tmp = conf_path.with_extension("conf.bindaru.check");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let out = Command::new("/usr/bin/pacman-conf")
        .arg("--config")
        .arg(&tmp)
        .arg("--repo-list")
        .output();
    let _ = std::fs::remove_file(&tmp);
    match out {
        Ok(o) if !o.status.success() => Err(format!(
            "the edited pacman.conf does not parse; left unchanged: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        _ => Ok(()),
    }
}

/// Replace `path` with `text` so a crash or power cut leaves the old file or the new one, never
/// an empty one (uQ's uq-fs: temp file, sync, rename, folder sync; the file keeps its permissions).
fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    crate::uq_fs::write_atomic(path, text.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Handle one request. `uid` is the invoking user (pkexec sets `PKEXEC_UID`).
pub fn handle(
    req: &Request,
    uid: Option<u32>,
    passwd: &str,
    stage_dir: &Path,
    runner: &mut dyn Runner,
    w: &mut impl Write,
) {
    if let Request::Hello { .. } = req {
        // The handshake answers with one event and no `done`, so the stream stays in step.
        send(
            w,
            &Event::Hello {
                version: protocol::VERSION.into(),
            },
        );
        return;
    }
    let result: Result<Option<i32>, String> = (|| {
        if let Request::TrustKey { fingerprint } = req {
            bindaru_core::repos::check_fingerprint(fingerprint)?;
            for flag in ["--recv-keys", "--lsign-key"] {
                let argv: Vec<String> = ["/usr/bin/pacman-key", flag, fingerprint]
                    .map(String::from)
                    .to_vec();
                match runner.run(&argv, "", &mut |line| send(w, &Event::Output { line }))? {
                    Some(0) => {}
                    code => return Ok(code),
                }
            }
            return Ok(Some(0));
        }
        if matches!(
            req,
            Request::AddRepo { .. } | Request::RemoveRepo { .. } | Request::SetOfficialRepo { .. }
        ) {
            edit_repos(
                req,
                Path::new(CONF),
                Path::new(bindaru_core::repos::DROPIN_PATH),
            )?;
            return Ok(Some(0));
        }
        let staged = match req {
            Request::InstallFiles { paths } => {
                let home = uid
                    .and_then(|u| protocol::passwd_home(passwd, u))
                    .ok_or("cannot tell whose files these are")?;
                stage(&protocol::check_files(paths, &home)?, stage_dir)?
            }
            _ => vec![],
        };
        let argv = protocol::argv(req, &staged)?;
        // The root side checks held packages itself: a request can't have pacman's question
        // answered for one whose name wasn't typed.
        if let Request::Remove { names, typed } = req {
            let mut conf = String::new();
            let ask: Vec<String> = ["/usr/bin/pacman-conf", "HoldPkg"]
                .map(String::from)
                .to_vec();
            runner.run(&ask, "", &mut |line| conf.push_str(&(line + "\n")))?;
            let held = bindaru_core::keep::held(&conf, names);
            if let Some(why) = bindaru_core::keep::needs_typing(&held, typed) {
                return Err(why);
            }
        }
        runner.run(&argv, protocol::answers(req), &mut |line| {
            send(w, &Event::Output { line })
        })
    })();
    match result {
        Ok(code) => send(
            w,
            &Event::Done {
                ok: code == Some(0),
                code,
            },
        ),
        Err(message) => send(w, &Event::Error { message }),
    }
}

/// Bindle's root helper holds this lock while an apply, an undo or a bindleUP run changes the
/// system (`bindle-run`'s `LOCK`). bindaru's helper takes it for as long as it runs, so the two
/// never change packages at the same time, whichever started first.
const FAMILY_LOCK: &str = "/var/lib/bindle/lock";
const FAMILY_BUSY: &str =
    "Bindle or bindleUP is changing the system right now. Try again when it has finished.";

/// The lock, held until the returned file closes. `Ok(None)`: no Bindle on this system (nothing
/// to wait for). `Err`: Bindle's helper holds it.
pub fn family_lock(path: &Path) -> Result<Option<std::fs::File>, String> {
    let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) else {
        return Ok(None);
    };
    match file.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => Err(FAMILY_BUSY.into()),
        _ => Ok(Some(file)),
    }
}

pub fn main() -> Result<(), String> {
    let lock = family_lock(Path::new(FAMILY_LOCK));
    let uid = std::env::var("PKEXEC_UID")
        .ok()
        .and_then(|u| u.parse().ok());
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if let Err(message) = &lock {
            let message = message.clone();
            send(&mut out, &Event::Error { message });
            continue;
        }
        match serde_json::from_str::<Request>(&line) {
            Ok(req) => handle(&req, uid, &passwd, Path::new(STAGE), &mut Real, &mut out),
            Err(e) => send(
                &mut out,
                &Event::Error {
                    message: format!("bad request: {e}"),
                },
            ),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
