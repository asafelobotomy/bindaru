use super::*;

#[test]
fn plans_an_ubuntu_install() {
    assert_eq!(family(Kind::Deb).box_name, "uq-ubuntu");
    assert_eq!(family(Kind::Rpm).box_name, "uq-fedora");
    let c = create(&UBUNTU).join(" ");
    assert_eq!(
        c,
        "distrobox create --yes --no-entry --name uq-ubuntu --image docker.io/library/ubuntu:24.04"
    );
    let i = install(&UBUNTU, "/home/me/Downloads/chrome.deb").join(" ");
    assert_eq!(
        i,
        "distrobox enter -n uq-ubuntu -- sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y \
/run/host/home/me/Downloads/chrome.deb"
    );
    let e = export("uq-ubuntu", "google-chrome", false).join(" ");
    assert_eq!(
        e,
        "distrobox enter -n uq-ubuntu -- distrobox-export --app google-chrome --export-label none"
    );
    assert!(export("uq-ubuntu", "x", true).ends_with(&["--delete".to_string()]));
    assert_eq!(
        exported_file("uq-ubuntu", "google-chrome"),
        "uq-ubuntu-google-chrome.desktop"
    );
}

#[test]
fn removes_with_end_of_options() {
    let r = remove(&FEDORA, "zoom");
    assert_eq!(&r[r.len() - 2..], ["--", "zoom"]);
    assert_eq!(
        remove_box("uq-fedora").join(" "),
        "distrobox rm --force uq-fedora"
    );
    assert_eq!(
        upgrade(&["uq-ubuntu".into()]).join(" "),
        "distrobox upgrade uq-ubuntu"
    );
}

#[test]
fn finds_the_box_in_an_exec_line() {
    assert_eq!(
        box_of_exec("distrobox-enter  -n uq-ubuntu  --   google-chrome-stable %U ").as_deref(),
        Some("uq-ubuntu")
    );
    assert_eq!(
        box_of_exec("/usr/bin/distrobox enter -n box2 -- app").as_deref(),
        Some("box2")
    );
    assert_eq!(box_of_exec("firefox %u"), None);
    assert_eq!(box_of_exec("distrobox-enter -n"), None);
    assert!(family_of_box("uq-ubuntu").is_some());
    assert!(family_of_box("mybox").is_none());
}

#[test]
fn owner_by_entry() {
    let apps = vec![BoxApp {
        box_name: "uq-ubuntu".into(),
        package: "google-chrome-stable".into(),
        version: "159".into(),
        entries: vec!["uq-ubuntu-google-chrome.desktop".into()],
    }];
    assert_eq!(
        owner_of(&apps, "uq-ubuntu-google-chrome.desktop").map(|a| a.package.as_str()),
        Some("google-chrome-stable")
    );
    assert!(owner_of(&apps, "x.desktop").is_none());
}

#[test]
fn updates_are_read_from_apt_and_dnf() {
    let apt = "Listing...\ngoogle-chrome-stable/stable 160.0.7000.1-1 amd64 [upgradable from: 159.0.1-1]\nlibc6/noble-updates 2.39-0ubuntu8.7 amd64 [upgradable from: 2.39-0ubuntu8.6]\n";
    assert_eq!(
        updates_from(&UBUNTU, apt),
        [
            "google-chrome-stable 160.0.7000.1-1",
            "libc6 2.39-0ubuntu8.7"
        ]
    );
    let dnf = "\ngoogle-chrome-stable.x86_64   160.0-1   google-chrome\nglibc.x86_64 2.42-5.fc45 updates\nObsoleting packages\n";
    assert_eq!(
        updates_from(&FEDORA, dnf),
        ["google-chrome-stable 160.0-1", "glibc 2.42-5.fc45"]
    );
    assert!(updates_from(&UBUNTU, "Listing...\n").is_empty());
    assert_eq!(check(&UBUNTU)[..3], ["distrobox", "enter", "-n"]);
}

#[test]
fn colours_are_dropped_from_box_output() {
    assert_eq!(
        plain("\x1b[1;31m Upgrading uq-ubuntu..."),
        " Upgrading uq-ubuntu..."
    );
    assert_eq!(plain("\x1b[0m"), "");
    assert_eq!(
        plain("Setting up tar (1.35) ..."),
        "Setting up tar (1.35) ..."
    );
}
