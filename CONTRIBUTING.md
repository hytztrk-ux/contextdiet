# Contributing to ContextDiet

Thanks for your interest! Issues and pull requests can be written in **English or Turkish**
(Türkçe ya da İngilizce yazabilirsiniz).

## Ground rules

- **Offline only.** ContextDiet must never open a network connection. Pull requests that add
  telemetry, update checks or any networking will not be merged.
- **Pure Rust.** Please do not add dependencies that need a C toolchain or system libraries. Keep
  the dependency list short; the binary ships inside the plugin and must stay under 3 MB.
- **Never touch user files beyond the documented ones.** ContextDiet only writes the project's
  `.claude/settings.local.json`, the profile (`.claude/contextdiet.local.json` or
  `.claude/contextdiet.json`), its backups in `.claude/contextdiet-backups/`, and its own files in
  the plugin data folder. It never moves, deletes, renames or edits a user's skills, plugins or
  `CLAUDE.md`. Every write is backed up first and atomic, and unknown keys are preserved.
- **Tests build their fixtures in code.** Create temporary directories and files inside the test
  (see `crates/contextdiet/tests/common/mod.rs`). Do not commit fixture trees, and never let a test
  touch the real home directory.
- **Be honest in docs.** Every estimated number is shown with `≈`. Say what ContextDiet cannot see
  or do. Do not add measured results, savings percentages or claims you have not measured.

## Development setup

You need Rust 1.88 or newer (`rustup update stable`). No system packages are required.

```sh
cargo build --workspace
cargo run -p contextdiet -- scan
```

To try the plugin itself, copy the binary to `plugin/bin/<os>-<arch>/contextdiet` and run
`claude --plugin-dir ./plugin`. Validate the manifests with `claude plugin validate ./plugin` and
`claude plugin validate .`.

## Before you open a pull request

Run the same checks as CI:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
sh -n plugin/bin/cdiet
```

### Tests

- Unit tests live next to the code (`#[cfg(test)]`).
- `crates/contextdiet/tests/` runs the real `contextdiet` binary end to end against fixtures built
  in temporary directories.
- Write the failing test first.

## Commit messages and changelog

Keep commits focused and describe *why* in the message body when it is not obvious. User-visible
changes should get a line in `CHANGELOG.md` under "Unreleased".

## Releasing (maintainers)

1. Update the version in `crates/contextdiet/Cargo.toml` and move "Unreleased" entries in
   `CHANGELOG.md` under the new version.
2. Tag the commit: `git tag v0.2.0 && git push --tags`.
3. The `release` workflow builds the five binaries (each must be at most 3 MB), writes them to
   `plugin/bin/<os>-<arch>/` on the `release` branch, which `/plugin install` uses, and attaches them
   to a GitHub release.

## License

By contributing you agree that your contributions are licensed under the [MIT License](LICENSE).
