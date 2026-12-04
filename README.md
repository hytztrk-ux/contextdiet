<p align="center">
  <img src="assets/banner.svg" alt="contextdiet: trim what Claude Code loads on every turn. Offline. Undoable." width="820">
</p>

<p align="center">
  Two plugins for Claude Code and the Claude app. In Claude Code, ContextDiet finds the skills, plugins, MCP servers and memory files you pay for on every turn, shows what a project does not need, and switches those off for that project, with a backup and an undo. In the Claude app, its companion skill reads a <code>/context</code> breakdown and tells you what to turn off and when to start a new chat.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/contextdiet/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/contextdiet/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Linux, macOS, Windows">
</p>

<p align="center">
  <b>English</b> · <a href="README.tr.md">Türkçe</a>
</p>

---

## Why

Everything Claude Code loads at the start of a session is sent again with every message: the name and
description of each skill, the skills inside each enabled plugin, your memory files (`CLAUDE.md`).
A PHP skill pack costs tokens in a Rust project, and a long conversation makes every following
message more expensive. ContextDiet measures that fixed cost, tells you what this project can do
without, turns it off only for this project, and reminds you to `/compact` at a sensible moment.

Nothing here is a promise of a specific saving: it depends entirely on what you have installed. See
[Measured results](#measured-results).

## Which one do I need?

This repository ships two plugins, because Claude Code and the Claude app (chat and Cowork) can run
different things.

| You use | Install | What it does |
|---------|---------|--------------|
| Claude Code (terminal, IDE extensions, desktop Code tab) | `contextdiet` | Measures the fixed load, turns items off per project with an undo, warns, and offers a status line. |
| The Claude app (chat and Cowork) | `contextdiet-app` | Explains a `/context` breakdown you paste and recommends what to turn off. You turn things off yourself. |

The main plugin does not work in the Claude app: it ships executables, and per Anthropic's
[platform support](https://claude.com/docs/plugins/platform-support) page a plugin with a top-level
`bin/` directory cannot be installed in chat or Cowork (and hooks are ignored in chat). That is why
the app companion is a separate, skill-only plugin. See [The Claude app companion](#the-claude-app-companion).

## Quick start

Inside Claude Code, two commands:

```
/plugin marketplace add hytztrk-ux/contextdiet
/plugin install contextdiet@contextdiet
```

Then, in the project you want to slim down:

```
/contextdiet
```

The plugin ships prebuilt binaries for Linux, macOS and Windows, so there is no download or build
step. ContextDiet's own command costs no tokens in the skill listing (it is hidden from the model
and only runs when you type it).

## The three steps

1. **Measure.** `/contextdiet` (the same as `/contextdiet scan`) lists the fixed per-turn load and
   what the rules recommend switching off for this project. It is read-only.
2. **Turn off.** `/contextdiet apply` shows the plan, asks for your yes, backs up your settings and
   writes the change. Run `/reload-plugins` or start a new session for it to take effect.
3. **See the difference.** Run `/contextdiet` again to see the new fixed load, and check what Claude
   Code really loaded with `/context`. ContextDiet cannot see that itself, see
   [What it cannot do](#what-contextdiet-cannot-do-or-see).

Example `scan` output. It was produced by the built binary against a small throwaway fixture (four
plugins, one skill, two MCP servers and a `CLAUDE.md` in a Rust project), so the numbers are tiny and
say nothing about a real setup:

```text
ContextDiet scan
Fixed load on every turn: ≈1014 tokens

By kind
  Plugins: 4 (≈198 tokens)
  Skills: 1 (≈22 tokens)
  MCP servers: 2 (≈0 tokens)
  Memory files: 1 (≈794 tokens)

Top 5 by size
  1. CLAUDE.md (memory file) ≈794 tokens
  2. laravel-kit (plugin) ≈81 tokens
  3. wordpress-tools (plugin) ≈61 tokens
  4. rust-helper (plugin) ≈32 tokens
  5. swift-ui (plugin) ≈24 tokens

Recommended to disable
  - laravel-kit (plugin): is about php, which this project does not use [≈81 tokens]
  - wordpress-tools (plugin): is about php, which this project does not use [≈61 tokens]
  - swift-ui (plugin): is about swift, which this project does not use [≈24 tokens]
  Not sure about: 3

Note: MCP tool definitions are not measured: Claude Code usually loads them on demand through tool search, and their size is unknown without running the server.
Total savings: ≈166 tokens. Run `/contextdiet apply` to apply the recommendations.
```

Every estimated number carries a `≈`. Items that cannot be switched off from settings are listed
separately and are not counted in the savings.

## Commands

| Command | |
|---------|---|
| `/contextdiet` or `/contextdiet scan` | Measure the fixed load and show recommendations. Read-only. |
| `/contextdiet apply` | Show the plan (dry run), ask, then write it. Only after a clear yes. |
| `/contextdiet undo` | Restore the settings from before the last `apply`. |
| `/contextdiet profile [--redo] [--share]` | Decide the items the rules are unsure about, once per project, with a helper agent. `--redo` decides again, `--share` writes `.claude/contextdiet.json` for the team instead of the local file. |
| `/contextdiet settings [KEY [VALUE]]` | Show or change the settings below. |
| `/contextdiet status` | Explains the status line and shows the snippet to add by hand. Changes nothing. |

The same binary can be used from a terminal, through the launcher or directly:

```sh
contextdiet scan [--project DIR] [--json]
contextdiet apply [--project DIR] [--dry-run] [--yes] [--only ID,ID]
contextdiet undo [--project DIR]
contextdiet config get [KEY]
contextdiet config set KEY VALUE
contextdiet profile candidates [--project DIR]
contextdiet profile save --model NAME [--share] [--project DIR]    # decisions JSON on stdin
contextdiet statusline                                             # status-line JSON on stdin
```

`apply` without `--yes` prints the plan and exits with code 3; `--dry-run` exits with 0.

### The profile

For items the rules cannot decide, `/contextdiet profile` asks a helper agent (model from the
`profile_model` setting, `sonnet` by default) once, shows you its keep/off table, and saves your
approved decisions in `.claude/contextdiet.local.json`. The profile only decides the undecided items;
it never overrides a rule, and items that cannot be switched off stay untouched. After that, results
are the same on every run, whichever model made the decisions.

## Warnings

Warnings are kept rare on purpose. They are written by the hooks, not by the model, and the hooks
deliver them through Claude Code's user-facing `systemMessage` field, which is meant for you, not for
the model. The status line below is the one channel that is guaranteed not to enter the model's
context.

- **Session start.** When this project could save at least `warn_min_savings` tokens per turn, one
  line says so, at most once a day per project (again if the recommendations change). It mentions how
  many new items appeared since last time.
- **Compact.** After a response, once the context is at `compact_threshold` percent (default 60), one
  line says that `/compact` now makes every following message cheaper, once per session. Also once
  per session, when a task looks finished (all todos completed, a commit or PR created, or a test run
  passed) and the context is at least `task_done_min` percent, it suggests a good moment to
  `/compact`.

Both are delivered through the hook `systemMessage` field. Where and whether Claude Code shows that
field depends on the Claude Code version, and we have not yet confirmed it for these two events on a
real session. The optional status line below does not depend on it.

### Optional status line

`contextdiet statusline` prints one short line from the status-line JSON Claude Code gives it:

```
ctx 43% · fixed ≈12.4k
```

`ctx` is the context fill (total input tokens over the context window size), `fixed` is the fixed
per-turn load of the current project. When the fill reaches `compact_threshold`, ` · /compact` is
appended. It reads no transcript and the model never sees it, so it is the guaranteed zero-token
channel for the compact reminder.

Claude Code plugins cannot ship a status line, so it is a setting you add yourself. `/contextdiet
status` shows the snippet; this is its shape (back up `~/.claude/settings.json` first, and use forward
slashes on Windows):

```json
"statusLine": { "type": "command", "command": "sh \"<plugin root>/bin/cdiet\" statusline" }
```

ContextDiet changes your `settings.json` only if you clearly ask it to, after a backup, and never
replaces an existing `statusLine` without asking.

## Settings

Stored in `~/.claude/contextdiet` (`config.json`), the same folder for hooks and commands (`$CLAUDE_CONFIG_DIR/contextdiet` if you set that variable). Change with `/contextdiet settings KEY VALUE`.

| Key | Default | Meaning |
|-----|---------|---------|
| `compact_threshold` | `60` | Context fill in percent (10 to 95) at which the compact warning and the status line's `/compact` appear |
| `task_done_min` | `25` | Lowest context fill in percent (0 to 95) for the "task finished" suggestion |
| `warn_min_savings` | `2000` | Lowest possible saving in tokens per turn before the session-start line appears |
| `profile_model` | `sonnet` | Model alias for the profile agent: `haiku`, `sonnet`, `opus` or `fable` |
| `context_window` | `200000` | Context window size in tokens (50000 to 2000000) used when computing fill from the transcript |
| `lang` | `auto` | `en`, `tr`, or `auto` (the `CONTEXTDIET_LANG` variable, then the system locale) |

## How the numbers are estimated

- A token estimate is `ceil(characters / 3.5)`, counting Unicode characters. It is a rule of thumb,
  not a tokenizer, and it is the same for every item, which is why every figure is shown with `≈`.
- For skills, only the text Claude Code puts in the skill listing (name and description) is counted.
  A plugin is the sum of the skills inside it. Memory files such as `CLAUDE.md` are counted by their
  whole text.
- The fixed load is the sum for enabled plugins, skills that do not belong to a plugin, and memory
  files. Skills inside a plugin are never counted twice.
- Context fill for the compact warnings is the input, cache and output tokens of the latest response
  in the session transcript, divided by the context window size the status line last reported (the
  `context_window` setting until then). The warning names the window it assumed, for example "≈60%
  of 200k". The status line uses the numbers Claude Code gives it directly.
- Plugin commands, agents and hook output are not counted, so the fixed load is somewhat
  understated.
- Recommendations come from the project itself (programming languages and manifest files such as
  `Cargo.toml` or `composer.json`) and simple whole-word rules over names and descriptions. They are
  suggestions: read the plan before you say yes.

## What ContextDiet cannot do or see

- **Plugin skills cannot be turned off one by one.** Claude Code's `skillOverrides` setting does not
  apply to skills that come from plugins. The only lever is disabling the whole plugin for this
  project, so that is what ContextDiet does.
- **MCP tool definitions are not measured.** Claude Code usually loads them on demand through tool
  search, and their size is unknown without running the server, so a connected server's real cost is
  not in the numbers. ContextDiet can switch off servers
  declared in the project's `.mcp.json`. It does not touch servers configured elsewhere (for example
  in `~/.claude.json`); use `/mcp` for those.
- **It cannot see what Claude Code actually loaded.** It reads settings and files, not Claude Code's
  memory. After `apply`, check with `/context`.
- **Plugins your organization requires cannot be turned off**, and ContextDiet leaves them alone.
- **Changes apply in a new session** or after `/reload-plugins`.
- **Windows needs Git for Windows.** The hooks and the launcher run through `sh`.
- Estimates, not measurements. Your real saving depends on your setup, and on a lean setup it can be
  small.

## The Claude app companion

`contextdiet-app` is a skill-only plugin for the Claude app (chat and Cowork). It has one skill,
`context-diet`, which:

- reads a `/context` breakdown that you paste,
- says what is re-read on every turn,
- lists what you can turn off, at most five suggestions, each with `≈` tokens per turn,
- says when to compact or start a new chat, and offers a short handoff note for the new chat.

**Install.**

- In the Claude app: Customize > Plugins, add the GitHub repository `hytztrk-ux/contextdiet` as a
  marketplace, then install `contextdiet-app`.
- In Claude Code: `/plugin install contextdiet-app@contextdiet`.

**Use.** Type `/context`, paste the output into the chat, and ask "what should I turn off?".

**Limits.**

- It runs only when you ask. It does not watch your session or warn you.
- It cannot turn anything off. It only recommends; you change the settings yourself.
- In the Claude app, plugins are added under Customize > Plugins and belong to your account, not to a
  project, so what you turn off there applies account-wide.
- It is new and has not been tested by real users yet. The maintainers have not verified the Claude
  app install path, so the steps above may differ in your version of the app.

## Measured results

These are the only measurements so far, taken on the maintainer's own machine on 4 December 2026.
They describe one setup and say nothing about yours.

- **Claude Code 2.1.332 on Windows, one Rust project.** The fixed skill and plugin listing load was
  ≈1,171 tokens per turn across 3 enabled plugins. 10 MCP servers were not measured. ContextDiet
  recommended nothing to turn off.
- **A `/context` breakdown of one long Claude app session (1M-context model).** 174.6k tokens per
  turn: system prompt 73.4k (42%), loaded MCP tool definitions 40.7k (23%), messages 39.4k (23%),
  skills 10.5k (6%, of which the maintainer's own plugins ≈5k), other system tools ≈10.5k (6%). A
  further ≈82k of tool definitions were deferred and not in context.

**Takeaway.** On this setup, skill listings were a small share. The large costs were the fixed system
prompt, the loaded tool definitions, and above all the number of turns in a long session, because
every turn re-reads everything. So the most useful parts of ContextDiet here are the compact and
new-chat reminders and seeing where the load is, not switching plugins off. Results on other setups
may differ; measure yours.

## Roadmap

Planned, not available yet. See
[the v0.2 design](docs/superpowers/specs/2026-12-04-contextdiet-v0.2-design.md).

- A usage breakdown from local session logs.
- Live session cost in the status line.
- Measurement of MCP tool definitions.

## How it works

```mermaid
flowchart LR
    S[settings, plugin cache,<br/>skills, .mcp.json, CLAUDE.md] --> B[contextdiet binary<br/>read-only scan]
    B --> R[report and rules]
    R -->|apply, after your yes| T[backup, then atomic write to<br/>.claude/settings.local.json]
    T -->|undo| S
    H[hooks: session start, stop] --> B
    L[status line] --> B
```

A single Rust binary, no network code, no dependencies outside Rust crates. The plugin is only a
thin wrapper: a command, two hooks, one helper agent, and a launcher script (`plugin/bin/cdiet`)
that starts the binary for your platform.

## Privacy and safety

- **Fully offline.** The binary never opens a network connection, and there is no telemetry.
- **It writes only a few files:** the project's `.claude/settings.local.json` (plugin `enabledPlugins`,
  skill `skillOverrides`, `disabledMcpjsonServers`), the profile in `.claude/contextdiet.local.json`
  (or `.claude/contextdiet.json` with `--share`), its backups in `.claude/contextdiet-backups/`, and
  its own small config and state files in `~/.claude/contextdiet`.
- **It never moves, deletes, renames or edits your skills, plugins or `CLAUDE.md`.**
- **Every settings write is backed up first** and is atomic (temporary file, then rename). The backups folder carries a `.gitignore` of `*`, because backups can hold secrets from your settings. Unknown keys in your
  settings file and their order are kept.
- **`/contextdiet undo` restores the file** from before the last apply. Backups are kept.

## Requirements

- Claude Code with plugin support.
- Linux (x64, arm64), macOS (Intel, Apple Silicon) or Windows (x64) with Git for Windows.
- To build from source: Rust 1.88 or newer.

## Building from source

```sh
git clone https://github.com/hytztrk-ux/contextdiet
cd contextdiet
cargo build --release
./target/release/contextdiet scan
```

To try the plugin from a checkout, copy the binary to `plugin/bin/<os>-<arch>/contextdiet`
(for example `linux-x64`, `macos-arm64`, `windows-x64`, with `.exe` on Windows) and start
`claude --plugin-dir ./plugin`. Release binaries are built by the `release` workflow for five
targets and published on the `release` branch, which is what `/plugin install` uses.

## Contributing

Bug reports, ideas and pull requests are welcome; please read [CONTRIBUTING.md](CONTRIBUTING.md)
first. Issues and pull requests can be written in English or Turkish.

## License

[MIT](LICENSE) © 2026 Hayati Öztürk

---

<p align="center"><sub>Built and maintained at <a href="https://nexnexus.com">NEXNEXUS</a>.</sub></p>
