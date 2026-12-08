# Local AI

Bots can run on AI models installed on this computer, with no cloud account: pick the agent **Local AI** for a bot, then one of the models listed.

## How it works

Nothing new drives the model. Local AI is the agent `local` (`host/crates/agent/src/backends/catalog.rs`): **OpenCode's registry build**, which Codync already speaks ACP to, started with a config the host writes (`OPENCODE_CONFIG_CONTENT`, `host/src/agent/local_ai.rs`). So a bot's MCP servers (chat, memory, team, connectors…), tools, permissions, modes and plan threads work as they do for OpenCode.

- **Detection.** When the agent starts, the host asks each usual server for its models (`GET <address>/models`, 0.9 s each, in parallel) and keeps the ones that answer: Ollama `127.0.0.1:11434`, LM Studio `:1234`, llama.cpp `llama-server` `:8080`, vLLM `:8000`, Jan `:1337`, KoboldCpp `:5001`. Each becomes an OpenCode provider (`ollama/qwen3:8b`, `lmstudio/…`) holding its models, so the bot's model picker lists them. The config enables only these providers: the cloud ones the user set up for OpenCode don't appear in a local bot's picker.
- **Your own server.** Any OpenAI-compatible address (vLLM or LocalAI on another machine, a GPU box on the network): Settings > Local AI > *Your own server* checks it (`localAi` with `url`, `key`) and keeps it as the agent's saved variables `LOCAL_AI_URL` and `LOCAL_AI_API_KEY` (`setAgentEnv`, the vault), the key never coming back to a client (`hasKey` only). It appears as the provider `custom`.
- **No server up.** The bot says so (`not set up`: start Ollama, LM Studio or llama-server, or add a server) instead of starting an agent with nothing to talk to.
- **Isolation.** The registry build runs on a database of its own (`~/.codync/local-ai/opencode.db`): on the user's, its first start would migrate their OpenCode 1.x sessions one way ([OpenCode](../upstream-agents/opencode.md)). OpenCode itself needn't be installed: the host downloads the registry build on first use.
- **Read only.** A plan thread holds it like OpenCode (`Hold::Gate`): edits denied, every command asked.

## What tools work

A model must support tool calling for a bot to use its MCP tools. Many small local models don't, or call them badly: such a bot answers in text but its tools (memory, chat, connectors) won't run reliably. Prefer a model Ollama or LM Studio lists as supporting tools (Qwen3, Llama 3.1+, Mistral, gpt-oss…).

## Clients

The agent is listed by the host, so every client can pick it for a bot (desktop, iPhone, Android, terminal), and every phone app can run a bot on it. Seeing the servers and adding your own is **desktop only** (Settings > Local AI, this computer only; `localAi` is loopback only): a phone can't reach this computer's local servers by itself, and typing an address and a key belongs at the computer.

## Analytics

`local_ai_checked` ([events](../reference/analytics-events.md)): servers found, whether an address was typed; never an address, a key or a model.

## Checks

`host/src/agent/local_ai.rs` tests: both list shapes, the address rules, the generated config, the key kept from clients, and a fake OpenAI-compatible server (with and without a key). Not run against a real Ollama or LM Studio: none was installed on the computer where it was written.
