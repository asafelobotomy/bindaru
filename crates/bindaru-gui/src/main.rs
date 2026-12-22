//! bindaru's window: sidebar, header with search, package view and inspector (Qt Quick). On uQ it
//! takes its colours from uQ's theme tokens; elsewhere it follows the desktop palette.
//!
//! Exit codes: 0 normal, 4 no window could be created.

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQuickStyle, QString, QUrl};

mod app;
mod backend;
mod theme;
#[allow(dead_code)] // vendored whole; this app uses part of it
#[rustfmt::skip]
mod uq_theme;

const HELP: &str = "Usage: bindaru-gui [--search] [TEXT]

bindaru's window: browse, install and remove packages.

  [--search] TEXT  open with a search for TEXT
  --remove NAME    open at the installed package NAME and ask to remove it
  --open FILE      open a .deb or .rpm: the same app for Arch, or run it in a container
  -V, --version    print the version
  -h, --help       print this help
";

/// `--version` and `--help` answer on the terminal, before anything needs a display.
fn answer_version_or_help() {
    for a in std::env::args_os().skip(1) {
        match a.to_str() {
            Some("--version" | "-V") => println!("bindaru-gui {}", env!("CARGO_PKG_VERSION")),
            Some("--help" | "-h") => print!("{HELP}"),
            _ => continue,
        }
        std::process::exit(0);
    }
}

fn main() {
    bindaru_core::uq_diag::install_panic_hook("bindaru-gui");
    answer_version_or_help();
    let mut app = QGuiApplication::new();
    // The "Basic" Qt Quick Controls style draws from the palette, which Theme overrides per item.
    // Set after the application exists: KDE's platform theme sets its own style (Breeze) as Qt
    // starts and would replace this one.
    QQuickStyle::set_style(&QString::from("Basic"));
    app::ffi::bindaru_describe_application(env!("CARGO_PKG_VERSION"));
    // A second start brings the open window forward instead of opening another (two windows could
    // start two pacman transactions at once).
    if app::ffi::bindaru_forward_to_running() {
        return;
    }
    // Qt 6.4 doesn't search qrc:/qt/qml on its own (6.5 does); the app's module lives there.
    // SAFETY: no other thread exists yet.
    unsafe { std::env::set_var("QML_IMPORT_PATH", ":/qt/qml") };
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/org/bindaru/app/qml/Main.qml"));
    }
    if !app::ffi::bindaru_has_window() {
        eprintln!(
            "bindaru-gui: [BINDARU-001] the window couldn't be created (is Qt Quick installed?)"
        );
        std::process::exit(4);
    }
    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
