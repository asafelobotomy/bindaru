// State of the "Apps from other distros" page: the .deb or .rpm being looked at, and the apps
// already running in uQ's boxes. Everything comes from `bindaru open` and `bindaru box`.
import QtQuick
import "foreign.js" as Foreign

QtObject {
    id: fs

    property var store
    property string file: ""
    property var view: null
    property bool reading: false
    property string problem: ""
    property var apps: []

    function open(path) {
        store.page = "foreign";
        fs.file = String(path);
        fs.view = null;
        fs.problem = "";
        fs.reading = true;
        store.run(["open", "--json", fs.file], r => {
            fs.reading = false;
            if (r.error !== undefined) {
                fs.problem = String(r.error);
                return;
            }
            fs.view = Foreign.view(r.output);
            if (fs.view === null)
                fs.problem = "bindaru couldn't read this file.";
        });
        refreshApps();
    }

    function refreshApps() {
        store.run(["box", "list", "--json"], r => { fs.apps = Foreign.appsView(r); });
    }

    /// Install the Arch equivalent the normal way: a repository package or an AUR one through the
    /// review gate (on the Software page), or a Flathub app for this user.
    function installMatch(m) {
        if (m.source === "flathub") {
            store.runStream(["flatpak", "--ndjson", m.name], m.name);
            return;
        }
        store.go("software", "all");
        store.select(m.name);
        if (m.source === "aur")
            store.reviewAur({ name: m.name });
        else
            store.ask("install", { name: m.name });
    }

    function installInBox() {
        if (fs.view === null)
            return;
        store.runStream(["box", "install", "--ndjson", fs.file], fs.view.name, 0, () => fs.open(fs.file));
    }

    function removeFromBox(name) {
        store.runStream(["box", "remove", "--ndjson", name], name, 0, refreshApps);
    }
}
