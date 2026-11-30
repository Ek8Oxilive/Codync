# Code Mode MCP

A per-bot switch in Bot Settings → Connectors (desktop app) that exposes a bot's active MCP connectors through a
single lightweight `code_mode` MCP server instead of injecting every connector's full tool schemas up front.

## Without it

When a bot starts an agent session, [`Actor::mcp_servers`](../../host/src/agent/bot/session.rs) passes one MCP server
entry per active connector (`codync-host mcp local` or `codync-host mcp remote`), loading all connector tool schemas
directly into the agent's initial context.

## With it

- **Setting.** `mcpCodeMode` on [`BotConfig`](../../host/src/store/model.rs) (off by default, additive for older phone
  and desktop clients), saved with the bot's settings. Toggling it restarts the bot's agent before the next turn.
- **Single compact server.** When `mcpCodeMode` is on and the bot has at least one active non-Composio connector,
  `Actor::mcp_servers` injects only `code_mode` (`codync-host mcp code-mode --bot <id>`) in place of the individual
  connector entries (`notion`, `outlook-mail`, etc.). Composio and Codync's built-in servers (`chat`, `team`, `manage`,
  `memory`, `routines`, `workflows`, `computer`, `connectors`) stay unchanged.
- **On-demand discovery & sandboxed JS execution.** [`code_mode`](../../host/src/mcp/code_mode.rs) exposes four small
  tools (`list_connectors`, `search_tools`, `get_tool`, `run_code`):
  - Connectors are discovered via the loopback-only `codeModeConnectors` host endpoint and started lazily on first use,
    reusing Codync's local (`connectorRuntime` vault/1Password resolution) and remote (`RemoteClient` with
    OAuth/headers/SSE+Streamable HTTP) transports.
  - `run_code` executes JavaScript inside a bounded `boa_engine` sandbox exposing `mcp.listConnectors()`,
    `mcp.searchTools()`, `mcp.getTool()`, `mcp.call()`, `mcp.callRaw()`, and `console.*`, so agents can filter,
    transform, or chain connector calls before returning compact data to the context window.

## Clients and hosts

Desktop app switch in [`BotEditorView.tsx`](../../apps/desktop/src/renderer/views/bots/BotEditorView.tsx) (hidden for
hosts that don't report `mcpCodeMode`). The field is additive on `BotConfig` (`#[serde(default)]`, no `minApp` change);
mobile apps and TUI preserve existing values on edits.

Analytics: `bot_updated` with `mcpCodeMode` ([events](../reference/analytics-events.md)).
