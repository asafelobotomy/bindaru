use super::*;

fn chrome() -> Foreign {
    Foreign {
        name: "google-chrome-stable".into(),
        version: "159.0.8154.58-1".into(),
        homepage: "https://www.google.com/chrome".into(),
        desktop_ids: vec!["com.google.Chrome".into(), "google-chrome".into()],
        appstream_ids: vec!["google-chrome".into()],
        ..Foreign::default()
    }
}

fn zoom() -> Foreign {
    Foreign {
        name: "zoom".into(),
        version: "7.2.5.6661".into(),
        homepage: "https://www.zoom.us".into(),
        desktop_ids: vec!["Zoom".into()],
        ..Foreign::default()
    }
}

fn cand(name: &str, version: &str, url: &str) -> Candidate {
    Candidate {
        name: name.into(),
        version: version.into(),
        url: url.into(),
        ..Candidate::default()
    }
}

#[test]
fn names_to_try_for_chrome() {
    assert_eq!(
        names_to_try(&chrome()),
        [
            "google-chrome-stable",
            "google-chrome",
            "google-chrome-bin",
            "google-chrome-stable-bin"
        ]
    );
    assert_eq!(names_to_try(&zoom()), ["zoom", "zoom-bin"]);
}

#[test]
fn aur_chrome_is_the_same_version() {
    let m = match_packages(
        &chrome(),
        Source::Aur,
        &[
            cand(
                "google-chrome-dev",
                "160.0-1",
                "https://www.google.com/chrome",
            ),
            cand(
                "google-chrome",
                "159.0.8154.58-1",
                "https://www.google.com/chrome",
            ),
        ],
    );
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].name, "google-chrome");
    assert_eq!(m[0].compared, Version::Same);
    assert_eq!(m[0].why, "Same name and home page");
}

#[test]
fn a_different_home_page_is_not_a_match() {
    let m = match_packages(
        &zoom(),
        Source::Aur,
        &[cand("zoom", "1-1", "https://example.org")],
    );
    assert!(m.is_empty());
    let m = match_packages(&zoom(), Source::Aur, &[cand("zoom", "7.2.5-1", "")]);
    assert_eq!(m[0].why, "Same name");
    assert_eq!(m[0].compared, Version::Same);
    let m = match_packages(&zoom(), Source::Aur, &[cand("zoom", "7.1-1", "")]);
    assert_eq!(m[0].compared, Version::Older);
}

#[test]
fn flathub_by_id_or_vendor_domain() {
    let hits = [
        cand("com.google.Chrome", "", ""),
        cand("us.zoom.Zoom", "", ""),
        cand("com.example.Zoom", "", ""),
    ];
    let c = match_flathub(&chrome(), &hits);
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].name, "com.google.Chrome");
    let z = match_flathub(&zoom(), &hits);
    assert_eq!(z.len(), 1);
    assert_eq!(z[0].name, "us.zoom.Zoom");
    assert_eq!(z[0].why, "Same app from the same vendor");
}

#[test]
fn order_prefers_repo_then_aur_then_verified_flathub() {
    let m = |source, verified| Match {
        source,
        name: String::new(),
        version: String::new(),
        compared: Version::Unknown,
        why: String::new(),
        verified,
        installed: false,
        risky: false,
        votes: 0,
    };
    let o = order(vec![
        m(Source::Flathub, false),
        m(Source::Aur, false),
        m(Source::Flathub, true),
        m(Source::Repo, false),
    ]);
    let got: Vec<_> = o.iter().map(|m| (m.source, m.verified)).collect();
    assert_eq!(
        got,
        [
            (Source::Repo, false),
            (Source::Aur, false),
            (Source::Flathub, true),
            (Source::Flathub, false)
        ]
    );
}

#[test]
fn versions_and_sites() {
    assert_eq!(compare("1:2.3-4", "2.3-1ubuntu1"), Version::Same);
    assert_eq!(compare("2.10-1", "2.9"), Version::Newer);
    assert_eq!(compare("", "1"), Version::Unknown);
    assert_eq!(
        site("https://dl.google.com/x").as_deref(),
        Some("google.com")
    );
    assert_eq!(site("nonsense"), None);
}
