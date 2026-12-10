//! What a foreign package's install scripts (deb preinst/postinst/prerm/postrm, rpm %pre/%post…)
//! and files would do as root, in plain words. A heuristic aid shown before anything runs; inside
//! a container the scripts run as root of the box (the user under rootless Podman), never the host.
use crate::aur::Severity;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub id: &'static str,
    pub severity: Severity,
    pub text: &'static str,
    /// Script name (`postinst`) or `files`.
    pub source: String,
    pub line: usize,
    pub snippet: String,
}

struct Rule {
    id: &'static str,
    severity: Severity,
    text: &'static str,
    any: &'static [&'static str],
}

const SCRIPT_RULES: &[Rule] = &[
    Rule {
        id: "setuid",
        severity: Severity::Danger,
        text: "Makes a program run as root for anyone (setuid).",
        any: &[
            "chmod 4755",
            "chmod 4711",
            "chmod u+s",
            "chmod +s",
            "chmod 6755",
        ],
    },
    Rule {
        id: "update-source",
        severity: Severity::Warn,
        text: "Adds the vendor's own update source and signing key.",
        any: &[
            "sources.list",
            "APT_SOURCES",
            "apt-config",
            "apt-key",
            "/etc/apt/",
            "yum.repos.d",
            "rpm --import",
        ],
    },
    Rule {
        id: "service",
        severity: Severity::Warn,
        text: "Starts a background service.",
        any: &[
            "systemctl enable",
            "systemctl start",
            "deb-systemd-helper enable",
            "invoke-rc.d",
        ],
    },
    Rule {
        id: "scheduled",
        severity: Severity::Warn,
        text: "Adds a scheduled job (cron).",
        any: &["/etc/cron", "crontab "],
    },
    Rule {
        id: "users",
        severity: Severity::Warn,
        text: "Creates system users or groups.",
        any: &["useradd", "adduser", "groupadd", "addgroup"],
    },
    Rule {
        id: "kernel",
        severity: Severity::Danger,
        text: "Loads or builds kernel modules.",
        any: &["modprobe", "insmod", "dkms "],
    },
    Rule {
        id: "security-profile",
        severity: Severity::Warn,
        text: "Changes AppArmor or SELinux rules.",
        any: &[
            "apparmor_parser",
            "/etc/apparmor.d",
            "semanage",
            "restorecon",
        ],
    },
    Rule {
        id: "download",
        severity: Severity::Danger,
        text: "Downloads more files while installing.",
        any: &["curl ", "wget "],
    },
];

const FILE_RULES: &[Rule] = &[
    Rule {
        id: "service-file",
        severity: Severity::Warn,
        text: "Ships a system service.",
        any: &["lib/systemd/system/", "etc/systemd/system/", "etc/init.d/"],
    },
    Rule {
        id: "device-rules",
        severity: Severity::Warn,
        text: "Ships device (udev) rules.",
        any: &["udev/rules.d/"],
    },
    Rule {
        id: "scheduled",
        severity: Severity::Warn,
        text: "Ships a scheduled job (cron).",
        any: &["etc/cron."],
    },
];

fn is_comment_or_message(l: &str) -> bool {
    let t = l.trim_start();
    // `echo … > /etc/…` writes a file, so only output to the terminal counts as a message.
    t.starts_with('#')
        || (matches!(t.split_whitespace().next(), Some("echo" | "printf")) && !t.contains('>'))
}

/// Findings in one script, one per rule (its first line), so a long script stays readable.
pub fn scan_script(name: &str, text: &str) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for (i, l) in text.lines().enumerate() {
        if is_comment_or_message(l) {
            continue;
        }
        for r in SCRIPT_RULES {
            if out.iter().any(|f| f.id == r.id) || !r.any.iter().any(|p| l.contains(p)) {
                continue;
            }
            out.push(finding(r, name, i + 1, l));
        }
    }
    out
}

/// Findings from the file list (one path per line).
pub fn scan_files(files: &str) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for (i, l) in files.lines().enumerate() {
        for r in FILE_RULES {
            if !out.iter().any(|f| f.id == r.id) && r.any.iter().any(|p| l.contains(p)) {
                out.push(finding(r, "files", i + 1, l));
            }
        }
    }
    out
}

fn finding(r: &Rule, source: &str, line: usize, l: &str) -> Finding {
    Finding {
        id: r.id,
        severity: r.severity,
        text: r.text,
        source: source.to_string(),
        line,
        snippet: l.trim().chars().take(160).collect(),
    }
}

/// The script names a package may carry, in the order they run.
pub const DEB_SCRIPTS: &[&str] = &["preinst", "postinst", "prerm", "postrm"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_chrome_and_zoom_do() {
        let chrome = "#!/bin/sh\n# sources.list setting for google-chrome updates.\n\
update-alternatives --install /usr/bin/x-www-browser x 200\n\
  echo \"deb https://dl.google.com/linux/chrome/deb/ stable main\" > /etc/apt/sources.list.d/x.list\n";
        let ids: Vec<_> = scan_script("postinst", chrome)
            .iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(ids, ["update-source"]);
        let zoom = "if [ -e x ]; then\n chown root /opt/zoom/cef/chrome_sandbox && chmod 4755 /opt/zoom/cef/chrome_sandbox\nfi\n\
cat <<EOF | tee /etc/apparmor.d/zoom\nEOF\n";
        let f = scan_script("postinst", zoom);
        assert_eq!(f[0].id, "setuid");
        assert_eq!(f[0].line, 2);
        assert_eq!(f[0].severity, Severity::Danger);
        assert_eq!(f[1].id, "security-profile");
    }

    #[test]
    fn one_finding_per_rule_and_messages_skipped() {
        let s = "echo run systemctl enable foo\nsystemctl enable a\nsystemctl enable b\n";
        let f = scan_script("postinst", s);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].line, 2);
    }

    #[test]
    fn file_rules() {
        let f = scan_files("./etc/cron.daily/google-chrome\n./usr/lib/systemd/system/x.service\n");
        let ids: Vec<_> = f.iter().map(|f| f.id).collect();
        assert_eq!(ids, ["scheduled", "service-file"]);
    }
}
