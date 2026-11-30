//! What bindaru refuses to do, so it never leaves the system between two states. bindaru installs
//! and removes single packages; bringing the whole system to the newest package lists is
//! bindleUP's job. When the lists are already newer than what is installed, an install here would
//! mix old and new packages (a partial upgrade, which Arch does not support), so it waits for
//! bindleUP instead.
use crate::failure::Explained;

/// Upgrades the package lists already hold for installed packages, from `pacman -Qu` (which reads
/// the lists on disk: no network, no root). Packages pacman is told to ignore don't count: an
/// upgrade never takes them either.
pub fn waiting(qu: &str) -> Vec<String> {
    qu.lines()
        .filter(|l| !l.trim_end().ends_with("[ignored]"))
        .filter_map(|l| l.split_whitespace().next())
        .map(String::from)
        .collect()
}

/// Why an install can't go ahead while `waiting` upgrades are pending, or `None` when none are.
pub fn partial_upgrade(waiting: &[String]) -> Option<Explained> {
    let n = waiting.len();
    let first: Vec<&str> = waiting.iter().take(3).map(String::as_str).collect();
    let what = match n {
        0 => return None,
        1 => format!("An update is waiting for {}", first[0]),
        2 | 3 => format!("Updates are waiting for {}", first.join(", ")),
        _ => format!(
            "{n} updates are waiting ({} and {} more)",
            first.join(", "),
            n - 3
        ),
    };
    Some(Explained {
        message: format!(
            "{what}: the package lists are newer than this system, and installing now would mix old and new packages. Upgrade the system in bindleUP, then try again."
        ),
        needs_upgrade: true,
    })
}

/// Installed packages that come from `repo`: names `pacman -Slq <repo>` lists that are installed.
/// Switching the repository off would leave them without updates.
pub fn installed_from(repo_names: &str, installed: &[String]) -> Vec<String> {
    repo_names
        .lines()
        .map(str::trim)
        .filter(|n| installed.iter().any(|i| i == n))
        .map(String::from)
        .collect()
}

/// Why `repo` can't be switched off while `used` packages from it are installed.
pub fn in_use(repo: &str, used: &[String]) -> Option<String> {
    let n = used.len();
    let first: Vec<&str> = used.iter().take(3).map(String::as_str).collect();
    let list = match n {
        0 => return None,
        1..=3 => first.join(", "),
        _ => format!("{} and {} more", first.join(", "), n - 3),
    };
    let them = if n == 1 { "it" } else { "them" };
    Some(format!(
        "{repo} is in use: {list} {} installed from it and would stop getting updates. Remove {them} first.",
        if n == 1 { "is" } else { "are" }
    ))
}

/// What a recipe needs before it can build, from `makepkg --printsrcinfo`: `depends`,
/// `makedepends` and `checkdepends` (also the `_<arch>` forms), version bounds kept.
pub fn build_needs(srcinfo: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in srcinfo.lines() {
        let Some((key, value)) = line.trim().split_once(" = ") else {
            continue;
        };
        let kind = key.split('_').next().unwrap_or(key);
        let dep = value.trim();
        if matches!(kind, "depends" | "makedepends" | "checkdepends")
            && !dep.is_empty()
            && !out.iter().any(|d| d == dep)
        {
            out.push(dep.to_string());
        }
    }
    out
}

/// `fzf>=0.40` -> `fzf`: the name pacman is asked for.
pub fn bare(dep: &str) -> &str {
    dep.split(['<', '>', '=']).next().unwrap_or(dep).trim()
}

/// A package needs things no repository has: they are AUR packages too, and each goes through
/// its own review before this one can build.
pub fn needs_aur_first(pkg: &str, absent: &[String]) -> Option<String> {
    let n = absent.len();
    if n == 0 {
        return None;
    }
    let (it, comes) = if n == 1 {
        ("it", "comes")
    } else {
        ("them", "come")
    };
    Some(format!(
        "{pkg} needs {}, which {comes} from the AUR too. Install {it} first, then {pkg}.",
        absent.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_upgrades_stop_an_install_and_point_to_bindleup() {
        let qu = "glibc 2.42-1 -> 2.43-1\nlinux 6.18.1-1 -> 6.18.2-1 [ignored]\nmesa 1:26.2.7-1 -> 1:26.3.0-1\n";
        let w = waiting(qu);
        assert_eq!(w, ["glibc", "mesa"], "ignored packages don't count");
        let e = partial_upgrade(&w).unwrap();
        assert!(e.needs_upgrade);
        assert!(
            e.message
                .starts_with("Updates are waiting for glibc, mesa:")
        );
        assert!(
            e.message
                .ends_with("Upgrade the system in bindleUP, then try again.")
        );
        assert_eq!(partial_upgrade(&waiting("")), None);
        assert_eq!(partial_upgrade(&waiting("linux 1 -> 2 [ignored]\n")), None);
        let many: Vec<String> = (0..12).map(|i| format!("p{i}")).collect();
        assert!(
            partial_upgrade(&many)
                .unwrap()
                .message
                .starts_with("12 updates are waiting (p0, p1, p2 and 9 more):")
        );
    }

    #[test]
    fn a_repository_with_installed_packages_stays_on() {
        let installed: Vec<String> = ["steam", "lib32-glibc", "firefox"]
            .map(String::from)
            .to_vec();
        let used = installed_from("lib32-glibc\nlib32-mesa\nsteam\nwine\n", &installed);
        assert_eq!(used, ["lib32-glibc", "steam"]);
        assert_eq!(
            in_use("multilib", &used).unwrap(),
            "multilib is in use: lib32-glibc, steam are installed from it and would stop getting updates. Remove them first."
        );
        assert_eq!(in_use("multilib", &[]), None);
    }

    #[test]
    fn a_recipe_says_what_it_needs_to_build() {
        let info = "pkgbase = demo\n\tpkgver = 1\n\tmakedepends = go\n\tdepends = fzf>=0.40\n\tdepends = pacman-contrib\n\tdepends_x86_64 = lib32-glibc\n\tcheckdepends = go\n\toptdepends = sudo: for things\n\npkgname = demo\n";
        let needs = build_needs(info);
        assert_eq!(needs, ["go", "fzf>=0.40", "pacman-contrib", "lib32-glibc"]);
        assert_eq!(bare(&needs[1]), "fzf");
        assert_eq!(needs_aur_first("demo", &[]), None);
        assert_eq!(
            needs_aur_first("demo", &["paru".to_string()]).unwrap(),
            "demo needs paru, which comes from the AUR too. Install it first, then demo."
        );
    }
}
