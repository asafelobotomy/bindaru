.pragma library
// The "Apps from other distros" page's view of `bindaru open --json` and `bindaru box list --json`.
// Pure, so the window's tests can check it with canned replies.

function sourceLabel(m) {
    if (m.source === "repo")
        return "Arch repositories";
    if (m.source === "aur")
        return "AUR";
    return m.verified ? "Flathub, verified" : "Flathub";
}

function comparedText(c) {
    return c === "same" ? "Same version" : c === "newer" ? "Newer than the file" : c === "older" ? "Older than the file" : "";
}

function sizeText(mb) {
    return mb >= 1000 ? "about " + (mb / 1000).toFixed(1) + " GB" : "about " + mb + " MB";
}

function kindText(kind) {
    return kind === "rpm" ? ".rpm package for Fedora and openSUSE" : ".deb package for Debian and Ubuntu";
}

/// null when the reply isn't a usable `open` answer.
function view(out) {
    if (!out || typeof out !== "object" || !out.package)
        return null;
    const p = out.package;
    const box = out.box || {};
    const matches = (Array.isArray(out.matches) ? out.matches : []).map(m => ({
        source: String(m.source || ""),
        label: sourceLabel(m),
        name: String(m.name || ""),
        version: String(m.version || ""),
        compared: comparedText(m.compared),
        why: String(m.why || ""),
        installed: m.installed === true,
        risky: m.risky === true,
        verified: m.verified === true
    })).filter(m => m.name !== "");
    const findings = (Array.isArray(out.findings) ? out.findings : []).map(f => ({
        text: String(f.text || ""),
        where: f.source === "files" ? "its files" : String(f.source || "") + ", line " + f.line,
        tone: f.severity === "danger" ? "danger" : f.severity === "warn" ? "warn" : "neutral"
    }));
    return {
        file: String(out.file || ""),
        name: String(p.name || ""),
        version: String(p.version || ""),
        vendor: String(p.vendor || ""),
        summary: String(p.summary || ""),
        kind: kindText(out.kind),
        matches: matches,
        findings: findings,
        unreachable: Array.isArray(out.unreachable) ? out.unreachable.map(String) : [],
        inBox: out.installed_in_box ? String(out.installed_in_box.box_name || "") : "",
        boxLabel: String(box.label || ""),
        boxExists: box.exists === true,
        boxSize: sizeText(Number(box.first_size_mb || 0)),
        distrobox: box.distrobox === true
    };
}

function headline(v) {
    if (v.matches.length === 0)
        return "No Arch version of " + v.name + " was found. It can run in a container instead.";
    const m = v.matches[0];
    return "Get " + v.name + " for Arch: " + m.name + " from " + m.label + (m.compared !== "" ? " (" + m.compared.toLowerCase() + ")" : "") + ".";
}

function boxText(v) {
    const where = v.boxExists ? "uQ's " + v.boxLabel + " box" : "a new " + v.boxLabel + " box (" + v.boxSize + " the first time)";
    const extra = v.matches.length > 0 ? " Only worth it if you need this exact file." : "";
    return "Installs the file in " + where + ". The app shows in your app menu, and bindleUP keeps it updated when the vendor provides updates." + extra;
}

function appsView(r) {
    const list = r && Array.isArray(r.output) ? r.output : [];
    return list.map(a => ({
        name: String(a.package || ""),
        version: String(a.version || ""),
        box: String(a.box_name || ""),
        entries: Array.isArray(a.entries) ? a.entries.length : 0
    })).filter(a => a.name !== "");
}
