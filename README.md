# bindaru

A pacman and AUR package store for [uQ](https://github.com/asafelobotomy/uq). bindaru is the store:
browse, install and remove single packages. It is one of three tools that share the work and never
do each other's:

| Tool | Its job | Never does |
|---|---|---|
| [Bindle](https://github.com/asafelobotomy/bindle) | Sets a system up: curated modules (apps with their settings, drivers, services), snapshots and undo, What's new | Browse or remove single packages |
| bindleUP (`bindleup`, part of Bindle) | Updates everything in one run: Arch news, packages, the AUR, Flatpak, firmware, leftovers | Install something new you didn't have |
| bindaru | The store: find, install and remove any package from the repositories and the AUR, manage repositories | Upgrade the system, or update a package |

How they meet: bindaru never upgrades. When the package lists are newer than the system (after a
repository change, or an interrupted upgrade), it refuses to install and sends you to bindleUP,
because installing then would mix old and new packages. What an AUR build needed is installed as a
dependency, so bindleUP clears it with the other leftovers. What you remove here stays removed:
Bindle notes it as your choice and neither reports it missing nor brings it back. bindaru's helper
takes the lock Bindle's helper holds, so the two never change packages at the same time: whichever
started second says the other is at work. bindleUP updates the AUR packages installed here even
without paru or yay (it builds them the way bindaru does). bindaru will not remove `base` or the only
kernel, and before it removes `uq`, `bindle`, `oysterav` or itself the confirmation says what goes with it. A package pacman holds (`HoldPkg`: pacman, glibc, and oysterAV once Bindle set it up) goes only after you type its name: `bindaru remove NAME --type-name NAME`. The full map is in
Bindle's [docs/FAMILY.md](https://github.com/asafelobotomy/bindle/blob/main/docs/FAMILY.md).

## Install

From the AUR: `bindaru-bin` (the release build) or `bindaru` (builds from source), for example
`paru -S bindaru-bin`. To build it yourself on Arch (Qt 6 and Kirigami 6 needed):

```
cargo build --release --workspace && sudo scripts/install-files.sh
```

## Usage

`bindaru-gui` opens the window (also in the app menu); `bindaru --help` lists the commands. Examples
are under Status below.

## Design (decided 2026-11-16)

- Own repo, Rust core, GUI with cxx-qt and Kirigami reading uQ's theme tokens.
- Root only through its own `pkexec bindaru helper` with a polkit action. AUR builds
  always run as you; the helper only runs `pacman -U` on the result.
- **AUR review gate:** every AUR install here shows the PKGBUILD, a scan for risky patterns, and
  trust signals (maintainer, votes, orphan, out of date). The user must confirm. There is no
  setting that turns the gate off. Updates are bindleUP's and are not reviewed there (it asks
  nothing, by design); to read a newer recipe first, install the package again here.
- **One password per action.** Every root step of an install goes through the helper, the
  packages an AUR build needs included, so nothing depends on `sudo` having a terminal.
- uQ app contract: `config show|set`, `--dry-run --json`, `--ndjson`, and a uQ Settings page
  (`uq_api` 3) with Browse, Installed, Repositories, Scan and Settings tabs.

## Status

v0.1.24: the `bindaru` command (search, info, installed, review, install, remove, repos, scan, config,
open, flatpak, box),
the root helper (`pkexec bindaru helper`, polkit action in `packaging/polkit/`), the window
(`bindaru-gui`: sidebar, header search, list/grid/compact view, inspector, repositories, scan and
settings pages; Kirigami 6, coloured by uQ's theme tokens when uQ is running) and the uQ Settings page.
AUR installs stop at the review step until you pass `--ack <hash>` from `bindaru review --aur <pkg>`
(or type the package name on a terminal). When pacman fails, bindaru says why in plain words instead
of pacman's "Errors occurred, no packages were upgraded." (with `--ndjson`, a `failed` event carries
the reason); package lists older than the mirrors mean a full upgrade, so the window offers bindleUP.
Opening bindaru while its window is already open brings that window forward instead of opening a
second one, so two windows can't start two pacman transactions.
`bindaru-gui --remove NAME` opens at that installed package and asks to remove it (uQ's app menu
sends "Uninstall…" here); it always asks, even with "Ask before removing" off, and a window that
is already open takes the request.

**Apps from other distros (0.1.24).** Opening a `.deb` or `.rpm` (double-click, or **Other distros**
in the sidebar) never converts it. bindaru reads the package, then looks for the same app for Arch:
the Arch repositories first, then the AUR, then verified Flathub apps, matched by name and home page
and marked same, newer or older version. It also lists what the vendor's install scripts would do as
root (setuid helpers, adding an apt source, services, udev rules). With no equivalent, **Install in a
container** puts it in uQ's own Distrobox box for its family (`uq-ubuntu` for .deb, `uq-fedora` for
.rpm; rootless Podman), scanned by oysterAV first, and adds its apps to the menu. uQ's app menu
"Uninstall…" removes it again (the box goes with its last app), and bindleUP's Container apps step
updates the boxes (`bindaru box updates` / `box upgrade`).

```
bindaru open ~/Downloads/google-chrome-stable_current_amd64.deb
bindaru box install ~/Downloads/some-app.deb
bindaru box list
bindaru box remove some-app
```

The window needs Qt 6 and Kirigami 6, so it builds on Arch:
`cargo build --release --workspace`.

The window's sidebar has three groups: **On this computer** (Installed; the header search filters it),
**Find new software** (All sources, Arch repositories, The AUR; the header search asks them, and
the list stays empty until you search) and **Manage** (Software sources, Scan with oysterAV, Settings).
Thumbnails come from `bindaru icons` (the package's `.desktop` icon, else AppStream's cached icon,
else an icon named like the package); the inspector lists dependencies by kind: needs, optional,
to build (AUR), needed by, optional for.

```
bindaru search firefox
bindaru install --aur paru-bin --dry-run --json
bindaru review PKGBUILD --old PKGBUILD.installed
bindaru config set aur_enabled false
```

## Settings, repositories and oysterAV

- `bindaru config show|set`: AUR switches, how the list looks (`view`, `sort`, `sort_descending`, `group_by`, `density`, `show_inspector`, `search_in`, `start_filter`), behaviour, and `scan_installs` (`off`, `aur`, `all`).
- `bindaru repos list|add|remove|official`: switch multilib and the testing repos, add a repository (HTTPS, signatures required, optional `--key <40-digit fingerprint>`), remove one you added. pacman.conf is backed up first and checked with `pacman-conf` before it is replaced. multilib stays on while packages from it are installed. Run bindleUP afterwards for a full upgrade; until then bindaru won't install over waiting updates.
- `bindaru scan <pkg...>|--aur|--all`: hands the files packages installed to oysterAV (`oyst-cli scan --ndjson`). With `scan_installs` set, new installs are scanned automatically.
