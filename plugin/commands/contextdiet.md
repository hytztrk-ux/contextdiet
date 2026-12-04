---
description: Cut token use from installed skills, plugins and MCP servers (scan, apply, undo, profile, settings, status)
argument-hint: "[scan | apply | undo | profile [--redo|--share] | settings [KEY [VALUE]] | status]"
disable-model-invocation: true
---
Arguments: `$ARGUMENTS` (empty means `scan`).

Run commands with the Bash tool in the current project directory. Launcher: `sh "${CLAUDE_PLUGIN_ROOT}/bin/cdiet"` (below `CD`). If that path looks unexpanded, use `cdiet` from PATH instead. Show command output verbatim and add no commentary, unless a step below says to ask.

- scan (default): run `CD scan`.
- apply: run `CD apply --dry-run` and show it. Ask the user to confirm. Only after a clear yes, run `CD apply --yes` and show it. Otherwise stop.
- undo: run `CD undo`.
- settings: no further arguments: `CD config get`. One argument KEY: `CD config get KEY`. KEY VALUE: `CD config set KEY VALUE`.
- status: do not run anything and do not edit any settings file. Explain: Claude Code plugins cannot ship a status line; it is a user setting (`statusLine` in `~/.claude/settings.json`) that receives session JSON on stdin and prints one line. `CD statusline` is that script: it prints context fill and the fixed per-turn cost, e.g. `ctx 43% · fixed ≈12.4k`, and appends ` · /compact` once the fill reaches the configured `compact_threshold`. It reads no transcript and costs no model tokens. Show this snippet for the user to add by hand, with `<plugin root>` replaced by the real plugin root path (forward slashes) and `settings.json` backed up first:
  `"statusLine": {"type": "command", "command": "sh \"<plugin root>/bin/cdiet\" statusline"}`
  Change `settings.json` only if the user clearly asks and approves; then back it up first, keep every other key, and never replace an existing `statusLine` without asking.
- profile: decides items the rules are unsure about, once per project.
  1. Run `CD profile candidates`. If its `profile` is not null and `--redo` was not given, show the profile (model, date, decisions) and stop.
  2. If `items` is empty, say so and stop.
  3. Start the `profile-advisor` agent (Agent tool) with the candidates JSON as the prompt, passing `model` = the JSON's `profile_model` if the tool allows it.
  4. Show its result as a table: item, keep/off, one-line reason. Ask the user to approve; apply their edits if any.
  5. After approval pipe the decisions array to `CD profile save --model <profile_model>` (add `--share` if given) via stdin, show the output, and offer `apply`.
