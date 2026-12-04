---
name: context-diet
description: Use when the user asks why Claude is burning tokens or quota, pastes or attaches a /context breakdown, asks which plugins, skills or connectors to turn off, or asks whether to start a new chat or compact.
---

# Context Diet

Turn a `/context` breakdown into a short, honest answer to three questions: what is
re-read on every turn, what the user can actually turn off, and whether this chat has
become too expensive to continue.

## 1. Get real numbers first

Work only from a `/context` breakdown the user pasted or attached in this conversation.
If there is none, ask them to type `/context`, copy the output and send it. Do not
estimate the breakdown from memory or from the tool list you can see, and do not invent
numbers. If the output is cut off, say which part is missing and use what is there.

## 2. Read the breakdown

- **Per-turn load** = every category except free space, the autocompact buffer and
  anything marked "deferred". Deferred tools are not in context; they cost nothing until
  one is used. Say this once, because users often count them.
- **Fixed load** = per-turn load minus Messages. This is paid again on every turn,
  whatever the user types.
- Group the MCP tool rows by server and add them up. Group the skill rows by their
  source (each plugin, built-in, synced from the account) and add them up.
- The tool table does not say which tools are loaded and which are deferred. Compare the
  per-server sums with the "MCP tools" and "MCP tools (deferred)" totals and say plainly
  when you cannot tell which servers are the loaded ones.

## 3. Sort every item into one of three kinds

| Kind | Examples | What to say |
| :- | :- | :- |
| Cannot be changed | System prompt, system tools | Name the size once; do not suggest fixes. |
| Can be turned off by the user | Plugins and their skills, connectors, optional features such as browser or computer control | Give ≈ tokens per turn for each. |
| The conversation | Messages | Grows with every turn; fixed only by compacting or a new chat. |

## 4. Recommend, with numbers

- List at most five things to turn off, largest first, each with "≈N tokens per turn".
- Never recommend turning off something this conversation has used, or something the
  user says they rely on. If you cannot tell whether they use an item, ask which of the
  listed items they do not need for this kind of work instead of guessing.
- Skill listings are usually a small share (often a few percent). If they are small
  here, say so directly rather than suggesting the user uninstall plugins for a saving
  that will not be felt.
- You cannot switch anything off yourself. In the Claude app, plugins are managed under
  Customize > Plugins and apply to the whole account, not to one project. For connectors
  and optional features, point to the app's settings without naming a menu path you have
  not been shown.

## 5. Is this chat too expensive now?

Every turn re-reads the whole per-turn load, so cost ≈ per-turn load × number of turns.
- Messages above ≈50k tokens, or per-turn load above ≈120k: recommend finishing the
  current step, then compacting (where `/compact` exists) or starting a new chat.
- When recommending a new chat, offer a handoff note the user can paste there: the goal,
  decisions made, file and repository locations, what is done, the next step. Keep it
  under 200 words. Write it only if they say yes.
- If the user also shares an `/explain-usage` result, use its request count to show the
  multiplication (per-turn load × requests), and say the split is an estimate.

## 6. Answer format

Reply in the user's language. One small table (item, ≈tokens per turn, share, can it be
changed), then three or four short bullets: the biggest fixed cost, what to turn off,
what to do about this chat. Mark every figure you derived with "≈". State what you could
not determine. No promises about quota percentages: the weekly limit is not published in
tokens.
