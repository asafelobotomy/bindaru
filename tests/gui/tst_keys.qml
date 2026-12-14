// The keyboard alone does what the mouse does (uQ's uq-nav): Tab reaches the side list, the
// package list or grid, and a dependency; Return or Space, and the arrows, do what a click does.
import QtQuick
import QtQuick.Controls as QQC2
import QtTest

WindowHarness {
    id: root

    property string shotsDir: ""
    property var uqTokens: null

    TestCase {
        name: "Keys"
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
        // The UqTapArea inside `item` (the keyboard's way in).
        function tapIn(item) {
            return root.find(item, i => i.activated !== undefined && i.menuRequested !== undefined);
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
            store.load();
            wait(120);
        }

        function test_arrows_in_the_list_pick_packages() {
            const list = named("list");
            list.forceActiveFocus();
            wait(50);
            compare(store.selected, store.shown[0].name, "Tab into the list picks the first package");
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Down);
            compare(store.selected, store.shown[2].name, "Down picks the next one");
            keyClick(Qt.Key_Up);
            compare(store.selected, store.shown[1].name);
            keyClick(Qt.Key_End);
            compare(store.selected, store.shown[store.shown.length - 1].name, "End picks the last");
            keyClick(Qt.Key_Home);
            compare(store.selected, store.shown[0].name);
            shot("keys-list");
        }

        function test_the_list_starts_on_the_package_already_picked() {
            store.select(store.shown[3].name);
            named("list").forceActiveFocus();
            wait(50);
            compare(named("list").currentIndex, 3);
            compare(store.selected, store.shown[3].name);
        }

        function test_arrows_in_the_grid_pick_cards() {
            store.config = Object.assign({}, root.config, { view: "grid" });
            wait(80);
            const grid = named("grid");
            grid.forceActiveFocus();
            wait(50);
            compare(store.selected, store.shown[0].name);
            keyClick(Qt.Key_Right);
            compare(store.selected, store.shown[1].name, "Right picks the next card");
            shot("keys-grid");
        }

        function test_the_side_list_answers_return() {
            const tap = tapIn(named("nav-find-all"));
            verify(tap !== null, "the side entry has a keyboard way in");
            verify(tap.activeFocusOnTab);
            tap.forceActiveFocus(Qt.TabFocusReason);
            verify(named("nav-find-all").focused, "the entry shows the keyboard");
            keyClick(Qt.Key_Return);
            wait(50);
            compare(store.filter, "all");
            shot("keys-side");
        }

        function test_a_dependency_opens_with_return() {
            store.select("firefox");
            wait(200);
            fake.replies["info --json ffmpeg"] = { code: 0, out: JSON.stringify({ package: root.pkg("ffmpeg", "2:7.1-1", "extra", "Complete solution to record, convert and stream audio and video", false, "40.00 MiB"), aur: null }), err: "" };
            const tap = tapIn(named("dep-row-ffmpeg"));
            verify(tap !== null);
            tap.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Space);
            wait(200);
            compare(store.selected, "ffmpeg");
        }
    }
}
