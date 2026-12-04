# ContextDiet: verified Claude Code facts (Task 0)

Researched 2026-12-04 from https://code.claude.com/docs/en/ (WebFetch; curl to the docs host is blocked by the sandbox proxy, so every fact comes from WebFetch summaries, which paraphrase long pages). Quotes marked "doc:" are verbatim. UNVERIFIED = not confirmed in docs, with what was tried.

## Facts

### F1 Manifests (plugins/manifest-reference.md, plugins/marketplace-reference.md, plugins/create-marketplace.md)
- plugin.json at `.claude-plugin/plugin.json`. Only `name` required (doc: "`name` is the only required key"); manifest itself optional. Top-level unknown keys are stripped (warning). `name` kebab-case; names starting `claude-`, `anthropic-`, `cc-plugin-` etc. are an ERROR in `claude plugin validate`, so the plugin must NOT be named `claude-*`. Recommended: `version`, `description`, `author{name}`.
- marketplace.json at `<root>/.claude-plugin/marketplace.json`. Required: `name`, `owner` (`owner.name` required), `plugins[]`. Entry requires `name` and `source`. Marketplace name chars: letters, digits, `.` `_` `-`; any non-ASCII char in the marketplace name is rejected as impersonation.
- Relative subdir (resolves from marketplace root, must start `./`, no `..`, forward slashes):
  `{ "name": "contextdiet", "source": "./plugin", "description": "..." }`
- Git ref/branch (also `url`, `git-subdir`): `ref` = branch or tag, `sha` = full 40-char sha.
  `{ "name": "formatter", "source": { "source": "github", "repo": "your-org/formatter", "ref": "v2.0.0", "sha": "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0" } }`
  `{ "source": "git-subdir", "url": "https://github.com/your-org/monorepo.git", "path": "tools/formatter" }`
- Entry `name` must equal plugin.json `name` (else "Plugin ... not found in marketplace"). Entry `version` loses to plugin.json `version`; if neither set, version = git sha (updates track commits). A pinned `version` string pins users until changed.
- Install: `claude plugin marketplace add ./my-marketplace` (or `owner/repo`), `claude plugin install <name>@<marketplace>`, validate with `claude plugin validate <dir>` (`--strict` makes warnings fail).
- Field-table `source: "."` for plugin at repo root is allowed; a subdir `./plugin` is also fine (marketplace submodule note: root plugins pull all submodules).

### F2 Hide a skill/command from the model listing; arguments (skills.md, plugins/components.md)
- Frontmatter key: `disable-model-invocation: true` (doc: "Description not in context, full skill loads when invoked"; user can still run `/plugin:name`). `user-invocable: false` is the opposite (listed, hidden from `/`).
- Plugin `commands/<file>.md` -> `/<plugin>:<file>`; same frontmatter as skills (except `name`, `paths`). Plugin skill `skills/<dir>/SKILL.md` -> `/<plugin>:<dir>`.
- Arguments: `$ARGUMENTS` (all), `$ARGUMENTS[N]` / `$N` (0-based), `$name` with frontmatter `arguments:`; `argument-hint: [issue-number]` is autocomplete only. Doc example: `Migrate the $ARGUMENTS[0] component from $ARGUMENTS[1] to $ARGUMENTS[2].` If no placeholder is present Claude Code appends `ARGUMENTS: <input>`. Quoting: `"hello world"` is one arg.
- Shell injection in body: ``!`cmd` `` inline or a ```! fenced block; output replaces placeholder; failed command aborts the invocation; `disableSkillShellExecution: true` setting turns it off (placeholder becomes `[shell command execution disabled by policy]`). So a command body can run `` !`"${CLAUDE_PLUGIN_ROOT}/bin/..."` `` (UNVERIFIED that ${CLAUDE_PLUGIN_ROOT} resolves inside the ! command; doc only says it substitutes "anywhere in the Markdown body").
- Listing budget: description + `when_to_use` truncated at 1,536 chars per skill in the listing.
- `model:` in skill/command frontmatter = model for that turn (accepts /model values or `inherit`).

### F3 Hooks (hooks.md, plugins/components.md)
- Plugin file `hooks/hooks.json`, top-level `"hooks"` wrapper required (a file with only the event map fails to load). Optional top-level `description`.
```json
{ "hooks": { "SessionStart": [ { "hooks": [ { "type": "command", "command": "\"${CLAUDE_PLUGIN_ROOT}/bin/x\" hook session-start", "timeout": 30 } ] } ] } }
```
  Matcher for SessionStart: `startup|resume|clear|compact|fork`. Plugin hooks register at session load and fire on their events (not tied to skill use). `/reload-plugins` or new session to pick up changes.
- Events (all exist): SessionStart, UserPromptSubmit, Stop, StopFailure, SessionEnd, PreCompact, PostCompact, PreToolUse, PostToolUse, SubagentStop, Notification, MessageDisplay, etc.
- Stdin common fields: `session_id`, `transcript_path`, `cwd`, `hook_event_name`, `permission_mode`, `prompt_id`, `scratchpad_dir`, `effort` (+ `agent_id`/`agent_type` in subagents). Doc caveat: "The transcript file is written asynchronously and may lag"; at Stop use `last_assistant_message` instead of reading the transcript.
- SessionStart extra: `source` (startup|resume|clear|compact|fork), `model` (may be omitted), `agent_type`, `session_title`. UserPromptSubmit extra: `prompt`. Stop extra: `stop_hook_active`, `last_assistant_message`, `background_tasks`, `session_crons`.
- Output rules (doc): exit 0 + single JSON object on stdout = parsed. Plain-text stdout on exit 0 is ADDED TO MODEL CONTEXT for `UserPromptSubmit`, `UserPromptExpansion`, `SessionStart`, `PostModelSwitch`; Stop is not in that list (plain stdout behavior on Stop is not documented = UNVERIFIED). Stderr on exit 0 is never seen by Claude. Exit 2: SessionStart "Shows stderr to user only"; UserPromptSubmit blocks the prompt; Stop prevents stopping (bad).
- Universal JSON fields: `continue` (default true), `stopReason`, `suppressOutput` (doc: "Has no effect"), `systemMessage` (doc: "Warning message shown to the user"), `terminalSequence`. `hookSpecificOutput.additionalContext` goes INTO model context (wrapped in a system reminder, not shown as chat message); on Stop it makes Claude continue the turn ("Stop hook says: ..." shown in transcript).
- Doc: "Every event accepts them, but some events discard them or deliver `systemMessage` somewhere other than the transcript. Each event's section says so." Events documented as DISCARDING systemMessage: Notification, Setup, InstructionsLoaded, MessageDisplay, SessionEnd, PreCompact, PostCompact, Elicitation, WorktreeCreate/Remove, ConfigChange. CwdChanged/FileChanged show it as a brief terminal notification. PreModelSwitch: "Claude Code shows the user any `systemMessage`". SessionStart, Stop, UserPromptSubmit sections do NOT say it is discarded (and do not say it is shown) = see Decisions.
- Other: output strings capped 10,000 chars (spilled to file with 2,000-char preview). Stop has an 8-consecutive-continuation cap. `claude` hook timeout default 600s for command hooks.

### F4 Hook command resolution and shells (hooks.md, plugins/manifest-reference.md)
- `${CLAUDE_PLUGIN_ROOT}` = absolute path of installed version dir (changes every update; do not write state there). `${CLAUDE_PLUGIN_DATA}` = `~/.claude/plugins/data/<id>/`, `<id>` = plugin id with every char not letter/digit/`_`/`-` replaced by `-` (e.g. `contextdiet-contextdiet-marketplace`); created on first reference; survives updates. `${CLAUDE_PROJECT_DIR}` = project root. All three substitute in hook `command`/`args` and are also exported as env vars to hook processes (plus `CLAUDE_PLUGIN_OPTION_<KEY>`). Not present in env of Bash tool commands.
- Shell form (no `args`): `sh -c` on macOS/Linux, Git Bash on Windows, PowerShell when Git Bash is not installed (`shell` field: "bash" | "powershell", default bash, or powershell on Windows without Git Bash; ignored when `args` set; `CLAUDE_CODE_GIT_BASH_PATH` to point at Git Bash). Doc: wrap `${CLAUDE_PLUGIN_ROOT}` in double quotes "so a path with spaces stays one word"; `claude plugin validate` warns if unquoted.
- Exec form (`args` set): doc: "Claude Code resolves `command` as an executable on `PATH` and spawns it directly with `args` as the argument vector. There is no shell ... No shell tokenization happens on any platform." Placeholders substituted into `command` and each `args` element as plain strings. Windows: substituted paths are forward-slash (`C:/Users/you/...`) in shell form but KEEP native backslashes in exec form and PowerShell hooks.
- Windows exec example (doc): `"command": "powershell.exe", "args": ["-NoProfile","-ExecutionPolicy","Bypass","-File","${CLAUDE_PROJECT_DIR}/.claude/hooks/block-rm.ps1"]`.
- `bin/` in a plugin is added to PATH of the Bash tool (and sandbox-free PowerShell tool) while enabled, AFTER the user's PATH entries. Not documented for hook exec-form PATH lookup = UNVERIFIED.
- Plugins with a top-level `bin/` are NOT installed by claude.ai/Cowork (Claude Code CLI only).

### F5 Settings (settings.md, settings-reference.md, managed-settings.md, plugins/loading.md, skills.md, mcp.md)
- Files: user `~/.claude/settings.json`; project `.claude/settings.json`; local `.claude/settings.local.json`; `~/.claude.json` (app state + MCP configs, not a settings file). `CLAUDE_CONFIG_DIR` relocates `~/.claude` and `~/.claude.json`. Windows `~` = `%USERPROFILE%`. JSON must be strict (no comments/trailing commas); edits apply live (file watcher).
- Precedence high->low: managed, `--settings` flag, local, project, user. Lists (e.g. permissions.allow) merge. Managed `enabledPlugins` true force-enables, false blocks.
- `enabledPlugins`: object mapping `"<plugin>@<marketplace>"` -> boolean. doc: `{ "enabledPlugins": { "code-formatter@team-tools": true, "experimental-features@personal": false } }`. For each id the value from the highest-precedence source that mentions the id wins (sources low->high: --add-dir, user, project, local, flag, managed). Set false in `.claude/settings.local.json` to opt out of a project-enabled plugin.
- `skillOverrides` shape (doc): `{ "skillOverrides": { "legacy-context": "name-only", "deploy": "off" } }`; values `"on"` (name+description), `"name-only"`, `"user-invocable-only"` (hidden from model, in `/`), `"off"` (hidden everywhere); absent = on. **doc: "Overrides don't apply to plugin skills, which you manage through `/plugin`."** `/skills` menu writes to `.claude/settings.local.json`.
- MCP per project: project `.mcp.json` servers: `enabledMcpjsonServers` (array of names), `disabledMcpjsonServers` (array; rejection wins over enable/enableAll), `enableAllProjectMcpServers` (bool). Servers disabled via `/mcp` toggle are recorded per project in `~/.claude.json` as `disabledMcpServers` (array; covers user, plugin, managed, claude.ai connector, default-on built-in servers) and `enabledMcpServers` (opt-in list for default-off built-ins). Exact JSON path inside `~/.claude.json` (presumably `projects["<abs path>"].disabledMcpServers`) = UNVERIFIED: doc says only "stored per project in ~/.claude.json". Policy keys also exist: `allowedMcpServers`, `deniedMcpServers: [{"serverName":"filesystem"}]`.
- Managed settings file: macOS `/Library/Application Support/ClaudeCode/managed-settings.json`; Linux/WSL `/etc/claude-code/managed-settings.json`; Windows `C:\Program Files\ClaudeCode\managed-settings.json` (legacy `C:\ProgramData\ClaudeCode\` is NOT read). Drop-ins in `managed-settings.d/*.json` (alphabetical); `managed-mcp.json` alongside. Also MDM plist domain `com.anthropic.claudecode`, registry `HKLM\SOFTWARE\Policies\ClaudeCode` value `Settings`.
- `disableSkillShellExecution`, `syncClaudeAiPlugins`, `pluginConfigs` (non-sensitive userConfig values) also exist.

### F6 On-disk layout (plugins/loading.md, claude-directory.md, plugins/components.md, mcp.md)
- Plugins root `~/.claude/plugins` (override `CLAUDE_CODE_PLUGIN_CACHE_DIR`): `installed_plugins.json`, `known_marketplaces.json` (per marketplace: `source`, `installLocation`, `lastUpdated`, `autoUpdate`), `cache/<marketplace>/<plugin>/<version>/` (= `${CLAUDE_PLUGIN_ROOT}`), `data/<plugin-id>/`, `marketplaces/<name>/`, `mcpb/`, `synced/` (claude.ai-synced, ids `<name>@synced`; stay under `~/.claude/plugins`), `.trash/`. Old version dirs get `.orphaned_at`, deleted after 14 days.
- `installed_plugins.json`: doc says it "records each install with its `scope`, `installPath`, and `version`". Full JSON schema (top-level `version`, `plugins` map shape, `gitCommitSha`, `installedAt`) = UNVERIFIED: no schema example in official docs; searched plugins/loading.md, claude-directory.md, plugins/manifest-reference.md and web search (only leaked source dumps and GitHub issues turned up, not used). Treat as read-only, parse defensively, never write it.
- Relative-path plugins from a LOCAL-path marketplace load in place from the source dir (no cache copy, `CLAUDE_PLUGIN_ROOT` = source dir). `--plugin-dir` plugins have id `<name>@inline`.
- Plugin components: `skills/<n>/SKILL.md`, `commands/*.md`, `agents/*.md`, `hooks/hooks.json`, `.mcp.json` (shape `{ "mcpServers": { "db": { "command": "node", "args": ["${CLAUDE_PLUGIN_ROOT}/server.js"] } } }`; shows as `plugin:<plugin>:<server>`, tools `mcp__plugin_<plugin>_<server>__<tool>`), `bin/`, `.lsp.json`, `monitors/monitors.json`, `output-styles/`.
- SKILL.md frontmatter fields: `name`, `description`, `when_to_use`, `argument-hint`, `arguments`, `disable-model-invocation`, `user-invocable`, `allowed-tools`, `disallowed-tools`, `model`, `effort`, `context` (`fork`), `agent`, `background`, `hooks`, `paths`, `shell`, `metadata`, `license`, `compatibility`. Unknown keys silently ignored. Booleans accept yes/no/on/off/1/0.
- `~/.claude.json`: MCP configs (local scope: `projects["/path/to/project"].mcpServers`; user scope also `~/.claude.json` but exact top-level key `mcpServers` not shown in fetched text = UNVERIFIED), trust decisions, account. Project MCP: `.mcp.json` at project root.
- Transcripts: `~/.claude/projects/<project>/<session>.jsonl`; subagents in `<session>/subagents/`.

### F7 Transcript and context fill (claude-directory.md, statusline.md; community doc for shape)
- Official docs describe transcript only at a high level: entries `type: "assistant"`, `message` = full API response (`model`, `role`, `content`, `stop_reason`, `usage`), `requestId`, `uuid`, `parentUuid`. Exact `usage` field names inside the transcript are not documented officially = UNVERIFIED (source tried: claude-directory.md; a community format doc at evilpiepirate.org was also silent on usage names). Field names `input_tokens`, `output_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens` ARE documented for the statusline `context_window.current_usage` object and are the standard API usage names; assume (and test against a real jsonl) they are the same in the transcript.
- Definitive source of context fill: the statusLine stdin JSON (doc): `context_window.total_input_tokens` (= input + cache_creation + cache_read of the latest API response), `context_window.context_window_size` (e.g. 200000), `context_window.used_percentage` (percent of the AUTO-COMPACT window since v2.1.336; real fill = `total_input_tokens * 100 / context_window_size`), `context_window.remaining_percentage`, `context_window.current_usage{input_tokens,output_tokens,cache_creation_input_tokens,cache_read_input_tokens}` (null before first response and after /compact), `exceeds_200k_tokens` (fixed 200k threshold, not the real window), plus `transcript_path`, `model.display_name`.
- Derivation from transcript (no official support): take the last assistant entry of the main chain (not subagent file), fill = input + cache_creation + cache_read (+ output of that response); window size is NOT in the transcript = UNVERIFIED; capture it from statusline JSON or ask the user to configure. Streaming duplicates sharing `message.id` and sidechain flags = UNVERIFIED.
- Compaction: a user message beginning "This session is being continued from a previous conversation that ran out of context." marks each compaction.

### F8 Agents and model choice (sub-agents.md, plugins/components.md)
- Agent frontmatter `model:` accepts aliases `sonnet`, `opus`, `haiku`, `fable`, a full ID (e.g. `claude-opus-5-5`), or `inherit`; omitted = subagent model order. Resolution order (doc): 1) per-invocation `model` parameter that Claude passes on the Agent tool call (alias only, not full ID/`inherit`), 2) agent definition `model`, 3) `CLAUDE_CODE_SUBAGENT_MODEL` env, 4) main conversation model. `CLAUDE_CODE_SUBAGENT_MODEL_FORCE=1` makes Claude Code ignore both the definition and the per-call parameter.
- A slash command/skill cannot pass a model to an agent mechanically; it can only instruct Claude in its body to spawn the agent with a given `model` alias (model-dependent behavior). Skill/command `model:` frontmatter applies to the invoking turn, `context: fork` + `agent:` runs it in a subagent type. Plugin agents support: `name`, `description`, `model`, `effort`, `maxTurns`, `autoCompactWindow`, `tools`, `disallowedTools`, `skills`, `memory`, `background`, `omitClaudeMd`, `isolation`, `color`; IGNORED: `permissionMode`, `hooks`, `mcpServers`, `initialPrompt`. Scoped name `<plugin>:<agent>`.

### F9 Status line (statusline.md, settings-reference.md, plugins/manifest-reference.md)
- Shape (doc): `{ "statusLine": { "type": "command", "command": "~/.claude/statusline.sh", "padding": 2 } }`; optional `refreshInterval` (seconds, min 1), `hideVimModeIndicator`. Command gets JSON on stdin, prints text (multi-line, ANSI, OSC 8 ok). Lives in user/project settings. Windows: Git Bash eats backslashes, so use forward slashes; PowerShell script via `"command": "powershell -NoProfile -File C:/Users/username/.claude/statusline.ps1"`.
- A plugin CANNOT ship a status line: plugin.json field table (manifest-reference.md) and the components page list no `statusLine` key or settings file for plugins. UNVERIFIED only in the sense that I did not find an explicit "plugins cannot" sentence. Plan: a command (or SessionStart hook) must write `statusLine` into user settings, with consent, preserving an existing one.

## Decisions

- `settings.local.json` with a UTF-8 BOM is accepted by apply: it is parsed, rewritten without the BOM, and the original bytes (BOM included) are kept in the backup. Deliberate, not a defect.

### D-F4 Launcher (binary under plugin/bin/<os>-<arch>/, no Node/Python)
Recommendation (needs the Task-1 smoke test on all three OSes before it is relied on):
1. One hook command per event, shell form (no `args`), quoted root:
   `"command": "sh \"${CLAUDE_PLUGIN_ROOT}/bin/cdiet\" hook session-start"`
   Calling through `sh` avoids needing the exec bit (marketplace copy preserving mode is UNVERIFIED). Shell form is the only form that works with a launcher script (exec form needs a native executable on PATH).
2. `bin/cdiet` is a POSIX sh script (about 15 lines): `d=$(dirname "$0")`; `case "$(uname -s)" in Linux) os=linux;; Darwin) os=macos;; MINGW*|MSYS*|CYGWIN*) os=windows;; esac`; map `uname -m` (`x86_64|amd64` -> `x86_64`, `arm64|aarch64` -> `aarch64`); `bin=$d/$os-$arch/contextdiet` (+ `.exe` on windows); if missing print a one-line message to stderr and `exit 0` (never block a session); `exec "$bin" "$@"`. Quote every expansion (spaces, non-ASCII: sh passes bytes through; only quoting matters). Never use the substituted path unquoted.
3. Windows relies on Git Bash (Claude Code's default shell there). If Git Bash is absent, Claude Code falls back to PowerShell and `sh` is likely missing: the hook then fails with a non-blocking error (exit != 0,2). Mitigation: ship `bin/windows-x86_64/contextdiet.exe` and document "Git for Windows required"; do NOT try a polyglot .cmd/sh file (untested, PowerShell cannot run a quoted path without `&`). UNVERIFIED: behavior on Windows without Git Bash, non-ASCII home directories, and `${CLAUDE_PLUGIN_ROOT}` forward-slash form inside Git Bash.
4. For slash commands run via the Bash tool, `bin/` is on PATH, so a command body can call `cdiet <sub>` bare (PATH shim). Alternative inside a skill body: ``!`sh "${CLAUDE_PLUGIN_ROOT}/bin/cdiet" status` `` (UNVERIFIED variable substitution inside the ! command).
5. State (cache, logs, snapshots of settings) goes in `${CLAUDE_PLUGIN_DATA}` (survives updates), exported to the hook process as env `CLAUDE_PLUGIN_DATA`; the Rust binary reads the env var.
6. Exit code discipline: always exit 0 from hooks except intentional cases; non-0/2 is a non-blocking error shown to the user; exit 2 on Stop would force another turn.

### D-F3 Show a message to the user WITHOUT adding it to model context
- SessionStart: print exactly one JSON object, no plain stdout text, no `additionalContext`:
  `{"systemMessage":"ContextDiet: fixed load ~12.4k tokens (skills 4.1k, MCP 7.0k). Run /contextdiet:report"}` and exit 0.
  Rationale: plain stdout and `additionalContext` are both injected into model context on SessionStart (doc). `systemMessage` is the documented "shown to the user" field and the SessionStart section does not say it is discarded. Whether it renders (transcript vs terminal) is UNVERIFIED for SessionStart: must be confirmed empirically in Task 1 (`claude --debug`, Ctrl+O transcript per hooks-guide).
  Fallback if it does not render: write the message to stderr and `exit 2`? NO: doc says SessionStart exit 2 "Shows stderr to user only" (blocking not possible), so `echo msg >&2; exit 2` is the documented user-only channel for SessionStart. Use that only if systemMessage fails the smoke test.
- Stop: there is NO documented user-only text channel. Documented Stop outputs: `decision:"block"`+`reason` (forces another turn, reaches Claude), `hookSpecificOutput.additionalContext` (reaches Claude, continues turn), exit 2 (forces continue). Universal `{"systemMessage":"..."}` + exit 0 is accepted by every event and Stop's section does not say it is discarded, so it is the best candidate, but "shown to user on Stop" is UNVERIFIED. Plain stdout on Stop with exit 0: undocumented, do not use. `suppressOutput` has no effect, do not rely on it.
  Recommended Stop output: `{"systemMessage":"ContextDiet: context 74% full (148k/200k)"}` exit 0; must be smoke-tested; if it does not show, drop the Stop message and put the info in the statusline/`/contextdiet:status` instead. Never use `decision`/`additionalContext`/exit 2 on Stop.
- UserPromptSubmit: same, JSON `{"systemMessage":"..."}` only; never plain stdout (it is added to context) and never `additionalContext`.
- Always keep each string under 10,000 chars.

### D-other
- Trimming plugin skills cannot use `skillOverrides` (does not apply to plugin skills). Only levers for plugin-provided skills: disable the whole plugin (`enabledPlugins["<p>@<m>"]=false` in `.claude/settings.local.json` for per-project, or user settings), or edit the plugin's SKILL.md (cache dir is overwritten on update, so not durable). Non-plugin skills (`~/.claude/skills`, `.claude/skills`) CAN use `skillOverrides` (`name-only`, `user-invocable-only`, `off`).
- ContextDiet's own commands must set `disable-model-invocation: true` so they cost 0 tokens in the listing.
- Per-project MCP trimming: project `.mcp.json` servers via `disabledMcpjsonServers` in `.claude/settings.local.json` (documented); user/plugin/connector servers via `disabledMcpServers` in `~/.claude.json` (path UNVERIFIED), prefer instructing the user to toggle in `/mcp` unless verified.
- Context window size: take from statusline JSON (`context_window.context_window_size`); default assumption 200000 only when unknown.
- Statusline: opt-in `statusLine` installer command; never overwrite an existing one without confirmation.

## Commands
- Validate plugin: `claude plugin validate ./plugin`; marketplace: `claude plugin validate .` (add `--strict` in CI).
- Local test loop: `claude plugin marketplace add .` then `claude plugin install contextdiet@<marketplace-name>`; or `claude --plugin-dir ./plugin` for a session (id `contextdiet@inline`). Local-path marketplace plugins load in place; edits apply at next session or `/reload-plugins`.
- `claude plugin list`, `claude plugin details <name>`, `claude plugin marketplace remove <name>`, `claude doctor`, `/status` (setting sources), `/plugin` Errors tab, `claude --debug` (hooks log), Ctrl+O transcript view to see systemMessage.
- Smoke test a hook by hand: `echo '{"session_id":"s","transcript_path":"/tmp/t.jsonl","cwd":"/tmp","hook_event_name":"SessionStart","source":"startup"}' | sh plugin/bin/cdiet hook session-start`.

## Gotchas
- Do not name the plugin/marketplace `claude-*`/`anthropic-*`; marketplace names with non-ASCII are rejected; `claudeai-*` reserved.
- hooks.json needs the `{"hooks": {...}}` wrapper; plugin.json/marketplace.json unknown top-level keys only warn (a typo loads silently).
- Entry name == manifest name. Relative `source` needs `./`, forward slashes only (backslash refused on macOS/Linux), no `..`.
- `${CLAUDE_PLUGIN_ROOT}` changes per version; copied plugins cannot read paths above the plugin root (so `../shared` fails); put binaries inside `plugin/`.
- Pinned `version` blocks updates; omit `version` for commit-tracking, or bump it each release.
- Plain stdout from SessionStart/UserPromptSubmit goes to the model (costs tokens). Stderr on exit 0 is invisible. `suppressOutput` is a no-op.
- Stop hook: exit 2 or `decision:block` loops the turn (8-continuation cap); check `stop_hook_active`.
- `transcript_path` may lag at Stop; use `last_assistant_message`.
- On Windows Git Bash, backslashes in command paths are swallowed; always forward slashes in settings commands.
- plugin `bin/` not installed by claude.ai/Cowork; plugin agents ignore `hooks`/`mcpServers`/`permissionMode`.
- `skillOverrides` ignores plugin skills. `statusLine` is a settings key, not a plugin component.
- Marketplace entry `hooks` must be an inline object, not a path.
- ~/.claude is relocated by `CLAUDE_CONFIG_DIR` (and so is ~/.claude.json); honor it. `CLAUDE_CODE_PLUGIN_CACHE_DIR` relocates the plugins root.
- Docs host is not reachable by curl from this sandbox (proxy 403); only WebFetch works.

## Status
DONE_WITH_CONCERNS. F1, F2, F4 (substitution, shells), F5 (except mcp JSON path), F8 verified. UNVERIFIED items: (a) `systemMessage` rendering on SessionStart and Stop (and Stop plain stdout); (b) `installed_plugins.json` full schema; (c) `~/.claude.json` exact keys for `disabledMcpServers` and user-scope `mcpServers`; (d) transcript `usage` field names and context-window size in transcript, streaming duplicates; (e) Windows without Git Bash, non-ASCII paths, exec bit after plugin copy, hook-PATH lookup of `bin/`; (f) plugin-shipped statusLine (no key found, absence only); (g) `${CLAUDE_PLUGIN_ROOT}` inside skill ``!`...` `` commands. Each needs a Task-1 empirical smoke test on a real install. Commit step intentionally not done (no git commands allowed; commit message when done: `docs: add verified Claude Code facts` with the Co-Authored-By and Claude-Session trailers from the attribution reminder).

## Task 3 inventory notes
- Item ids: `skill:<n>` (user), `skill:project:<n>`, `skill:<pluginid>:<n>`, `plugin:<id>`, `mcp:<n>`, `mcp:plugin:<plugin>:<n>`, `memory:<path>`.
- `ClaudePaths::claude_json()` = `<user_dir parent>/.claude.json`. `inventory::collect_with_managed` takes an injectable managed-settings dir (tests).
- Test fixtures: `crates/contextdiet/tests/common/mod.rs`, included via `#[path]` (crate is bin-only).

## Task 4 scan notes
- `Item.description` (new): skill descriptions (plugin = children joined); rules match name+description as whole words. `go`/`next` only as name words (plus `golang`, `go.mod`).
- `rules::recommend` gives `Disable` only to enabled, unlocked, switchable items; `rules::raw_verdict` ignores that gate (used for the "cannot be disabled" list). Reason keys: `needs-<family>`, `language-present`, `memory`, `unsure`, `already-off`, `cannot-disable`.
- Totals count enabled plugins + non-plugin skills + MCP + memory; plugin child skills are never counted separately.
- `scan --json` fields: `total_fixed`, `savings` (numbers); `by_kind` {plugin|skill|mcp|memory: {count, tokens}}; `top` [{id,name,kind,fixed_tokens}] (max 5); `recommendations` and `cannot_disable` [{id,name,kind,verdict,reason,fixed_tokens,toggle}] (toggle: plugin_setting|skill_override|mcp_setting|none); `unsure` (count); `problems` [string]; `traits` {languages:[...], markers:[...]}.
- Language: `CONTEXTDIET_LANG` en|tr, else first non-empty of LC_ALL, LC_MESSAGES, LANG decides (tr* = Turkish). `report::select_lang` is pure.

## Task 5 apply/undo notes
- Writes only `<project>/.claude/settings.local.json`: plugin -> `enabledPlugins["<id>"]=false`; user/project skill -> `skillOverrides["<name>"]="off"`; project `.mcp.json` server -> name appended to `disabledMcpjsonServers` (no duplicates). Nothing is written to `~/.claude.json` (its keys are UNVERIFIED, F5), and `Toggle::None` or locked items are never planned.
- `.claude/contextdiet-backups/`: `settings.local.json.<millis>.bak` (numeric suffix on collision, never overwrites) and `last-apply.json` {timestamp, changes[{item_id,setting_path,new_value}], backup (file name or null), before, after, written_hash}. Undo uses it and removes it; backups are kept.
- Exit codes: apply without `--yes` = 3 (plan printed), `--dry-run` = 0, nothing to change = 0 (no files created), unknown `--only` id = 2, malformed/unwritable target or other error = 1. A malformed `settings.local.json` (or non-object, or wrong-typed `enabledPlugins`/`skillOverrides`/`disabledMcpjsonServers`) blocks apply, dry-run and plan (`apply::validate` runs the edit on a clone; wrong-typed keys refuse in all three).
- Undo with a backup restores its bytes verbatim; if the file changed since apply (hash differs) the current file is first saved as another `.bak`. Undo without a backup removes only what apply added and deletes the file if it becomes `{}`.
- `jsonfile::write_bytes_atomic` (raw bytes, keeps Unix permission bits, unique temp name); `backup()` errors on anything but NotFound.

## Task 6 config/state/hook notes
- Data dir: `ClaudePaths::data_dir()` = ALWAYS `<user_dir>/contextdiet` (final-fix I1: `CLAUDE_PLUGIN_DATA` is ignored because hooks get it but Bash-tool commands do not, so settings would never reach hooks); `CONTEXTDIET_DATA_DIR` is a test-only override; created lazily on first write. Files: `config.json` (only valid keys; `lang` omitted = auto), `window.json` (last `context_window_size` the status line saw; `hook stop` prefers it over the config value), `state.json` ({fnv1a64(canonical project path) -> ProjectState}), `hook.log` (errors only, capped 8 KiB).
- `hook session-start` prints `hook::emit_user_message(msg)` = `{"systemMessage":...}` or nothing; swap channel only there. Warns when savings >= `warn_min_savings` and (not warned today UTC or recommendation-id hash changed). `CONTEXTDIET_TODAY` overrides the day. `known_items` = all non-plugin-child-skill item ids; the "N new items" note only when the stored list was non-empty.
- Language precedence: `CONTEXTDIET_LANG` env, then config `lang`, then locale (`config::effective_lang`).
- Verification line (spec 8.4) NOT implemented: F7 marks transcript shape (skill listing, usage fields) UNVERIFIED, so a transcript check would be a guess. The only certain half (a plugin from `last-apply.json` re-enabled in settings means stay silent) yields no output, so there is no code for it either. Revisit after a real jsonl is inspected.
- Undo without a backup first copies the current file to a `.bak` and does not write at all when nothing of ours is left in it.
- Applying over a pending `last-apply.json` prints a one-line notice; the old backup file is kept.

## Task 7 transcript/stop notes
Controller rulings (resolve F7 UNVERIFIED items), to be confirmed on a real Claude Code in Task 10:
- Transcript = JSONL. Context fill = input + cache_creation_input + cache_read_input + output tokens of the LAST non-sidechain (`isSidechain` true skipped) line with a `message.usage` object; missing fields 0; bad lines skipped, never panic.
- Window is not in the transcript: config `context_window` (default 200000, 50000..=2000000, `config set`). Percent = floor(tokens*100/window), capped at 100. "≈X cheaper" X = tokens minus 15% of window (min 0).
- Only the last 256 KiB is read (first partial line dropped when not at offset 0; an unparseable last line is skipped). `transcript::read_tail(path, window)` takes the window as a parameter (config lives in hook.rs).
- `task_finished`: after the last user-typed line in the tail (string content or a `text` block), any of: TodoWrite with all todos completed (non-empty) or TaskUpdate status completed; Bash `git commit`/`gh pr create` or `cargo test|npm test|pnpm test|yarn test|pytest|go test` with a matching non-error tool_result. Sidechain lines ignored.
- Stop output reuses `hook::emit_user_message` (systemMessage channel, F3/D-F3, Stop rendering still UNVERIFIED). Silent when nothing to say; always exit 0.
- Session flags in `<data>/sessions/<fnv(session_id or transcript path)>.json`; files older than 14 days pruned best-effort on every stop. Threshold warning wins over the task-done suggestion in one call; each fires at most once per session (so both can fire across two calls).
- "(N new items)" suffix now "1 new item" in English (Turkish "yeni öğe" has no plural).

## Task 8 plugin packaging notes
- Layout: `.claude-plugin/marketplace.json` (name `contextdiet`, owner "Hayati Öztürk", one entry) on `main`; entry source = `{"source":"git-subdir","url":"https://github.com/hytztrk-ux/contextdiet.git","path":"plugin","ref":"release"}`. The `release` branch is built by CI (next task) and holds `plugin/` with prebuilt `plugin/bin/<target>/contextdiet[.exe]`; `main` only has `plugin/bin/cdiet` + README. `plugin.json` has no `version` (updates track commits; version lives in Cargo.toml only).
- Launcher `plugin/bin/cdiet` (POSIX sh, LF via `.gitattributes`, mode 100755): targets `linux-x64|linux-arm64|macos-x64|macos-arm64|windows-x64` (`.exe`). Missing binary: `hook ...` exits 0 silently, anything else prints one stderr line and exits 1. Hooks call it as `sh "${CLAUDE_PLUGIN_ROOT}/bin/cdiet" hook <event>` (timeout 30), so the exec bit is not needed.
- `/contextdiet` is `commands/contextdiet.md` with `disable-model-invocation: true` (0 tokens in the listing). The body uses `${CLAUDE_PLUGIN_ROOT}` (F2: substituted anywhere in the body, so Claude sees the real path and runs it via the Bash tool); fallback `cdiet` from PATH (F4: plugin `bin/` is on the Bash tool PATH). Unverified until Task 10: that the substitution really happens in command bodies.
- Profile flow: `profile candidates` (JSON: traits, Unsure items, `profile_model`, existing `profile`) and `profile save --model NAME [--share]` (decisions JSON on stdin, validated against current candidates, exit 2 on bad input, atomic write of `.claude/contextdiet.local.json` or `.claude/contextdiet.json`). `rules::load_profile`: local wins over shared; malformed file = absent. A profile only decides items whose rule verdict is Unsure (rules are never overridden) and still respects enabled/locked/Toggle::None. `scan --json` has `profile: {model,date}|null`; text report prints "profile decided by <model> on <date>". `candidates` ignores the profile so `--redo` sees every item.
- Agent model (F8): a command cannot pass a model mechanically. `profile-advisor.md` has `model: sonnet` as the default and the command body tells Claude to pass `model` = configured `profile_model` on the Agent call (honoured only if Claude does so, alias only; `CLAUDE_CODE_SUBAGENT_MODEL_FORCE=1` overrides it). Determinism does not depend on this: once saved, the profile fixes the result regardless of model.
- Status line (F9): plugins cannot ship one, and the CLI has no status-line renderer, so `/contextdiet status` only explains and shows the manual `statusLine` shape; it edits nothing.
- `claude plugin validate ./plugin`: passes, one non-blocking ICON_MISSING warning (no icon.png; optional). `claude plugin validate .`: passes.
- Task 10 must check on a real session: `claude --plugin-dir ./plugin` with a copied binary, `/contextdiet` output, `/context` idle listing cost (<= ~100 tokens), `${CLAUDE_PLUGIN_ROOT}` expansion in the command body, Agent `model` override.

## Task 9 CI, release and docs notes
- `contextdiet statusline` (src/statusline.rs): stdin JSON -> one line `ctx N% · fixed ≈X[k]` (+ ` · /compact` when N >= `compact_threshold`). N = floor(`context_window.total_input_tokens` * 100 / `context_window_size`), capped at 100; project dir = `cwd`, else `workspace.current_dir`, else `workspace.project_dir`, else the process dir; `fixed` = `report.total_fixed`. Missing/invalid parts are omitted; garbage stdin gives a line without `ctx`; it always exits 0 and reads no transcript. `/contextdiet status` shows the manual `statusLine` snippet (`sh "<plugin root>/bin/cdiet" statusline`) and edits settings only with approval and a backup.
- `ci.yml`: fmt, clippy `-D warnings`, test on ubuntu/windows/macos, plus `sh -n plugin/bin/cdiet` on Linux. Not yet run on GitHub (no push); Windows runs of the integration tests are unverified.
- `release.yml`: on tag `v*` (or manual with `tag`). Five builds (musl for Linux), size gate 3145728 bytes, then one job assembles `plugin/bin/<dir>/` and force-pushes a single orphan commit (tag tree + binaries, without `.github/workflows` because the workflow token cannot create workflow files) to branch `release`, and attaches the binaries plus `SHA256SUMS` to the GitHub release. Untested until a real tag is pushed.
- README sample output comes from the release binary on a throwaway fixture; the "Measured results" section is deliberately a placeholder until Task 10.
- Docs say the `systemMessage` rendering of the two hook warnings is unconfirmed (F3) and that the status line is the guaranteed channel. The spec 8.4 verification line is not implemented and is not claimed.

## Final fix wave notes
- `@synced` plugins stay switchable (I7): the plugin loading reference documents that `"<name>@synced": false` in `enabledPlugins` turns a synced plugin off and that a project settings file can carry it (https://code.claude.com/docs/en/plugins/loading, "Control which synced plugins load"). Plugins an organization marks required (managed settings) cannot be disabled; those are `locked`.
- Plugin `Item.description` is one line per child skill (newline separated, in `children` order); the rules count a language for a plugin only from its name or from more than half of its skills.
- Undo record (`last-apply.json`) is cumulative: a later apply keeps the ORIGINAL `backup` and `before` and appends `changes`; `exact:false` is set when the file was edited between two applies. Undo restores the backup bytes verbatim only when the file hash equals `written_hash` and `exact` is not false; otherwise it removes only the recorded changes from the current file (after a backup of it).
- `.claude/contextdiet-backups/` gets a `.gitignore` of `*` when first created (`jsonfile::ensure_private_dir`).
- `apply::target_path` resolves a symlinked `settings.local.json` (only when it is a symlink, so no `\\?\` paths on Windows).
- Bad arguments under `hook` / `statusline` exit 0 silently; hook output goes through `hook::say` (ignores EPIPE).
- Release branch is a minimal orphan tree (plugin/, LICENSE, READMEs); the marketplace file stays on the default branch.
