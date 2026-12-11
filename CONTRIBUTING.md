# Contributing

Read [AGENTS.md](AGENTS.md) for the layout and the rules; the short version:

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
scripts/check-loc.sh          # source files stay within 400 lines
sh tests/gui/run.sh           # the window's tests (Arch, Qt 6 and Kirigami 6)
```

- Keep `bindaru-core` pure: only `sys.rs` and `foreign_sys.rs` in `bindaru-cli` start processes.
- Every package name that reaches argv goes through `names`.
- AUR builds never run as root, and no setting may turn the review gate off.
- bindaru never upgrades or updates the system; that is bindleUP's job (see the README).
- Try installs and removals with `--dry-run` first.

Security issues: see [SECURITY.md](SECURITY.md).
