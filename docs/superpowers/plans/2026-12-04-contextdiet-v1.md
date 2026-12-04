# ContextDiet v1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Claude Code plugin that measures the fixed per-turn token load of installed skills, plugins and MCP servers, turns off what a project does not need (with backup/undo), shows the before/after difference, and warns at session start and when a long session should be compacted.

**Architecture:** One offline, pure-Rust binary (`contextdiet`) does all measuring, deciding by rules, writing and warning at zero token cost. A thin Claude Code plugin (slash command, hooks, one optional profile agent) ships the prebuilt binaries and calls them. State that must survive plugin updates lives in `${CLAUDE_PLUGIN_DATA}`; project changes go only to the project's `.claude/settings.local.json`.

**Tech Stack:** Rust 1.88+ (edition 2024), `serde`, `serde_json` (feature `preserve_order`), `clap` (derive). No C dependencies, no network crates. GitHub Actions for CI and cross-builds.

**Spec:** `docs/superpowers/specs/2026-12-04-contextdiet-design.md` (Turkish). Executors read both.

**Notes file (shared state for all workers):** `docs/NOTES.md` — decisions, verified facts, commands, gotchas, current status. Read it first, update it before handing back.

## Global Constraints

- Install is plugin-only: `/plugin marketplace add hytztrk-ux/contextdiet` then `/plugin install contextdiet`. No separate download or installer.
- The binary never opens a network connection and sends no telemetry.
- Never move, delete, rename or edit a user's skill/plugin/CLAUDE.md files. The only files written are: the project's `.claude/settings.local.json`, the project's `.claude/contextdiet.local.json` (or `.claude/contextdiet.json` with `--share`), backups next to them, and files under `${CLAUDE_PLUGIN_DATA}`.
- Every write to a settings file is preceded by a backup and is atomic (write temp file, rename). Unknown keys and key order in existing JSON are preserved.
- Plugin idle cost ≤ ~100 tokens: the command is not model-invocable (`disable-model-invocation: true` or the equivalent verified in Task 0).
- Every estimated number is printed with `≈`. Items that cannot be turned off through Claude Code settings are shown as "cannot be disabled in this project" and excluded from savings totals.
- Warnings: session-start warning at most once per day per project; compact warnings at most once per session per trigger. Warnings are user-visible only and add nothing to the model context.
- Defaults (all user-changeable): compact threshold `60` percent; "task finished" suggestion suppressed below `25` percent; profile model `sonnet` (aliases only: `haiku`, `sonnet`, `opus`, `fable`; never a pinned version).
- Targets: Windows x64, macOS x64 + arm64, Linux x64 + arm64.
- Output language: English by default, Turkish when the system locale is `tr*`. README in English (`README.md`) and Turkish (`README.tr.md`). License MIT.
- Token estimate: `estimate_tokens(text) = ceil(chars / 3.5)` where `chars` is the count of Unicode scalar values.
- Commit messages end with the attribution lines from `docs/NOTES.md`.

## Review Focus

1. A settings file that is malformed JSON (or empty, or has a UTF-8 BOM): `scan` reports it and continues; `apply` refuses to write that file and says why. Never overwrite a file that failed to parse. (Task 2, Task 5)
2. No `~/.claude` directory, or a project with no `.claude` directory: `scan` prints an empty report with exit code 0; `apply` creates `.claude/` only when it has something to write. (Task 3, Task 5)
3. Windows paths with spaces and non-ASCII characters in the home or project path (e.g. `C:\Users\Öztürk\My Project`): all commands and the hook launcher work. (Task 1, Task 8)
4. A very large transcript file (hundreds of MB): the hook reads only the tail and returns in under 200 ms. (Task 7)
5. Two sessions in the same project running hooks at once: state files are written atomically; a lost race means at worst one duplicate warning, never a corrupt file. (Task 6)

---

## File Structure

```
.claude-plugin/marketplace.json        marketplace manifest (repo is the marketplace)
plugin/.claude-plugin/plugin.json      plugin manifest
plugin/commands/contextdiet.md         /contextdiet [scan|apply|undo|profile|settings|status]
plugin/agents/profile-advisor.md       optional profile agent
plugin/hooks/hooks.json                SessionStart + Stop hooks
plugin/bin/                            launcher + prebuilt binaries (filled by release CI)
crates/contextdiet/src/
  main.rs        clap CLI, dispatch only
  paths.rs       locate Claude config dirs and project root
  estimate.rs    estimate_tokens
  jsonfile.rs    read (BOM-tolerant) / atomic write / backup of JSON files
  settings.rs    load settings sources, merge enabledPlugins by precedence
  inventory.rs   discover skills, plugins, MCP servers, CLAUDE.md files
  rules.rs       project detection and rule-based recommendations
  report.rs      text + JSON rendering, i18n strings (en, tr)
  apply.rs       plan, write, backup, undo
  state.rs       per-project state under the plugin data dir
  config.rs      user config (threshold, model, language)
  transcript.rs  context usage from the session transcript tail
  hook.rs        session-start and stop hook entry points
crates/contextdiet/tests/               integration tests (run the real binary on temp dirs)
docs/NOTES.md
```

---

### Task 0: Verify Claude Code facts and record them

No code. One researcher (web access) reads the current Claude Code docs at `https://code.claude.com/docs/` (index: `https://code.claude.com/docs/llms.txt`) and writes `docs/NOTES.md`.

**Produces:** `docs/NOTES.md` with a `## Facts` section, each fact numbered, with the source URL and an exact example copied from the docs:

- F1 Plugin manifest (`plugin.json`) and marketplace manifest (`marketplace.json`) required fields; how a marketplace entry points at a subdirectory (`./plugin`) and at a git ref/branch.
- F2 How a plugin command/skill is kept out of the model's skill listing (exact frontmatter key) and how it receives arguments.
- F3 Hook configuration in a plugin (`hooks/hooks.json` shape), available events (SessionStart, Stop, UserPromptSubmit), the JSON a hook receives on stdin (fields incl. `transcript_path`, `cwd`, `session_id`), and how a hook shows a message to the user **without** adding it to model context (exact output field). If no such field exists for an event, say so.
- F4 How a hook command locates files (`${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`) and which shell runs hook commands on Windows, macOS, Linux. From this, recommend the launcher design for picking the OS/arch binary without Node or Python.
- F5 Settings: file locations, `enabledPlugins` key format and precedence, `skillOverrides` exact shape and values, the keys that enable/disable MCP servers per project, managed settings location per OS.
- F6 On-disk layout: `~/.claude/plugins/installed_plugins.json` schema, `cache/`, `synced/`, where a plugin's skills/commands/agents/MCP declarations live, skill `SKILL.md` frontmatter, `~/.claude.json` MCP section, `.mcp.json`.
- F7 Transcript file format: where token usage appears per assistant message and how to derive current context fill and the context window size.
- F8 Agent definition frontmatter (`model:` aliases) and whether a command can pass a model choice to an agent at call time.
- F9 Whether a plugin may ship a status line, and the `statusLine` settings shape.

- [ ] **Step 1:** Research F1–F9; write `docs/NOTES.md` (also sections `## Decisions`, `## Commands`, `## Gotchas`, `## Status`, and the commit attribution lines).
- [ ] **Step 2:** Mark any fact that could not be verified as `UNVERIFIED` with what was tried. Do not guess.
- [ ] **Step 3:** Commit `docs: add verified Claude Code facts`.

Later tasks cite facts as `F<n>`. Where a fact is `UNVERIFIED`, the task's implementer stops and reports instead of inventing a format.

---

### Task 1: Crate scaffold, paths, token estimate

**Files:** Create `Cargo.toml` (workspace), `rustfmt.toml`, `.gitignore`, `crates/contextdiet/Cargo.toml`, `src/main.rs`, `src/paths.rs`, `src/estimate.rs`.

**Produces:**
- `estimate::estimate_tokens(text: &str) -> u64`
- `paths::ClaudePaths { user_dir: PathBuf, project_dir: PathBuf }`
- `paths::ClaudePaths::discover(project: Option<&Path>) -> ClaudePaths` — `user_dir` is `$CLAUDE_CONFIG_DIR` if set, else `<home>/.claude`; `project_dir` is the given path or the current dir.
- CLI skeleton: `contextdiet --version`, subcommands `scan`, `apply`, `undo`, `config`, `hook` (unimplemented ones exit 2 with "not implemented").

- [ ] **Step 1: Failing tests** in `estimate.rs`:
```rust
#[test] fn empty_is_zero() { assert_eq!(estimate_tokens(""), 0); }
#[test] fn rounds_up() { assert_eq!(estimate_tokens("abcdefg"), 2); assert_eq!(estimate_tokens("abcdefgh"), 3); }
#[test] fn counts_chars_not_bytes() { assert_eq!(estimate_tokens("ğüşiöçı"), 2); }
```
and in `paths.rs`: `discover` honours `CLAUDE_CONFIG_DIR`, and a project path containing spaces and `Ö` round-trips unchanged.
- [ ] **Step 2:** `cargo test` → FAIL (unresolved names).
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` → PASS.
- [ ] **Step 5:** Commit `feat: scaffold crate with paths and token estimate`.

---

### Task 2: JSON file handling and settings merge

**Files:** Create `src/jsonfile.rs`, `src/settings.rs`.

**Consumes:** `ClaudePaths`; F5.

**Produces:**
- `jsonfile::read(path) -> Result<Option<serde_json::Value>, JsonError>` — `Ok(None)` when the file does not exist; strips a UTF-8 BOM; `JsonError::Malformed { path, message }` on parse failure.
- `jsonfile::write_atomic(path, &Value) -> io::Result<()>` — pretty JSON, trailing newline, temp file + rename, creates parent dirs.
- `jsonfile::backup(path, backups_dir) -> io::Result<Option<PathBuf>>` — copies to `<backups_dir>/<file name>.<unix millis>.bak`; `None` if the source does not exist.
- `settings::Source { User, Project, Local }` (precedence low→high) and `settings::Settings::load(&ClaudePaths) -> Settings` holding, per source, the parsed value or the parse error.
- `settings::Settings::plugin_enabled(&self, plugin_id: &str) -> Option<(bool, Source)>` — value from the highest-precedence source that mentions the id.
- `settings::Settings::problems(&self) -> Vec<JsonError>`.

- [ ] **Step 1: Failing tests:** precedence (`user:true, local:false` → `Some((false, Local))`; only user mentions it → `Some((true, User))`; none → `None`); BOM file parses; malformed file yields a problem and does not panic; `write_atomic` preserves the key order of a value read from disk and keeps unknown keys.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** fmt + clippy + test → PASS.
- [ ] **Step 5:** Commit `feat: settings loading with precedence and safe JSON io`.

---

### Task 3: Inventory

**Files:** Create `src/inventory.rs`; fixtures built in code under `tests/common/mod.rs` (temp dirs; no committed fixture trees).

**Consumes:** `ClaudePaths`, `Settings`, `estimate_tokens`; F5, F6.

**Produces:**
```rust
pub enum Kind { Skill, Plugin, McpServer, MemoryFile }
pub enum Origin { User, Project, Plugin(String /* plugin id */) }
pub enum Toggle { PluginSetting, SkillOverride, McpSetting, None } // how it can be turned off for this project
pub struct Item {
    pub id: String,            // stable id, e.g. "plugin:name@marketplace", "skill:name", "mcp:name"
    pub kind: Kind,
    pub name: String,
    pub origin: Origin,
    pub enabled: bool,         // effective state for this project
    pub fixed_tokens: u64,     // ≈ tokens paid every turn (listing text / file text); 0 if deferred or unknown
    pub deferred: bool,        // MCP tools deferred by tool search
    pub toggle: Toggle,
    pub locked: bool,          // forced by managed settings
    pub children: Vec<String>, // for a plugin: ids of its skills
}
pub fn collect(paths: &ClaudePaths, settings: &Settings) -> Vec<Item>
```
A skill's `fixed_tokens` is `estimate_tokens(name + description)` from its frontmatter. A plugin's `fixed_tokens` is the sum of its model-invocable skills. A memory file's is its full text.

- [ ] **Step 1: Failing tests:** user skill discovered with correct tokens; plugin with two skills sums them and lists children; a plugin disabled in local settings has `enabled == false`; a skill marked non-model-invocable (F2) counts 0; missing `~/.claude` → empty vec; a skill file with broken frontmatter is skipped, not fatal.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement using the layouts in F6 (minimal hand-written frontmatter parser: `name`, `description`, the F2 key; multi-line and quoted values supported).
- [ ] **Step 4:** fmt + clippy + test → PASS.
- [ ] **Step 5:** Commit `feat: inventory of skills, plugins, MCP servers and memory files`.

---

### Task 4: Rules, report, `scan`

**Files:** Create `src/rules.rs`, `src/report.rs`; modify `src/main.rs`; test `tests/scan.rs`.

**Consumes:** `Item`, `collect`.

**Produces:**
- `rules::ProjectTraits { languages: BTreeSet<String>, markers: BTreeSet<String> }`, `rules::detect(project_dir) -> ProjectTraits` — from manifest files in the project root and one level down (`Cargo.toml`→rust, `package.json`→javascript, `tsconfig.json`→typescript, `pyproject.toml`/`requirements.txt`→python, `composer.json`→php, `go.mod`→go, `*.csproj`→dotnet, `pom.xml`/`build.gradle`→java, `Package.swift`→swift).
- `rules::Verdict { Keep, Disable, Unsure }` and `rules::recommend(item: &Item, traits: &ProjectTraits) -> (Verdict, &'static str /* reason key */)`. Rule: an item whose name/description names a language or tool family absent from `traits` → `Disable`; one that names a present language → `Keep`; everything else → `Unsure`. `locked` or `Toggle::None` items are never `Disable`.
- `report::Report { total_fixed: u64, by_kind, top: Vec<Item> /* top 5 */, recommendations, savings: u64, problems }`, `report::build(...)`, `report::render_text(&Report, Lang) -> String`, `report::render_json(&Report) -> String`.
- CLI: `contextdiet scan [--project DIR] [--json]`, exit 0.

- [ ] **Step 1: Failing tests:** in a temp home with a `rust-*` plugin and a `php-*` plugin and a project containing `Cargo.toml`: php plugin → `Disable`, rust plugin → `Keep`; `savings` equals the php plugin's `fixed_tokens`; text output contains `≈` before every token number and lists at most 5 top items; `--json` parses and has `total_fixed`; an item with `Toggle::None` appears under "cannot be disabled in this project" and is not in `savings`; a malformed settings file is listed under problems.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement. Text strings in a small `Lang { En, Tr }` table; language from `CONTEXTDIET_LANG`, else locale env vars.
- [ ] **Step 4:** fmt + clippy + test → PASS.
- [ ] **Step 5:** Commit `feat: scan report with rule-based recommendations`.

---

### Task 5: `apply` and `undo`

**Files:** Create `src/apply.rs`; modify `src/main.rs`; test `tests/apply_undo.rs`.

**Consumes:** `Report`, `jsonfile`, `Settings`; F5.

**Produces:**
- `apply::Change { item_id: String, setting_path: Vec<String>, new_value: Value }`, `apply::plan(&Report, only: Option<&[String]>) -> Vec<Change>`.
- `apply::execute(paths, &[Change]) -> Result<Applied, ApplyError>` where `Applied { backup: Option<PathBuf>, before: u64, after: u64 }`; writes only `.claude/settings.local.json`; backups go to `.claude/contextdiet-backups/`.
- `apply::undo(paths) -> Result<UndoResult, ApplyError>` — restores the newest backup; if the file did not exist before apply, removes the keys ContextDiet added (recorded in `.claude/contextdiet-backups/last-apply.json`) and deletes the file if it becomes `{}`.
- CLI: `contextdiet apply [--project DIR] [--dry-run] [--yes] [--only ID,ID]` (without `--yes` prints the plan and exits 3), `contextdiet undo`.

- [ ] **Step 1: Failing tests:** `--dry-run` writes nothing; apply on a project without `.claude/` creates the file with only the planned keys; apply on an existing file keeps unrelated keys and their order; a backup exists and equals the pre-apply bytes; `after < before` and `before - after == savings`; `undo` restores byte-identical content; undo after first-ever apply leaves no settings file; a malformed `settings.local.json` → `ApplyError::Malformed`, file untouched; with nothing to change, apply exits 0 and creates nothing.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** fmt + clippy + test → PASS.
- [ ] **Step 5:** Commit `feat: apply and undo with backups`.

---

### Task 6: Config, state, session-start warning

**Files:** Create `src/config.rs`, `src/state.rs`, `src/hook.rs`; modify `src/main.rs`; test `tests/hook_session_start.rs`.

**Consumes:** `Report`; F3, F4.

**Produces:**
- `config::Config { compact_threshold: u8 /*60*/, task_done_min: u8 /*25*/, warn_min_savings: u64 /*2000*/, profile_model: String /*"sonnet"*/, lang: Option<String> }`, stored at `<data dir>/config.json`; `contextdiet config get [KEY]`, `contextdiet config set KEY VALUE` (rejects models outside `haiku|sonnet|opus|fable`, thresholds outside 10..=95).
- Data dir: `$CLAUDE_PLUGIN_DATA` if set, else `<user_dir>/contextdiet`.
- `state::ProjectState { last_warned_day: Option<String>, last_recommendation_hash: Option<String>, known_items: Vec<String> }` keyed by a hash of the canonical project path; atomic writes.
- `contextdiet hook session-start` — reads the hook JSON from stdin (F3); if `savings >= warn_min_savings` and (not warned today or the recommendation set changed) prints one user-visible line per F3: `ContextDiet: turning off N unused items here would save ≈X tokens every turn — /contextdiet`; mentions `N new items` when `known_items` grew; otherwise prints nothing. Always exits 0, even on internal error.
- Verification (spec §8.4): if `.claude/contextdiet-backups/last-apply.json` exists and the previous session's transcript in this project (F7) still lists a skill belonging to a plugin ContextDiet disabled, print once: `ContextDiet: Claude Code still loaded <plugin> although it is disabled here — check with /context`. If the transcript cannot show this (F7), skip silently and note the limit in `docs/NOTES.md`.

- [ ] **Step 1: Failing tests:** first run above threshold prints exactly one line; second run the same day prints nothing; next day with a changed recommendation set prints again; below threshold prints nothing; a disabled plugin whose skill appears in the previous transcript triggers the verification line once; empty/garbage stdin exits 0 silently; invalid `config set` values are rejected with exit 2.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement (clock injectable via `CONTEXTDIET_TODAY` for tests).
- [ ] **Step 4:** fmt + clippy + test → PASS.
- [ ] **Step 5:** Commit `feat: config, state and session-start warning`.

---

### Task 7: Transcript usage and compact warnings

**Files:** Create `src/transcript.rs`; modify `src/hook.rs`, `src/state.rs`; test `tests/hook_stop.rs`.

**Consumes:** `Config`, `state`; F3, F7.

**Produces:**
- `transcript::Usage { context_tokens: u64, window: u64 }`, `transcript::read_tail(path: &Path) -> Option<Usage>` — reads at most the last 256 KiB, takes the last complete line with usage (F7).
- `transcript::task_finished(path: &Path) -> bool` — true when the tail shows one of: all todo items completed, a successful `git commit`/PR creation, or a passing test run (exact detection per F7 record shapes).
- `state::SessionState { warned_threshold: bool, warned_task_done: bool }` keyed by `session_id`.
- `contextdiet hook stop` — if fill ≥ `compact_threshold` and not yet warned this session: one line `ContextDiet: context is at P% — /compact now makes every following message ≈X tokens cheaper`. Else if `task_finished` and fill ≥ `task_done_min` and not yet suggested: `ContextDiet: this task looks finished — a good moment to /compact`. User-visible only (F3). Always exits 0.

- [ ] **Step 1: Failing tests:** 59% → silent, 60% → warns once, again → silent; task-finished at 30% → suggests once; at 20% → silent; a 300 MB sparse transcript with a valid tail returns in < 200 ms; truncated last line is ignored and the previous one used; missing file → silent.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** fmt + clippy + test → PASS.
- [ ] **Step 5:** Commit `feat: compact warnings from transcript usage`.

---

### Task 8: Plugin packaging

**Files:** Create `.claude-plugin/marketplace.json`, `plugin/.claude-plugin/plugin.json`, `plugin/commands/contextdiet.md`, `plugin/agents/profile-advisor.md`, `plugin/hooks/hooks.json`, `plugin/bin/` launcher(s); test `tests/plugin_layout.rs`.

**Consumes:** all CLI subcommands; F1–F4, F8, F9.

**Produces:**
- Launcher chosen in F4 that runs the right binary from `plugin/bin/<os>-<arch>/contextdiet[.exe]`, quoting paths with spaces/non-ASCII; if no binary matches, exits 0 silently for hooks and prints a one-line explanation for commands.
- `/contextdiet` command (not model-invocable, F2) whose body tells Claude, per argument: run the launcher with the matching subcommand and show its output verbatim; for `apply`, show the dry-run plan, ask for confirmation, then run with `--yes`; for `profile`, run `scan --json`, hand only the `Unsure` items plus `ProjectTraits` to the `profile-advisor` agent using the model from `config get profile_model` (F8), show its table (item, on/off, one-line reason), and on approval write `.claude/contextdiet.local.json` `{ model, date, decisions }` and run `apply --only`; `profile --redo` repeats it; `profile --share` writes `.claude/contextdiet.json`; `settings` maps to `config get/set`; `status` shows the status-line snippet and adds it only on approval with a backup (F9; if unsupported, say so).
- Once a profile file exists, `scan`/`apply` use its decisions for `Unsure` items instead of asking a model (add `rules::load_profile` and a test: with a profile file present, the recommended set is identical no matter what `profile_model` is configured).
- `hooks.json`: SessionStart → `hook session-start`, Stop → `hook stop`.

- [ ] **Step 1: Failing tests:** manifests parse as JSON and contain the F1 required fields; command frontmatter has the F2 key; every path referenced in `hooks.json` exists; profile-file determinism test above.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests PASS; then manual check: `claude --plugin-dir ./plugin` with a locally built binary copied into `plugin/bin/`, run `/contextdiet` and confirm the report shows and the idle listing cost is ≤ ~100 tokens via `/context`. Record the result in `docs/NOTES.md`.
- [ ] **Step 5:** Commit `feat: Claude Code plugin packaging`.

---

### Task 9: CI, release builds, docs

**Files:** Create `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `README.md`, `README.tr.md`, `LICENSE`, `CHANGELOG.md`, `CONTRIBUTING.md`.

- `ci.yml`: on push/PR, on ubuntu, windows and macos runners: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- `release.yml`: on tag `v*`, build release binaries for the five targets (`opt-level = "z"`, `lto = true`, `strip = true`, `panic = "abort"`), place them under `plugin/bin/<os>-<arch>/`, and publish the assembled tree to the branch the marketplace entry points at (F1), so `/plugin install` gets binaries with no download step. Fails if any binary exceeds 3 MB.
- README (en + tr): what it does, the two install commands, the three-step flow (measure, turn off, see the difference), every command, how numbers are estimated and what the tool cannot see (limits from spec §8.7.5), privacy (offline, no telemetry), undo. A "Measured results" section left with the heading and the sentence "Numbers are added after testing on a real setup" — no invented figures.

- [ ] **Step 1:** Write the workflows and docs.
- [ ] **Step 2:** Push; CI green on all three OSes.
- [ ] **Step 3:** Tag `v0.1.0`; release workflow publishes the plugin tree; all binaries ≤ 3 MB.
- [ ] **Step 4:** Commit `ci: build and publish plugin binaries` / `docs: README in English and Turkish`.

---

### Task 10: Real-world test on the owner's machine

- [ ] **Step 1:** On Hayati's Windows machine: `/plugin marketplace add hytztrk-ux/contextdiet`, `/plugin install contextdiet`.
- [ ] **Step 2:** Record `/context` totals before; run `/contextdiet`, `/contextdiet apply`; restart; record `/context` after. Compare with the tool's own before/after.
- [ ] **Step 3:** Run `/contextdiet undo`; confirm settings are byte-identical to the start.
- [ ] **Step 4:** Put the measured numbers (and the gap between estimate and `/context`) into both READMEs' "Measured results". If the real saving is small, say so plainly and record why in `docs/NOTES.md`.
- [ ] **Step 5:** Commit `docs: add measured results`.
