//! What a removal would take with it. bindaru removes any single package, but two removals leave
//! a system that no longer starts (Arch's `base`, the only kernel): those it refuses. Removing one
//! of the tools the system is looked after with (uQ, Bindle with bindleUP, bindaru itself) is the
//! user's call: the confirmation says first what goes with it.

/// Names asked to be removed that aren't installed (`installed`: `pacman -Qq`), said plainly,
/// rather than pacman's "target not found", which reads like a stale package list.
pub fn not_installed(names: &[String], installed: &[String]) -> Option<String> {
    let gone: Vec<&str> = names
        .iter()
        .filter(|n| !installed.contains(n))
        .map(String::as_str)
        .collect();
    match gone.as_slice() {
        [] => None,
        [one] => Some(format!(
            "{one} isn't installed, so there is nothing to remove."
        )),
        many => Some(format!(
            "{} aren't installed, so there is nothing to remove.",
            many.join(", ")
        )),
    }
}

/// Why these packages can't be removed here, or `None`. `kernels`: installed packages that own a
/// kernel image (`/usr/lib/modules/*/vmlinuz`).
pub fn refuses(names: &[String], kernels: &[String]) -> Option<String> {
    if names.iter().any(|n| n == "base") {
        return Some(
            "base is Arch itself: without it the system doesn't start. bindaru doesn't remove it."
                .into(),
        );
    }
    let going: Vec<&str> = kernels
        .iter()
        .filter(|k| names.contains(k))
        .map(String::as_str)
        .collect();
    if going.is_empty() || going.len() < kernels.len() {
        return None;
    }
    Some(if going.len() == 1 {
        format!(
            "{} is the only kernel installed: without it the system doesn't start. Install another kernel first.",
            going[0]
        )
    } else {
        format!(
            "{} are all the kernels installed: without one the system doesn't start. Keep one of them.",
            going.join(", ")
        )
    })
}

/// The packages among `names` that pacman holds (`pacman-conf HoldPkg`, one name a line): it asks
/// once more before removing them, and so does bindaru.
pub fn held(holdpkg: &str, names: &[String]) -> Vec<String> {
    let held: Vec<&str> = holdpkg.lines().map(str::trim).collect();
    names
        .iter()
        .filter(|n| held.contains(&n.as_str()))
        .cloned()
        .collect()
}

/// Why a removal of `held` packages waits: each needs its name typed. `None` once all are.
pub fn needs_typing(held: &[String], typed: &[String]) -> Option<String> {
    let open: Vec<&str> = held
        .iter()
        .filter(|h| !typed.contains(h))
        .map(String::as_str)
        .collect();
    let first = open.first()?;
    let flags: Vec<String> = open.iter().map(|n| format!("--type-name {n}")).collect();
    Some(format!(
        "{first} is held: this system is set to ask twice before removing it. To remove it, type its name: bindaru remove {} {}",
        open.join(" "),
        flags.join(" ")
    ))
}

/// What goes with a package the system is looked after with, as (package, what is lost).
pub fn warnings(names: &[String]) -> Vec<(String, String)> {
    let lost = |n: &str| match n {
        "uq" => Some("uQ is the desktop: its bar, launcher and Settings go with it"),
        "bindle" => Some(
            "bindleUP goes with Bindle: nothing updates this system and its apps until Bindle is back",
        ),
        "bindaru" => Some("this is the store you are using: it is gone once this is done"),
        "oysterav" => Some(
            "oysterAV scans and guards this computer: its real-time protection, scheduled scans and quarantine go with it",
        ),
        _ => None,
    };
    names
        .iter()
        .filter_map(|n| lost(n).map(|l| (n.clone(), l.to_string())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn removing_what_isnt_installed_says_so() {
        let have = v(&["htop", "git"]);
        assert_eq!(not_installed(&v(&["htop"]), &have), None);
        assert_eq!(
            not_installed(&v(&["htop", "nope"]), &have).unwrap(),
            "nope isn't installed, so there is nothing to remove."
        );
        assert!(
            not_installed(&v(&["a", "b"]), &have)
                .unwrap()
                .starts_with("a, b aren't")
        );
    }

    #[test]
    fn the_system_keeps_what_it_starts_with() {
        let kernels = v(&["linux-zen", "linux-lts"]);
        assert!(
            refuses(&v(&["base"]), &kernels)
                .unwrap()
                .starts_with("base is Arch itself")
        );
        assert_eq!(
            refuses(&v(&["linux-zen"]), &kernels),
            None,
            "another kernel stays"
        );
        assert!(
            refuses(&v(&["linux-zen", "linux-lts"]), &kernels)
                .unwrap()
                .starts_with("linux-zen, linux-lts are all the kernels")
        );
        assert!(
            refuses(&v(&["linux"]), &v(&["linux"]))
                .unwrap()
                .starts_with("linux is the only kernel installed")
        );
        assert_eq!(refuses(&v(&["htop"]), &kernels), None);
        assert_eq!(refuses(&v(&["htop"]), &[]), None);
    }

    #[test]
    fn removing_a_family_tool_says_what_goes_with_it() {
        let w = warnings(&v(&["htop", "bindle", "uq", "bindaru"]));
        assert_eq!(w.len(), 3);
        assert_eq!(w[0].0, "bindle");
        assert!(w[0].1.contains("bindleUP goes with Bindle"));
        assert!(warnings(&v(&["htop"])).is_empty());
    }

    #[test]
    fn a_held_package_needs_its_name_typed() {
        let conf = "pacman\nglibc\noysterav\n";
        let names = v(&["htop", "oysterav"]);
        let held = held(conf, &names);
        assert_eq!(held, ["oysterav"]);
        let why = needs_typing(&held, &[]).unwrap();
        assert!(
            why.ends_with("bindaru remove oysterav --type-name oysterav"),
            "{why}"
        );
        assert!(needs_typing(&held, &v(&["oysterav"])).is_none());
        assert!(needs_typing(&super::held(conf, &v(&["htop"])), &[]).is_none());
    }
}
