# Agent notes for bindaru

| Path | What |
|---|---|
| `crates/bindaru-core` | pure: `parse` (pacman text), `aur` (RPC + trust flags), `review` (PKGBUILD scan + diff), `plan` (steps, who runs them), `config` (bool and word keys, validated), `names`, `repos` (pacman.conf reading, official toggles, bindaru's HTTPS+signed drop-in), `scan` (oysterAV batches), `protocol` (helper requests), `guard` (what bindaru refuses: partial upgrades, switching off a repository in use; what a recipe needs to build), `foreign` (.deb/.rpm reading, install-script findings, Arch/AUR/Flathub matching, `boxes`: uQ's Distrobox boxes as argv lists) |
| `crates/bindaru-cli` | `bindaru` binary; `sys.rs` and `foreign_sys.rs` (bsdtar, rpm, curl, distrobox, oyst-cli) are the only files that start processes. `foreign_cmd.rs`: `open`, `flatpak`, `box …`; box commands run as the user, never through the helper |

Family: Bindle sets a system up, bindleUP updates it, bindaru installs and removes single packages
(Bindle's docs/FAMILY.md). bindaru never upgrades or updates: `guard` refuses an install while
`pacman -Qu` lists waiting upgrades and points to bindleUP; no `-Syu`, no update command, no setting
about updates. Build dependencies go through the helper `--asdeps` (bindleUP removes leftovers).

Rules: keep `bindaru-core` pure; every name reaching argv goes through `names`; AUR builds never run as
root; no setting may disable the review gate; keep files under ~400 lines. Verify: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.

Repos rule: bindaru only edits pacman.conf to (un)comment multilib/testing and to add one Include line; added repos live in `/etc/pacman.d/bindaru-repos.conf`, HTTPS only, `SigLevel = Required DatabaseRequired`. Trusting a key needs a full 40-digit fingerprint and its own plan step.
