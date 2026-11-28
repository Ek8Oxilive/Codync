# Update plan

A switch under a bot's message box (desktop app) that asks the bot to keep its task list for every request.

## Without it

A bot keeps a checklist with the `chat` server's `update_plan` (or its agent's own ACP plan) when it judges the work
long enough: the `plan` entry of a turn ([host](../../host/src/chat/plan.rs)). The desktop app shows the latest
turn's list above the message box while the bot works or a step is open, and drops it once a newer turn writes none
([`currentPlan`](../../apps/desktop/src/renderer/views/chat/chat-status.ts)).

## With it

- **Setting.** `planMode` on the bot (`updateBot`, off by default), saved with its settings, so it survives restarts.
  The switch is a pill beside **+** in the bot's chat box, filled while on. Not in a group, a thread's box or the box
  under an artifact.
- **The request.** While on, the host appends a `[Codync: …]` line to the prompt of every turn of the bot's own chat
  (`chat::plan::ALWAYS`): keep the list even for short work, carry an open one on or replace it. The user's message in
  the transcript stays as written. A turn already running hears it from the next one; the agent's own `/command`,
  rooms, routine runs, other bots' requests, workflow steps and threads don't get it.
- **The list stays.** The latest list stays above the message box until every step is completed, across messages and
  while background work runs. A newer list replaces it; an empty one clears it. A finished list leaves once the bot
  is idle.

The line is a request, not a guarantee: the agent decides whether to call the tool. A list older than the chat
history the app has loaded doesn't show.

## Clients and hosts

Desktop app only. iPhone, Android and the terminal UI have no switch and no checklist card; the mode, once on, also
applies to what they send, and their edits leave it alone. The field is additive (no `minApp` change). The desktop
app hides the switch for a host that doesn't report `planMode`.

Analytics: `bot_updated` with `planMode` ([events](../reference/analytics-events.md)).
