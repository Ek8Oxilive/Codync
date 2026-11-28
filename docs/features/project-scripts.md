# Scripts tab

A fork feature of the desktop app (no iPhone, Android or terminal UI view). The panel beside a chat or a thread has a **Scripts** tab (key `r`) listing the scripts of the folder the bot works in and of its subfolders, two levels down:

| File | Run with |
|---|---|
| `package.json` `scripts` | `npm`, `pnpm`, `yarn` or `bun run`, after the closest lock file |
| `deno.json` `tasks` | `deno task` |
| `composer.json` `scripts` | `composer run-script` |
| `Makefile` targets | `make` |
| `justfile` recipes without arguments | `just` |

Each row shows the command and what the file says it runs. Nothing runs until one of its buttons is clicked:

- **Run in a terminal:** a new [Terminal](../design/ui-conventions.md) tab in the bot's folder, given the command (`cd` first for a subfolder).
- **Start as a dev server:** the host runs it as one of the bot's [dev servers](dev-servers.md), listed at the top of the tab and in Details, with its ports, logs, stop and restart.

## Host: `botScripts`, `botScriptStart`

`{botId}` → `{scripts: [{kind, folder, name, body, digest, command, line}], truncated}` and `{botId, kind, folder, name, digest}` → `{id}` (`host/src/scripts.rs`). Additive: no `minApp` change.

The project is not trusted:

- **this computer only** (loopback, an SSH tunnel included): paired phones can't call them;
- listing reads files and runs nothing; links aren't followed, installed and built folders (`node_modules`, `target`, `dist`…) and dot folders are skipped, and it is bounded (200 folders, 200 scripts, 256 KB per file);
- a name is only letters, digits and `_ . : / @ -`, starting with a letter or digit, so it can't be an option or shell syntax;
- the client never sends a command or a path: it names a script it was shown, with the digest of what it read. The host reads the files again and refuses one that changed (a terminal run checks the same way before typing);
- a script started as a dev server **never starts again by itself** after a host restart, and counts as not approved: a bot that starts the same command under Ask gets its own card. Restart in Dev servers runs the command again, as it reads then.

What remains: running a script runs the project's code as the user, outside any sandbox the bot's agent has, and a bot can write that code. The digest covers the script's own text (with npm's `pre` and `post` hooks), not the files it calls, a Makefile target's dependencies or the runner's settings (`.npmrc`). Under Ask, the click is the approval.
