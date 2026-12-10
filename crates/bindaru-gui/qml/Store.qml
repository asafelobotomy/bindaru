// The window's state and every call to bindaru. `backend` offers run/stream (see Backend in
// src/backend.rs; FakeBackend in tests) and answers by signals, like uQ's ctx.command.
import QtQuick
import "logic.js" as Logic

QtObject {
    id: store

    property var backend
    /// The "Apps from other distros" page (.deb and .rpm files).
    readonly property ForeignStore foreign: ForeignStore { store: store }
    property string page: "software"
    property var config: Logic.defaults()
    property string configProblem: ""
    property var installed: ({ packages: [], problem: "" })
    /// The installed list has been read at least once (until then nothing can say what isn't).
    property bool installedKnown: false
    property var found: null
    property string query: ""
    /// What the Software page shows: "installed" is your own software; "all", "repos" and "aur"
    /// browse the catalogue, so they list search results only.
    property string filter: "installed"
    readonly property bool browsing: filter !== "installed"
    property var icons: ({})
    property var peeked: null
    property string selected: ""
    property var details: null
    property var review: null
    property var plan: null
    property var progress: null
    /// How many steps the running plan has (0: not known), for "Step 2 of 4".
    property int progressTotal: 0
    property bool busy: false
    property string note: ""
    property bool noteFailed: false
    /// The last failure is fixed by a full system upgrade, which is bindleUP's job.
    property bool noteNeedsUpgrade: false
    property var repos: ({ repos: [], problem: "" })
    /// A search asked for from outside: the start page from the settings must not replace it.
    property bool _keepFilter: false
    property var _calls: ({})
    property int _next: 1

    readonly property bool searching: found !== null && query.trim() !== ""
    /// Your software: what you installed on purpose, plus what came with it as a dependency when
    /// "Show packages that were only installed as dependencies" is on.
    readonly property var yours: config.show_dependencies ? installed.packages : installed.packages.filter(p => p.explicit !== false)
    readonly property var shown: {
        const cfg = Object.assign({}, config, { start_filter_active: filter });
        if (!browsing)
            return Logic.viewOf(yours, cfg, query);
        // AUR packages a trust signal warns about (orphaned, new, few users, out of date) show
        // only with "Show risky AUR packages" on; the inspector still lists the signals.
        const results = searching ? found.packages.filter(p => config.aur_show_risky || !(p.aur && p.risky)) : [];
        const list = Logic.viewOf(Logic.markInstalled(results, installed.packages), cfg, "");
        // Grouped views keep their own order; a flat list shows the exact match first.
        return config.group_by === "none" ? Logic.exactFirst(list, query) : list;
    }
    readonly property var installedNames: {
        const have = {};
        installed.packages.forEach(p => { have[p.name] = true; });
        return have;
    }
    readonly property var selectedPackage: {
        for (const p of shown)
            if (p.name === selected)
                return p;
        return peeked !== null && peeked.name === selected ? peeked : null;
    }
    /// What the inspector shows: the details once read (else the list's entry), with installed
    /// or not taken live from the installed list, so its buttons change the moment an install or
    /// removal ends.
    readonly property var inspected: Logic.liveState(details !== null ? details.pkg : selectedPackage, installed.packages, installedKnown)

    /// The icon to try for a package (a theme icon name or a file URL); "" when there is none.
    function iconFor(name) {
        return Logic.iconSource(icons, name);
    }

    /// Open a page of the sidebar. On Software, `scope` is "installed", "all", "repos" or "aur";
    /// browsing with a search already typed runs it again for the new scope.
    function go(page, scope) {
        store.page = page;
        if (page !== "software")
            return;
        const before = store.browsing;
        store.filter = scope;
        if (store.browsing && !before && store.found === null && store.query.trim().length >= 2)
            store.search(store.query);
    }

    function _id() {
        return "r" + (store._next++);
    }

    /// Runs bindaru with `argv` and calls cb({output, error, cancelled}) with its JSON (or text).
    function run(argv, cb) {
        const id = _id();
        store._calls[id] = { cb: cb, lines: [] };
        store.backend.run(id, JSON.stringify(argv));
    }

    function stream(argv, onEvent, cb) {
        const id = _id();
        store._calls[id] = { cb: cb, onEvent: onEvent, lines: [] };
        store.backend.stream(id, JSON.stringify(argv));
    }

    property Connections _conn: Connections {
        target: store.backend

        function onDone(id, code, out, err) {
            const call = store._calls[id];
            if (!call)
                return;
            delete store._calls[id];
            let result;
            if (code !== 0) {
                result = { error: (err || out || "bindaru failed").trim(), code: code };
            } else {
                try {
                    result = { output: JSON.parse(out) };
                } catch (e) {
                    result = { output: out };
                }
            }
            call.cb(result);
        }

        function onLine(id, text) {
            const call = store._calls[id];
            if (call && call.onEvent) {
                try {
                    call.onEvent(JSON.parse(text));
                } catch (e) {
                    call.onEvent({ event: "step", id: "", state: "output", detail: text });
                }
            }
        }
    }

    function say(text, failed, needsUpgrade) {
        store.note = text;
        store.noteFailed = failed === true;
        store.noteNeedsUpgrade = failed === true && needsUpgrade === true;
    }

    function load() {
        run(["config", "show", "--json"], r => {
            const v = Logic.configView(r);
            store.config = v.config;
            store.configProblem = v.problem;
            if (!store._keepFilter)
                store.filter = v.config.start_filter === "repos" || v.config.start_filter === "aur" ? v.config.start_filter : "installed";
        });
        reloadInstalled();
        run(["icons", "--json"], r => { store.icons = Logic.iconsView(r); });
        run(["repos", "list", "--json"], r => { store.repos = Logic.reposView(r); });
    }

    /// System upgrades are bindleUP's job: this opens its window.
    function openBindleUp() {
        store.backend.openBindleup();
    }

    function reloadInstalled(then) {
        run(["installed", "--json"], r => {
            const v = Logic.packagesView(r);
            if (v !== null) {
                store.installed = v;
                store.installedKnown = v.problem === "";
            }
            if (then)
                then();
        });
    }

    /// Read the selected package's details again (after an install or removal changed them),
    /// keeping the message about what just happened.
    function refreshDetails() {
        const name = store.selected;
        if (name === "")
            return;
        run(["info", "--json", name], r => {
            if (store.selected !== name)
                return;
            const base = store.inspected;
            if (base)
                store.details = Logic.detailsView(r, base);
        });
    }

    function search(text) {
        store.query = text;
        const q = text.trim();
        // Your own software is filtered on the spot; only browsing asks the repositories and the AUR.
        if (q.length < 2 || !store.browsing) {
            store.found = null;
            return;
        }
        run(["search", "--json", q], r => {
            if (store.query.trim() !== q)
                return;
            const v = Logic.packagesView(r);
            if (v === null)
                return;
            store.found = v;
            if (v.problem !== "")
                say(v.problem, true);
            // Thumbnails for what was found that isn't already known.
            const unknown = v.packages.map(p => p.name).filter(n => icons[n] === undefined && Logic.validName(n)).slice(0, 60);
            if (unknown.length > 0)
                run(["icons", "--json"].concat(unknown), ir => { store.icons = Object.assign({}, store.icons, Logic.iconsView(ir)); });
        });
    }

    /// "Open in bindaru" from another app (`bindaru-gui --search TEXT`): look for it in every
    /// source, since what you are sent to find is usually not installed yet.
    function openSearch(text) {
        store._keepFilter = true;
        store.found = null;
        store.query = "";
        go("software", "all");
        search(text);
    }

    function select(name) {
        if (store.peeked !== null && store.peeked.name !== name)
            store.peeked = null;
        store.selected = name;
        store.note = "";
        store.details = null;
        store.review = null;
        store.plan = null;
        if (name === "")
            return;
        const base = store.selectedPackage;
        run(["info", "--json", name], r => {
            if (store.selected === name && base)
                store.details = Logic.detailsView(r, base);
        });
    }

    /// Show a package from a dependency list, which may not be in the list on screen. Names that
    /// aren't a package of their own (a library or "sh", provided by something else) stay put.
    function openDependency(name) {
        const known = store.shown.some(p => p.name === name);
        if (known) {
            select(name);
            return;
        }
        run(["info", "--json", name], r => {
            if (!r.output || !r.output.package) {
                say(name + " is provided by another package, so it has no page of its own.", false);
                return;
            }
            store.peeked = Logic.packageOf(r.output.package, store.installedNames[name] === true);
            store.selected = name;
            store.review = null;
            store.plan = null;
            store.note = "";
            store.details = Logic.detailsView(r, store.peeked);
        });
    }

    function setConfig(key, value) {
        run(["config", "set", "--json", key, Logic.configArg(value)], r => {
            if (r.error !== undefined) {
                say(r.error, true);
                return;
            }
            const next = Object.assign({}, store.config);
            next[key] = value;
            store.config = next;
        });
    }

    /// Another app asked to remove `name` (`bindaru-gui --remove NAME`): show it among your
    /// software and ask, always, whatever confirm_removals says.
    function askRemove(name) {
        if (!Logic.validName(name))
            return;
        go("software", "installed");
        store.query = "";
        store.found = null;
        select(name);
        ask("remove", { name: name }, true);
    }

    /// Show what an install or removal would do before asking to confirm it. `always`: ask even
    /// when the settings say removals go without a question.
    function ask(action, pkg, always) {
        store.review = null;
        // pkg.names: several packages in one go (distrobox with podman).
        const names = pkg.names || [pkg.name];
        run([action, "--dry-run", "--json"].concat(names), r => {
            if (r.error !== undefined) {
                say(r.error, true);
                return;
            }
            // bindaru says up front what it would refuse (updates waiting, a package that isn't
            // installed, Arch's base): say why now instead of offering a button that can't work.
            const doc = r.output || {};
            if (doc.would_refuse === true) {
                say(Logic.cut(String(doc.reason || "bindaru won't do this now."), 400), true, doc.needs_upgrade === true);
                return;
            }
            store.plan = { action: action, name: pkg.name, names: names, doc: r.output };
            // Skipping the question is for ordinary removals: one that takes uQ, Bindle or
            // bindaru with it always asks.
            const headsUp = ((r.output || {}).changes || []).some(c => c.group === "Before you go on");
            if (action === "remove" && !store.config.confirm_removals && !headsUp && always !== true)
                confirmPlan();
        });
    }

    function confirmPlan() {
        const p = store.plan;
        store.plan = null;
        if (!p)
            return;
        const steps = p.doc && p.doc.plan && Array.isArray(p.doc.plan.steps) ? p.doc.plan.steps.length : 0;
        runStream([p.action, "--ndjson"].concat(p.names || [p.name]), p.name, steps);
    }

    /// `then` (optional) runs once it has finished, after the lists are read again.
    function runStream(argv, subject, steps, then) {
        store.busy = true;
        store.progress = Logic.startProgress();
        store.progressTotal = steps > 0 ? steps : 0;
        store.note = "";
        stream(argv, ev => { store.progress = Logic.reduce(store.progress, ev); }, r => {
            const upgrade = store.progress !== null && store.progress.needsUpgrade === true;
            store.busy = false;
            store.progress = null;
            if (r.error !== undefined)
                say(Logic.failureText(r.error), true, upgrade);
            else
                say("Done: " + subject, false);
            reloadInstalled(refreshDetails);
            run(["repos", "list", "--json"], rr => { store.repos = Logic.reposView(rr); });
            if (then)
                then();
        });
    }

    function reviewAur(pkg) {
        store.plan = null;
        store.busy = true;
        run(["review", "--json", "--aur", pkg.name], r => {
            store.busy = false;
            const v = Logic.reviewView(r, pkg.name);
            if (v !== null)
                store.review = v;
        });
    }

    function acceptReview() {
        const r = store.review;
        store.review = null;
        if (r && r.hash !== "")
            runStream(["install", "--aur", "--ndjson", "--ack", r.hash, r.name], r.name);
    }

    function addRepo(name, server, key) {
        const argv = ["repos", "add", name, server, "--ndjson"];
        if (key !== "")
            argv.push("--key", key);
        runStream(argv, name);
    }

    function removeRepo(name) {
        runStream(["repos", "remove", name, "--ndjson"], name);
    }

    function setOfficial(name, on) {
        runStream(["repos", "official", name, on ? "on" : "off", "--ndjson"], name);
    }

    function scan(args, subject) {
        runStream(["scan", "--ndjson"].concat(args), subject);
    }
}
