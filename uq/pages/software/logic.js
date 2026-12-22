.pragma library
.import "uq-page.js" as UqPage
// The Software page's pure logic: no Qt calls, so Node can test it (tests/uq/logic.test.mjs).
// Everything `bindaru` prints is untrusted: it is read defensively, lists are capped and strings
// cut. The words are the ones bindaru's own window uses.

var NAME = "^[a-z0-9@._+][a-z0-9@._+-]{0,254}$";
var REPO = "^[a-z0-9][a-z0-9_-]{0,31}$";
var SERVER = "^https://[A-Za-z0-9._~:/@%+$-]{1,300}$";
var KEY = "^[0-9A-Fa-f]{40}$";
var LIMIT = 300;
var TEXT = 400;

/// The argument patterns of page.toml's [[command]] tables (tests check they are the same).
var PATTERNS = {
    "search": { "query": "^[A-Za-z0-9][A-Za-z0-9._+@ -]{1,63}$" },
    "review-aur": { "package": NAME },
    "preview-install": { "package": NAME },
    "preview-remove": { "package": NAME },
    "install": { "package": NAME },
    "install-aur": { "hash": "^[0-9a-f]{64}$", "package": NAME },
    "remove": { "package": NAME },
    "config-set": { "key": "^(aur_enabled|aur_show_risky|view|sort|sort_descending|group_by|density|show_inspector|search_in|start_filter|confirm_removals|show_dependencies|scan_installs)$", "value": "^[a-z-]{1,20}$" },
    "preview-repo-add": { "name": REPO, "server": SERVER },
    "repo-add": { "name": REPO, "server": SERVER },
    "preview-repo-add-key": { "fingerprint": KEY, "name": REPO, "server": SERVER },
    "repo-add-key": { "fingerprint": KEY, "name": REPO, "server": SERVER },
    "preview-repo-remove": { "name": REPO },
    "repo-remove": { "name": REPO },
    "preview-repo-official": { "name": REPO, "state": "^(on|off)$" },
    "repo-official": { "name": REPO, "state": "^(on|off)$" }
};

function cut(text, limit) {
    const s = String(text);
    return s.length > limit ? s.slice(0, limit - 1) + "…" : s;
}

function plural(n, one, many) {
    return UqPage.plural(n, one, many);
}

function isCancelled(result) {
    return UqPage.isCancelled(result);
}

function argsProblem(command, args) {
    const patterns = PATTERNS[command];
    if (!patterns)
        return "";
    const names = Object.keys(patterns);
    if (args.length !== names.length)
        return "Wrong number of arguments for " + command;
    for (let i = 0; i < names.length; i++) {
        if (!new RegExp(patterns[names[i]]).test(String(args[i])))
            return "That isn't a valid " + names[i];
    }
    return "";
}

function withNote(notes, key, note) {
    return UqPage.withNote(notes, key, note);
}

function problemOf(result, what) {
    if (!result)
        return "bindaru gave no answer";
    if (result.error !== undefined)
        return cut(result.error, TEXT);
    return what + " gave an answer bindaru's page can't read";
}

/// A package list answer (`search`, `installed`) as {packages, problem}.
function packagesView(result) {
    if (isCancelled(result))
        return null;
    if (!result || result.error !== undefined || !Array.isArray(result.output))
        return { packages: [], problem: problemOf(result, "the package list") };
    const packages = [];
    // Every installed package is kept (filters run over all of them); the page shows 100 at once.
    for (const p of result.output.slice(0, 5000)) {
        if (!p || typeof p.name !== "string" || typeof p.version !== "string")
            continue;
        packages.push({
            name: cut(p.name, 100),
            version: cut(p.version, 60),
            repo: typeof p.repo === "string" ? cut(p.repo, 40) : "",
            aur: p.source === "aur",
            description: typeof p.description === "string" ? cut(p.description, LIMIT) : "",
            installed: p.installed === true,
            explicit: p.explicit !== false,
            risky: p.risky === true
        });
    }
    return { packages: packages, problem: "" };
}

/// Mark which search results are installed, from the installed list's names.
function markInstalled(results, installedNames) {
    const have = {};
    installedNames.forEach(n => { have[n] = true; });
    return results.map(p => Object.assign({}, p, { installed: p.installed || have[p.name] === true }));
}

function subtitleOf(p) {
    const bits = [p.version, p.aur ? "AUR" : p.repo];
    if (p.description !== "")
        bits.push(p.description);
    return bits.join(" · ");
}

/// `review --aur --json` as {name, hash, findings, worst, problem}. A bad answer has no hash,
/// so the page cannot offer to install from it.
function reviewView(result, name) {
    const bad = msg => ({ name: name, hash: "", findings: [], worst: "", problem: msg });
    if (isCancelled(result))
        return null;
    if (!result || result.error !== undefined)
        return bad(problemOf(result, "the review"));
    const out = result.output;
    if (!out || typeof out.hash !== "string" || !/^[0-9a-f]{64}$/.test(out.hash) || !out.review)
        return bad("bindaru's review could not be read");
    const findings = Array.isArray(out.review.findings) ? out.review.findings.slice(0, 50).map(f => ({
        severity: f.severity === "danger" || f.severity === "warn" ? f.severity : "info",
        line: typeof f.line === "number" ? f.line : 0,
        text: cut(f.text || "", LIMIT),
        snippet: cut(f.snippet || "", LIMIT)
    })) : [];
    const worst = findings.some(f => f.severity === "danger") ? "danger" : findings.some(f => f.severity === "warn") ? "warn" : "";
    return { name: name, hash: out.hash, findings: findings, worst: worst, problem: "" };
}

function reviewHeadline(r) {
    if (r.worst === "danger")
        return "Read this carefully: it does things a build should not need to.";
    if (r.worst === "warn")
        return plural(r.findings.length, "thing", "things") + " worth a look before you build this.";
    return "Nothing flagged. A scan can't read for you: look at the recipe before you build it.";
}

// ---- progress

function startProgress(kind) {
    return { kind: kind, line: "", steps: [], done: false, failed: "", needsUpgrade: false };
}

/// Fold one ndjson event (`{"event":"step","id","state","detail"}`) into the progress state.
function reduce(state, ev) {
    // bindaru's plain reason for a failure; a system behind its package lists needs bindleUP.
    if (ev && typeof ev === "object" && ev.event === "failed")
        return Object.assign({}, state, { needsUpgrade: ev.needs_upgrade === true });
    if (!ev || typeof ev !== "object" || ev.event !== "step")
        return state;
    const next = Object.assign({}, state, { steps: state.steps.slice() });
    const id = typeof ev.id === "string" ? cut(ev.id, 80) : "";
    if (ev.state === "start") {
        next.steps.push({ id: id, state: "running" });
        next.line = "";
    } else if (ev.state === "output") {
        next.line = typeof ev.detail === "string" ? cut(ev.detail, LIMIT) : "";
    } else if (ev.state === "done") {
        next.steps = next.steps.map(s => s.id === id ? { id: id, state: "done" } : s);
    }
    return next;
}

function progressLine(state) {
    if (state.failed !== "")
        return state.failed;
    if (state.done)
        return "Finished.";
    const running = state.steps.filter(s => s.state === "running").length;
    return state.line !== "" ? state.line : (running > 0 ? "Working…" : "Starting…");
}

function fraction(state, totalSteps) {
    if (state.done)
        return 1;
    if (!totalSteps)
        return -1;
    return Math.min(1, state.steps.filter(s => s.state === "done").length / totalSteps);
}

/// Why a finished stream failed, "" when it didn't. A stream ends in `done` events for every
/// step; a refusal (bindaru's message) arrives as the result's error.
function streamProblem(state, result) {
    if (isCancelled(result))
        return "";
    if (result && result.error !== undefined)
        return cut(result.error, TEXT);
    return "";
}

// ---- settings

var CONFIG_WORDS = {
    view: ["list", "grid", "compact"],
    sort: ["name", "size", "version", "repo", "popularity"],
    group_by: ["none", "repo", "source"],
    density: ["comfortable", "compact"],
    search_in: ["name", "name-description"],
    start_filter: ["all", "installed", "repos", "aur"],
    scan_installs: ["off", "aur", "all"]
};
var CONFIG_FLAGS = ["aur_enabled", "aur_show_risky", "sort_descending", "show_inspector", "confirm_removals", "show_dependencies"];
var CONFIG_DEFAULTS = {
    aur_enabled: true, aur_show_risky: true, sort_descending: false, show_inspector: true,
    confirm_removals: true, show_dependencies: false, view: "list", sort: "name", group_by: "none",
    density: "comfortable", search_in: "name-description", start_filter: "installed", scan_installs: "aur"
};
/// The choices the page offers, as [words, names].
var CONFIG_CHOICES = {
    view: [["list", "grid", "compact"], ["List", "Grid", "Compact"]],
    density: [["comfortable", "compact"], ["Comfortable", "Compact"]],
    sort: [["name", "size", "version", "repo", "popularity"], ["Name", "Size", "Version", "Source", "Popularity"]],
    group_by: [["none", "repo", "source"], ["Nothing", "Repository", "Source (repositories or AUR)"]],
    start_filter: [["installed", "repos", "aur"], ["Installed software", "Browse the Arch repositories", "Browse the AUR"]],
    search_in: [["name", "name-description"], ["Names only", "Names and descriptions"]],
    scan_installs: [["off", "aur", "all"], ["Never", "AUR builds only", "Everything I install"]]
};

/// The settings that aren't at their default, {key: the default in words}, from configView's
/// answer: Settings marks their rows.
function changedRows(config) {
    return config && config.problem === "" ? UqPage.changedFrom(UqPage.asSettings(config.values, CONFIG_DEFAULTS), CONFIG_CHOICES) : {};
}

/// bindaru's settings as {values: {key: bool|word}, problem}; anything unknown or out of range
/// falls back to the default. aurEnabled and aurShowRisky stay for older callers.
function configView(result) {
    if (isCancelled(result))
        return null;
    const o = result && result.error === undefined && result.output && typeof result.output === "object" ? result.output : null;
    const values = Object.assign({}, CONFIG_DEFAULTS);
    if (o) {
        CONFIG_FLAGS.forEach(k => { if (typeof o[k] === "boolean") values[k] = o[k]; });
        Object.keys(CONFIG_WORDS).forEach(k => { if (CONFIG_WORDS[k].indexOf(o[k]) >= 0) values[k] = o[k]; });
    }
    return {
        values: values,
        aurEnabled: values.aur_enabled,
        aurShowRisky: values.aur_show_risky,
        problem: o ? "" : problemOf(result, "the settings")
    };
}

var OFFICIAL_OPTIONAL = ["multilib", "multilib-testing", "core-testing", "extra-testing"];

/// `bindaru repos list --json` as {repos: [{name, enabled, origin, switchable, removable, where}], problem}.
function reposView(result) {
    if (isCancelled(result))
        return null;
    if (!result || result.error !== undefined || !Array.isArray(result.output))
        return { repos: [], problem: problemOf(result, "the repositories") };
    const repos = [];
    result.output.slice(0, LIMIT).forEach(r => {
        if (!r || typeof r.name !== "string" || !new RegExp(REPO).test(r.name))
            return;
        const origin = r.origin === "added" || r.origin === "official" ? r.origin : "other";
        const server = Array.isArray(r.servers) && typeof r.servers[0] === "string" ? cut(r.servers[0], 120) : "";
        repos.push({
            name: r.name,
            enabled: r.enabled === true,
            origin: origin,
            switchable: origin === "official" && OFFICIAL_OPTIONAL.indexOf(r.name) >= 0,
            removable: origin === "added",
            where: origin === "official" ? "Part of Arch" : origin === "added" ? server : "Set up outside bindaru"
        });
    });
    return { repos: repos, problem: "" };
}
