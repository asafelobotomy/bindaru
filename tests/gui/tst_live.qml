// The window keeps up with what runs: buttons, chips and progress change as installs and
// removals happen, refusals say why up front, and the settings filter what is listed.
import QtQuick
import QtQuick.Controls as QQC2
import QtTest

WindowHarness {
    id: root

    property string shotsDir: ""
    // uQ theme tokens (as the app reads them) to render the shots in; null follows the desktop.
    property var uqTokens: null

    TestCase {
        name: "Live"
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
        /// `n` inside the inspector (Repositories and Scan have their own run status too).
        function inInspector(n) {
            return root.find(named("inspector"), i => i.objectName === n);
        }
        function init() {
            if (root.uqTokens !== null)
                Theme.tokens = root.uqTokens;
            store.page = "software";
            store.filter = "installed";
            store.query = "";
            store.found = null;
            store.select("");
            store.config = Object.assign({}, root.config);
            fake.calls = [];
            store.load();
            wait(120);
        }

        function test_the_inspector_follows_an_install_and_a_removal_live() {
            // Search results come with installed: false; after the install the inspector's
            // button and chip must change on the spot, with no page change or new selection.
            const before = fake.replies["installed --json"];
            const ok = { code: 0, out: "", err: "" };
            fake.replies = Object.assign({}, fake.replies, { "install --ndjson btop-live": ok, "remove --ndjson btop-live": ok, "info --json btop-live": { code: 0, out: JSON.stringify({ package: root.found[0], aur: null }), err: "" } });
            fake.events = Object.assign({}, fake.events, { "install --ndjson": [
                    { event: "step", id: "install-repo", title: "Install btop-live", state: "start" },
                    { event: "step", id: "install-repo", state: "output", detail: "(1/1) installing btop-live" },
                    { event: "step", id: "install-repo", state: "done" }] });
            const live = Object.assign({}, root.found[0], { name: "btop-live" });
            store.go("software", "all");
            store.query = "btop";
            store.found = { packages: [Object.assign({ aur: false, size: 0, votes: 0, popularity: 0 }, live)], problem: "" };
            store.select("btop-live");
            wait(120);
            verify(named("act-install").visible);
            verify(!named("act-remove").visible);
            store.plan = { action: "install", name: "btop-live", doc: { changes: [], plan: { steps: [{}] } } };
            fake.replies["installed --json"] = { code: 0, out: JSON.stringify(root.installedList.concat([Object.assign({}, live, { installed: true })])), err: "" };
            named("confirm-plan").clicked();
            wait(250);
            compare(store.progress, null);
            compare(store.note, "Done: btop-live");
            verify(!named("act-install").visible, "Install is gone without leaving the page");
            verify(named("act-remove").visible, "Remove is offered at once");
            shot("install-done-live");
            // And back: removing it brings Install back, still on the same page.
            fake.replies["installed --json"] = before;
            store.config = Object.assign({}, root.config, { confirm_removals: false });
            store.ask("remove", store.inspected);
            wait(250);
            compare(store.note, "Done: btop-live");
            verify(named("act-install").visible);
            verify(!named("act-remove").visible);
        }

        function test_dependencies_and_risky_aur_packages_follow_the_settings() {
            const deps = root.installedList.concat([Object.assign(pkg("libnl", "3.11-1", "core", "Netlink library", true, "1 MiB"), { explicit: false })]);
            fake.replies = Object.assign({}, fake.replies, { "installed --json": { code: 0, out: JSON.stringify(deps), err: "" } });
            store.reloadInstalled();
            wait(100);
            verify(!store.shown.some(p => p.name === "libnl"), "dependencies hidden by default");
            compare(store.yours.length, root.installedList.length);
            store.config = Object.assign({}, store.config, { show_dependencies: true });
            verify(store.shown.some(p => p.name === "libnl"));
            store.config = Object.assign({}, root.config);
            const risky = Object.assign({}, root.found[2], { risky: true });
            store.go("software", "all");
            store.query = "btop";
            store.found = { packages: [Object.assign({ aur: true, size: 0, votes: 0, popularity: 0 }, risky)], problem: "" };
            compare(store.shown.length, 1, "shown with the setting on");
            store.config = Object.assign({}, root.config, { aur_show_risky: false });
            compare(store.shown.length, 0, "left out with it off");
            store.config = Object.assign({}, root.config);
            fake.replies["installed --json"] = { code: 0, out: JSON.stringify(root.installedList), err: "" };
        }

        function test_a_search_from_another_app_looks_everywhere_with_the_exact_name_first() {
            store.openSearch("htop");
            wait(150);
            compare(store.filter, "all");
            verify(store.browsing);
            const found = [pkg("bashtop", "1", "extra", "x", false, null), pkg("htop", "3.4.1-1", "extra", "Interactive process viewer", true, null)];
            store.found = { packages: found.map(p => Object.assign({ aur: false, size: 0, votes: 0, popularity: 0 }, p)), problem: "" };
            compare(store.shown[0].name, "htop");
            // The settings' start page arriving later doesn't send it back to Installed.
            store.load();
            wait(150);
            compare(store.filter, "all");
            store._keepFilter = false;
        }

        function test_a_refused_plan_says_why_before_anything_runs() {
            fake.replies = Object.assign({}, fake.replies, { "install --dry-run --json zz": { code: 0, out: JSON.stringify({ summary: "", changes: [], would_refuse: true, needs_upgrade: true, reason: "An update is waiting for x: upgrade in bindleUP." }), err: "" } });
            store.ask("install", { name: "zz" });
            wait(150);
            compare(store.plan, null);
            verify(store.noteFailed && store.noteNeedsUpgrade);
            compare(store.note, "An update is waiting for x: upgrade in bindleUP.");
            store.say("", false);
        }

        function test_progress_names_the_step_while_it_runs() {
            store.progress = { line: "==> Making package: x", steps: [{ id: "build-x", title: "Build x", state: "running" }], needsUpgrade: false };
            store.progressTotal = 4;
            store.select("htop");
            wait(80);
            const step = inInspector("run-step");
            verify(step !== null && step.visible);
            compare(step.text, "Step 1 of 4 · Build x");
            compare(inInspector("run-line").text, "==> Making package: x");
            shot("progress-step");
            store.progress = null;
            store.progressTotal = 0;
        }
    }
}
