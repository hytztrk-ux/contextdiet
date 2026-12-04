# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `contextdiet-app`: a skill-only companion plugin for the Claude app (chat and Cowork), listed in
  the marketplace next to `contextdiet`. Its `context-diet` skill reads a pasted `/context`
  breakdown and says what is re-read every turn, what can be turned off, and when to compact or
  start a new chat. It runs only when asked and cannot change settings. Not yet tested by real users.
- README (English and Turkish): a "Which one do I need?" table, a section on the Claude app
  companion, a "Roadmap" section, and the first measured results (one machine, 4 December 2026).

### Changed

- Marketplace descriptions now say which surface each plugin is for.

## [0.1.0] - Unreleased

First version, not yet released.

### Added

- `contextdiet scan`: inventory of skills, plugins, MCP servers and memory files with a token
  estimate (`ceil(chars / 3.5)`, every figure shown with `≈`), rule-based recommendations, text and
  `--json` output, English and Turkish.
- `contextdiet apply` and `undo`: per-project changes to `.claude/settings.local.json`
  (`enabledPlugins`, `skillOverrides`, `disabledMcpjsonServers`) with a plan, `--dry-run`, `--yes`,
  `--only`, a backup before every write, atomic writes and a restore on undo.
- `contextdiet profile candidates` and `profile save`: an optional per-project profile for the items
  the rules are unsure about, local or shared (`--share`).
- `contextdiet config get` and `config set`: `compact_threshold`, `task_done_min`,
  `warn_min_savings`, `context_window`, `profile_model`, `lang`.
- Hooks: a once-a-day session-start line when a project could save tokens, and compact reminders at
  `compact_threshold` and when a task looks finished.
- `contextdiet statusline`: one line for Claude Code's `statusLine` setting, for example
  `ctx 43% · fixed ≈12.4k`, with ` · /compact` at the threshold. Reads no transcript.
- Claude Code plugin and marketplace manifests: the `/contextdiet` command (hidden from the model),
  the profile agent, the hooks and the `cdiet` launcher.
- CI for Linux, Windows and macOS and a tag-triggered release workflow that builds the five platform
  binaries (each at most 3 MB) and publishes the plugin tree on the `release` branch.
- README in English and Turkish.

[Unreleased]: https://github.com/hytztrk-ux/contextdiet/commits/main
