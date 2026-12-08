# Fork features

What this fork (branch `deploy`) adds to upstream Codync. Every upstream merge keeps all of them; when upstream adds an equivalent or a conflict can't keep one, stop and ask.

| Feature | Where | Notes |
|---|---|---|
| Task checklist (`update_plan`) and its card above the message box | host, desktop, iOS, Android, TUI | |
| Chat quota bar, pace mark and day n/7, white/orange/red levels, provider tint | desktop `views/chat`, `usage/quota-pace.ts` | |
| Settings > Usage with the same bars | desktop | |
| Reset countdown in days from 24 h | desktop, notch island | |
| Antigravity limits ordered Gemini, Argon, Claude | host `usage` | |
| A usage event with no reset time keeps the known one | host `usage` | |
| [Changes tab](features/changes.md) (`g`) | host `changes.rs`, desktop | |
| [Pull requests tab](features/pull-requests.md) (`p`) | host `pulls.rs`, desktop | this computer only |
| [Scripts tab](features/project-scripts.md) (`r`) | host `scripts.rs`, `dev_servers` (`start_script`, `by_user`), desktop | this computer only |
| Panel chooser keys work wherever the focus is | desktop `use-chooser-keys.ts` | |
| [Update plan switch](features/update-plan.md) under the message box; an open list stays between messages | host `planMode`, `chat::plan::ALWAYS`, `agent/bot/turn.rs`; desktop `Composer.tsx`, `chat-status.ts` | switch on desktop only |
| [Code Mode MCP](features/mcp-code-mode.md) switch per bot in Connectors | host `mcpCodeMode`, `mcp/code_mode.rs`, `agent/bot/session.rs`; desktop `BotEditorView.tsx` | switch on desktop only |
| [Bot mentions](features/bot-mentions.md) @ list of other bots in a private chat; the chat's bot asks the mentioned one | host `chat/mentions.rs`, `agent/bot/turn.rs`; desktop `Composer.tsx`, `bot-mirror.ts` | list on desktop only; `@Name` typed by hand works everywhere |
| [Local AI](features/local-ai.md) agent: bots run on Ollama, LM Studio, llama.cpp, vLLM or the user's own OpenAI-compatible server | host `agent/local_ai.rs`, `backends/catalog.rs` (`local`), `agent/bot/session.rs`; desktop Settings > Local AI (`LocalAiSettingsView.tsx`) | picking the agent works on every client; the servers page is desktop only |

The official phone apps must keep connecting: fork changes to the phone and host protocol are additive only ([compatibility](reference/compatibility.md)).
