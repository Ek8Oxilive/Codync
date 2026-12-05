# Bot mentions in a private chat

In a chat with one bot, typing `@` in the desktop composer opens a filterable list of the other bots, and a message that @-mentions one makes the chat's bot ask it.

## What the user sees

- Private chat: the `@` list holds every visible bot (not a group, not hidden, not the chat's own bot). The placeholder reads "Ask {name} · @ to ask another bot".
- Group: the list stays the group's members ([groups and replies](groups-and-replies.md)).
- The chat's bot calls `message_bot`, the "message sent" card appears, and the answer comes back into this conversation like any bot that was asked.

## How the host routes it (`host/src/chat/mentions.rs`, `agent/bot/turn.rs`)

- It scans a user message sent to the bot's own chat for `@Name` of another bot: the full name, or the name without spaces, or its first word. The full name wins.
- Not routed: threads, routines, groups, and bots on the `plain` agent.
- After the message the host appends a note `[Codync: the user @-mentioned X (id ...) ... Ask each with message_bot ...]`. The transcript keeps the user's text as typed.
- In a group a mentioned bot that is not a member is not routed.

## Client pieces

- Desktop: `BotMirror.mentionable(chat)` (`apps/desktop/src/renderer/store/bot-mirror.ts`), `Composer.tsx`, `MentionMenu` (prop `group`).
- iPhone, Android and the TUI have no list yet: typing `@Name` by hand works, the host routes it the same.

## Protocol

Strictly additive: no new wire field, `MIN_APP` and `MIN_HOST` unchanged.
