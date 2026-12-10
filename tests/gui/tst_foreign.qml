// The "Apps from other distros" page: an equivalent found, none found, no distrobox, and the
// container apps list. Canned `bindaru open` replies come from a real run on Google's Chrome .deb.
import QtQuick
import QtTest

WindowHarness {
    id: root

    property string shotsDir: ""
    property var uqTokens: null
    readonly property string chrome: '{"box": {"distrobox": true, "exists": false, "first_size_mb": 900, "image": "docker.io/library/ubuntu:24.04", "label": "Ubuntu 24.04", "name": "uq-ubuntu"}, "file": "/home/me/Downloads/google-chrome-stable_current_amd64.deb", "findings": [{"id": "update-source", "line": 339, "severity": "warn", "snippet": "SOURCES_FILE=...", "source": "postinst", "text": "Adds the vendor\'s own update source and signing key."}, {"id": "users", "line": 100, "severity": "warn", "snippet": "getent group chromemgmt > /dev/null || groupadd chromemgmt", "source": "postinst", "text": "Creates system users or groups."}, {"id": "security-profile", "line": 119, "severity": "warn", "snippet": "if [ -f \\"/etc/apparmor.d/abi/4.0\\" ] && [ -x /sbin/apparmor_parser ]; then", "source": "postinst", "text": "Changes AppArmor or SELinux rules."}, {"id": "security-profile", "line": 36, "severity": "warn", "snippet": "if [ -f \\"/etc/apparmor.d/google-chrome-stable\\" ]; then", "source": "prerm", "text": "Changes AppArmor or SELinux rules."}, {"id": "scheduled", "line": 3, "severity": "warn", "snippet": "./etc/cron.daily/", "source": "files", "text": "Ships a scheduled job (cron)."}], "installed_in_box": null, "kind": "deb", "matches": [{"compared": "same", "installed": false, "name": "google-chrome", "risky": false, "source": "aur", "verified": false, "version": "159.0.8154.58-1", "votes": 2378, "why": "Same name"}, {"compared": "unknown", "installed": false, "name": "com.google.Chrome", "risky": false, "source": "flathub", "verified": false, "version": "", "votes": 0, "why": "Same app id"}], "package": {"appstream_ids": ["google-chrome"], "arch": "amd64", "depends": ["ca-certificates", "fonts-liberation", "libasound2"], "desktop_ids": ["com.google.Chrome", "google-chrome"], "homepage": "", "kind": "deb", "name": "google-chrome-stable", "summary": "The web browser from Google", "vendor": "Chrome Linux Team", "version": "159.0.8154.58-1"}, "unreachable": []}'
    readonly property string noMatch: '{"box": {"distrobox": true, "exists": false, "first_size_mb": 900, "image": "docker.io/library/ubuntu:24.04", "label": "Ubuntu 24.04", "name": "uq-ubuntu"}, "file": "/home/me/Downloads/studio-one.deb", "findings": [{"id": "setuid", "line": 16, "severity": "danger", "snippet": "chmod 4755 x", "source": "postinst", "text": "Makes a program run as root for anyone (setuid)."}], "installed_in_box": null, "kind": "deb", "matches": [], "package": {"appstream_ids": ["google-chrome"], "arch": "amd64", "depends": ["ca-certificates", "fonts-liberation", "libasound2"], "desktop_ids": ["com.google.Chrome", "google-chrome"], "homepage": "", "kind": "deb", "name": "studio-one", "summary": "Music production", "vendor": "PreSonus", "version": "7.1.0"}, "unreachable": []}'
    readonly property string noDistrobox: '{"box": {"distrobox": false, "exists": false, "first_size_mb": 900, "image": "docker.io/library/ubuntu:24.04", "label": "Ubuntu 24.04", "name": "uq-ubuntu"}, "file": "/home/me/Downloads/studio-one.deb", "findings": [{"id": "setuid", "line": 16, "severity": "danger", "snippet": "chmod 4755 x", "source": "postinst", "text": "Makes a program run as root for anyone (setuid)."}], "installed_in_box": null, "kind": "deb", "matches": [], "package": {"appstream_ids": ["google-chrome"], "arch": "amd64", "depends": ["ca-certificates", "fonts-liberation", "libasound2"], "desktop_ids": ["com.google.Chrome", "google-chrome"], "homepage": "", "kind": "deb", "name": "studio-one", "summary": "Music production", "vendor": "PreSonus", "version": "7.1.0"}, "unreachable": []}'
    readonly property string apps: '[{"box_name": "uq-ubuntu", "package": "studio-one", "version": "7.1.0", "entries": ["uq-ubuntu-studio-one.desktop"]}]'

    TestCase {
        name: "Foreign"
        when: windowShown
        readonly property var store: root.store
        readonly property var fake: root.fake

        function shot(name) {
            wait(60);
            if (root.shotsDir !== "")
                grabImage(root).save(root.shotsDir + "/" + name + ".png");
        }
        function named(n) {
            return root.find(root, i => i.objectName === n);
        }
        function reply(out) {
            const r = Object.assign({}, fake.replies);
            r["open --json"] = { code: 0, out: out, err: "" };
            r["box list --json"] = { code: 0, out: root.apps, err: "" };
            fake.replies = r;
        }
        function init() {
            if (root.uqTokens !== null)
                Theme.tokens = root.uqTokens;
            fake.calls = [];
            store.load();
            wait(100);
        }

        function test_an_arch_equivalent_comes_first() {
            reply(root.chrome);
            store.foreign.open("/home/me/Downloads/google-chrome-stable_current_amd64.deb");
            compare(store.page, "foreign");
            tryVerify(() => store.foreign.view !== null);
            compare(store.foreign.view.matches.length, 2);
            compare(store.foreign.view.matches[0].label, "AUR");
            compare(store.foreign.view.matches[0].compared, "Same version");
            verify(named("foreign-headline").text.indexOf("google-chrome from AUR (same version)") > 0, named("foreign-headline").text);
            verify(named("foreign-matches").visible);
            verify(named("foreign-findings").visible);
            compare(named("foreign-box-install").highlighted, false);
            shot("foreign-equivalent");
            mouseClick(named("foreign-install-0"));
            wait(100);
            compare(store.page, "software");
            verify(fake.calls.some(c => c[1][0] === "review" && c[1].indexOf("google-chrome") >= 0), "AUR goes through the review");
        }

        function test_no_equivalent_offers_the_container() {
            reply(root.noMatch);
            store.foreign.open("/home/me/Downloads/studio-one.deb");
            tryVerify(() => store.foreign.view !== null);
            verify(!named("foreign-matches").visible);
            verify(named("foreign-box-install").visible && named("foreign-box-install").highlighted);
            verify(named("foreign-box").help.indexOf("new Ubuntu 24.04 box (about 900 MB") >= 0, named("foreign-box").help);
            compare(store.foreign.apps.length, 1);
            shot("foreign-container");
            fake.calls = [];
            mouseClick(named("foreign-box-install"));
            wait(100);
            verify(fake.calls.some(c => c[0] === "stream" && c[1].join(" ") === "box install --ndjson /home/me/Downloads/studio-one.deb"));
        }

        function test_without_distrobox_it_offers_to_install_it() {
            reply(root.noDistrobox);
            store.foreign.open("/home/me/Downloads/studio-one.deb");
            tryVerify(() => store.foreign.view !== null);
            verify(!named("foreign-box-install").visible);
            verify(named("foreign-get-distrobox").visible);
            shot("foreign-no-distrobox");
        }

        function test_a_failed_read_says_why() {
            const r = Object.assign({}, fake.replies);
            r["open --json"] = { code: 1, out: "", err: "this .deb has no control file; is it damaged?" };
            fake.replies = r;
            store.foreign.open("/home/me/broken.deb");
            tryVerify(() => !store.foreign.reading);
            compare(store.foreign.view, null);
            verify(named("foreign-problem").visible);
        }
    }
}
