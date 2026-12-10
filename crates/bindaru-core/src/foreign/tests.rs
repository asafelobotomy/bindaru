use super::*;

const CHROME: &str = "Package: google-chrome-stable
Version: 159.0.8154.58-1
Architecture: amd64
Maintainer: Chrome Linux Team <chromium-dev@chromium.org>
Depends: ca-certificates, libasound2 (>= 1.0.17), libcurl3-gnutls | libcurl4, wget
Description: The web browser from Google
 Google Chrome is a browser that combines a minimal design.
Homepage: https://www.google.com/chrome
";

#[test]
fn reads_a_deb_control_file() {
    let f = parse_deb_control(CHROME);
    assert_eq!(f.kind, Some(Kind::Deb));
    assert_eq!(f.name, "google-chrome-stable");
    assert_eq!(f.version, "159.0.8154.58-1");
    assert_eq!(f.vendor, "Chrome Linux Team");
    assert_eq!(f.summary, "The web browser from Google");
    assert_eq!(f.homepage, "https://www.google.com/chrome");
    assert_eq!(
        f.depends,
        [
            "ca-certificates",
            "libasound2",
            "libcurl3-gnutls | libcurl4",
            "wget"
        ]
    );
}

#[test]
fn reads_an_rpm_query() {
    let q = "Name: zoom\nVersion: 7.2.5.6661-1\nArch: x86_64\nSummary: Zoom Cloud Meetings\n\
Vendor: (none)\nURL: https://zoom.us\nRequires: libxcb\nRequires: /bin/sh\n\
Requires: rpmlib(PayloadIsXz) <= 5.2-1\n";
    let f = parse_rpm_query(q);
    assert_eq!(f.kind, Some(Kind::Rpm));
    assert_eq!(f.name, "zoom");
    assert_eq!(f.vendor, "");
    assert_eq!(f.homepage, "https://zoom.us");
    assert_eq!(f.depends, ["libxcb"]);
}

#[test]
fn file_list_gives_ids() {
    let mut f = Foreign::default();
    add_file_list(
        &mut f,
        "./usr/share/appdata/google-chrome.appdata.xml\n\
./usr/share/applications/com.google.Chrome.desktop\n\
./usr/share/applications/google-chrome.desktop\n\
./usr/share/applications/\n/usr/share/metainfo/org.x.Y.desktop.metainfo.xml\n",
    );
    assert_eq!(f.appstream_ids, ["google-chrome", "org.x.Y"]);
    assert_eq!(f.desktop_ids, ["com.google.Chrome", "google-chrome"]);
}

#[test]
fn appstream_id_from_xml() {
    let x = "<component><id>google-chrome.desktop</id><name>Chrome</name></component>";
    assert_eq!(appstream_id(x).as_deref(), Some("google-chrome"));
    assert_eq!(appstream_id("<component/>"), None);
}

#[test]
fn kind_by_file_name() {
    assert_eq!(Kind::from_path("/x/Zoom_AMD64.DEB"), Some(Kind::Deb));
    assert_eq!(Kind::from_path("a.rpm"), Some(Kind::Rpm));
    assert_eq!(Kind::from_path("a.AppImage"), None);
}
