//! The QML-facing `Backend`: runs `bindaru` (the CLI next to this binary, else on PATH) on worker
//! threads and answers by signals, the way uQ's `ctx.command` does. The window holds no logic of
//! its own about packages: everything it knows comes from the CLI's JSON.

use std::io::{BufRead, BufReader};
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cxx_qt::Threading;
use cxx_qt_lib::QString;

use crate::theme;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, theme_json)]
        #[qproperty(QString, start_query)]
        #[qproperty(QString, start_remove)]
        #[qproperty(QString, start_open)]
        type Backend = super::BackendRust;

        /// Run `bindaru <args>` (a JSON array of strings); `done` follows with its output.
        #[qinvokable]
        fn run(self: Pin<&mut Backend>, id: &QString, args: &QString);
        /// Like `run`, with a `line` signal for each line of output as it arrives.
        #[qinvokable]
        fn stream(self: Pin<&mut Backend>, id: &QString, args: &QString);

        /// Open bindleUP's window (`bindleup --gui`), where system upgrades are done.
        #[qinvokable]
        fn open_bindleup(self: Pin<&mut Backend>);

        #[qsignal]
        fn done(self: Pin<&mut Backend>, id: QString, code: i32, out: QString, err: QString);
        #[qsignal]
        fn line(self: Pin<&mut Backend>, id: QString, text: QString);
    }

    impl cxx_qt::Threading for Backend {}
    impl cxx_qt::Initialize for Backend {}
}

use qobject::Backend;

#[derive(Default)]
pub struct BackendRust {
    theme_json: QString,
    start_query: QString,
    start_remove: QString,
    start_open: QString,
}

impl cxx_qt::Initialize for Backend {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut()
            .set_start_query(QString::from(&start_query(std::env::args().skip(1))));
        self.as_mut()
            .set_start_remove(QString::from(&start_remove(std::env::args().skip(1))));
        self.as_mut()
            .set_start_open(QString::from(&start_open(std::env::args().skip(1))));
        let path = theme::tokens_path();
        self.as_mut()
            .set_theme_json(QString::from(&theme::load(path.as_deref()).to_string()));
        let qt = self.qt_thread();
        theme::watch(path, move |tokens| {
            qt.queue(move |b| b.set_theme_json(QString::from(&tokens)))
                .is_ok()
        });
    }
}

/// What the window opens with: `bindaru-gui --search <text>` or `bindaru-gui <text>` searches for it
/// at start (for "Open in bindaru" links from other apps); no argument means no search.
pub fn start_query(args: impl Iterator<Item = String>) -> String {
    let rest: Vec<String> = args.collect();
    let words = match rest.first().map(String::as_str) {
        Some("--search") => &rest[1..],
        Some(w) if !w.starts_with('-') => &rest[..],
        _ => &[],
    };
    words.join(" ").trim().chars().take(64).collect()
}

/// `bindaru-gui --remove NAME`: open at that installed package and ask to remove it (uQ's app
/// menu sends its "Uninstall…" here). Empty when there is no such argument or NAME isn't a name
/// pacman allows.
pub fn start_remove(args: impl Iterator<Item = String>) -> String {
    let rest: Vec<String> = args.collect();
    let name = match rest.as_slice() {
        [flag, name, ..] if flag == "--remove" => name.as_str(),
        _ => return String::new(),
    };
    if valid_package(name) {
        name.to_string()
    } else {
        String::new()
    }
}

/// `bindaru-gui --open FILE`: open the "Apps from other distros" page on a .deb or .rpm (uQportal's
/// right-click "Install…" and the file handler send it here). Empty unless FILE is an absolute
/// path ending in .deb or .rpm, without control characters.
pub fn start_open(args: impl Iterator<Item = String>) -> String {
    let rest: Vec<String> = args.collect();
    match rest.as_slice() {
        [flag, path, ..] if flag == "--open" && valid_open_path(path) => path.clone(),
        _ => String::new(),
    }
}

pub fn valid_open_path(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    p.starts_with('/')
        && p.len() <= 4096
        && !p.chars().any(char::is_control)
        && (lower.ends_with(".deb") || lower.ends_with(".rpm"))
}

/// A package name as pacman allows it: letters, digits and `@._+-`, not starting with `-` or `.`.
pub fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with(['-', '.'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._+-".contains(c))
}

/// The CLI: `bindaru` beside this executable, else the one on PATH.
fn cli() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("bindaru")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| "bindaru".into())
}

/// Only an array of strings is accepted as arguments; anything else runs nothing.
fn parse_args(json: &str) -> Option<Vec<String>> {
    serde_json::from_str::<Vec<String>>(json).ok()
}

/// A line the window only shows as "the last thing printed" (an `output` step event, or raw
/// text): when many arrive at once, only the newest of them needs to reach the window.
fn droppable(line: &str) -> bool {
    match serde_json::from_str::<serde_json::Value>(line) {
        Ok(v) => v["event"] == "step" && v["state"] == "output",
        Err(_) => true,
    }
}

/// How often output lines reach the window during a flood (a compiler can print thousands a
/// second, and each one queued would keep the window from drawing).
const OUTPUT_EVERY: Duration = Duration::from_millis(80);

/// Read `stdout` line by line and hand each to `emit`, as it arrives. Every event that changes
/// state (a step starting or ending, a failure) goes at once and in order; runs of output lines
/// are thinned to the newest one every `OUTPUT_EVERY`, and the newest always gets there. Stops
/// when `emit` says the window is gone.
fn forward_lines(
    stdout: impl std::io::Read + Send + 'static,
    mut emit: impl FnMut(String) -> bool,
) {
    let (tx, rx) = mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        for l in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    let mut pending: Option<String> = None;
    let mut last = Instant::now() - OUTPUT_EVERY;
    loop {
        match rx.recv_timeout(OUTPUT_EVERY) {
            Ok(l) if droppable(&l) => {
                pending = Some(l);
                if last.elapsed() >= OUTPUT_EVERY {
                    last = Instant::now();
                    if !emit(pending.take().expect("set")) {
                        break;
                    }
                }
            }
            Ok(l) => {
                if let Some(p) = pending.take()
                    && !emit(p)
                {
                    break;
                }
                last = Instant::now();
                if !emit(l) {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(p) = pending.take() {
                    last = Instant::now();
                    if !emit(p) {
                        break;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(p) = pending.take() {
                    emit(p);
                }
                break;
            }
        }
    }
    drop(rx);
    let _ = reader.join();
}

impl Backend {
    fn open_bindleup(self: Pin<&mut Self>) {
        // A fixed command, so the page can't be made to start anything else. Reaped on a thread.
        // `--detach`: its own session, and bindleup in a terminal where the window can't start.
        if let Ok(mut child) = Command::new("bindleup")
            .args(["--gui", "--detach"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }

    fn spawn(self: Pin<&mut Self>, id: &QString, args: &QString, streaming: bool) {
        let id = id.to_string();
        let qt = self.qt_thread();
        let Some(args) = parse_args(&args.to_string()) else {
            let _ = qt.queue(move |mut b| {
                b.as_mut().done(
                    QString::from(&id),
                    2,
                    QString::from(""),
                    QString::from("bad arguments"),
                )
            });
            return;
        };
        std::thread::spawn(move || {
            let child = Command::new(cli())
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn();
            let (code, out, err) = match child {
                Err(e) => (127, String::new(), format!("bindaru: {e}")),
                Ok(mut child) => {
                    let stderr = child.stderr.take().expect("piped");
                    let err_thread = std::thread::spawn(move || {
                        std::io::read_to_string(stderr).unwrap_or_default()
                    });
                    let stdout = child.stdout.take().expect("piped");
                    let mut out = String::new();
                    if streaming {
                        let emit = |l: String| {
                            let id = id.clone();
                            qt.queue(move |mut b| {
                                b.as_mut().line(QString::from(&id), QString::from(&l))
                            })
                            .is_ok()
                        };
                        forward_lines(stdout, emit);
                    } else {
                        for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                            out.push_str(&l);
                            out.push('\n');
                        }
                    }
                    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
                    (code, out, err_thread.join().unwrap_or_default())
                }
            };
            let _ = qt.queue(move |mut b| {
                b.as_mut().done(
                    QString::from(&id),
                    code,
                    QString::from(&out),
                    QString::from(&err),
                )
            });
        });
    }

    fn run(self: Pin<&mut Self>, id: &QString, args: &QString) {
        self.spawn(id, args, false);
    }

    fn stream(self: Pin<&mut Self>, id: &QString, args: &QString) {
        self.spawn(id, args, true);
    }
}

#[cfg(test)]
mod tests {
    use super::{forward_lines, parse_args};

    #[test]
    fn a_flood_of_output_is_thinned_but_every_state_change_arrives_in_order() {
        let mut text =
            String::from("{\"event\":\"step\",\"id\":\"build-x\",\"state\":\"start\"}\n");
        for i in 0..5000 {
            text.push_str(&format!("compiling unit {i}\n"));
        }
        text.push_str(
            "{\"event\":\"step\",\"id\":\"build-x\",\"state\":\"output\",\"detail\":\"last\"}\n",
        );
        text.push_str("{\"event\":\"step\",\"id\":\"build-x\",\"state\":\"done\"}\n");
        let mut got = Vec::new();
        forward_lines(std::io::Cursor::new(text.into_bytes()), |l| {
            got.push(l);
            true
        });
        assert!(got.len() < 100, "{} lines reached the window", got.len());
        assert!(got[0].contains("\"start\""));
        assert!(
            got[got.len() - 2].contains("\"last\""),
            "the newest output line gets there"
        );
        assert!(got[got.len() - 1].contains("\"done\""));
    }

    #[test]
    fn only_string_arrays_are_arguments() {
        assert_eq!(
            parse_args(r#"["search","--json","htop"]"#),
            Some(vec!["search".into(), "--json".into(), "htop".into()])
        );
        for bad in ["", "{}", "[1]", r#""search""#, r#"[["a"]]"#] {
            assert_eq!(parse_args(bad), None, "{bad}");
        }
    }
}

#[cfg(test)]
mod start_query_tests {
    use super::start_query;
    fn q(a: &[&str]) -> String {
        start_query(a.iter().map(|s| s.to_string()))
    }
    #[test]
    fn the_start_query_comes_from_search_or_a_plain_word() {
        assert_eq!(q(&[]), "");
        assert_eq!(q(&["--search", "htop"]), "htop");
        assert_eq!(q(&["btop", "git"]), "btop git");
        assert_eq!(q(&["--platform", "offscreen"]), "");
        assert_eq!(q(&["--search"]), "");
        assert_eq!(q(&[&"x".repeat(200)]).len(), 64);
        assert_eq!(q(&["--remove", "gimp"]), "");
    }

    #[test]
    fn open_takes_one_absolute_deb_or_rpm() {
        let r = |a: &[&str]| super::start_open(a.iter().map(|s| s.to_string()));
        assert_eq!(
            r(&["--open", "/home/me/zoom_amd64.deb"]),
            "/home/me/zoom_amd64.deb"
        );
        assert_eq!(r(&["--open", "/x/A.RPM"]), "/x/A.RPM");
        assert_eq!(r(&["--open", "relative.deb"]), "");
        assert_eq!(r(&["--open", "/x/a.AppImage"]), "");
        assert_eq!(r(&["--open", "/x/a\n.deb"]), "");
        assert_eq!(r(&["/x/a.deb"]), "");
    }

    #[test]
    fn remove_takes_one_valid_package_name() {
        let r = |a: &[&str]| super::start_remove(a.iter().map(|s| s.to_string()));
        assert_eq!(r(&["--remove", "gimp"]), "gimp");
        assert_eq!(r(&["--remove", "lib32-gtk+"]), "lib32-gtk+");
        assert_eq!(r(&["--remove"]), "");
        assert_eq!(r(&["--remove", "-Rns"]), "");
        assert_eq!(r(&["--remove", "a b"]), "");
        assert_eq!(r(&["--remove", "../x"]), "");
        assert_eq!(r(&["gimp"]), "");
    }
}
