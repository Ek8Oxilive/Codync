//! Lazy upstream MCP clients and tool catalog cache for `code_mode`.

use crate::mcp::PROTOCOL_VERSION;
use crate::mcp::remote::RemoteClient;
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{Mutex, OnceCell};

const DEFAULT_SEARCH_LIMIT: usize = 25;
const MAX_SEARCH_LIMIT: usize = 100;
const MAX_TOOL_PAGES: usize = 20;
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
const LOCAL_CALL_TIMEOUT: Duration = Duration::from_secs(120);
const HOST_API_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectorMeta {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: String,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolSummary {
    pub connector: String,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolDetail {
    pub connector: String,
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Value>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchReport {
    pub tools: Vec<ToolSummary>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Value>,
}

#[derive(Clone)]
pub(crate) enum LaunchSpec {
    LocalHostApi {
        port: u16,
        token: String,
    },
    RemoteHostApi {
        port: u16,
        token: String,
    },
    #[cfg(test)]
    DirectLocal {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
    },
}

enum UpstreamClient {
    Local(LocalClient),
    Remote(RemoteClient),
}

impl UpstreamClient {
    async fn request(&mut self, method: &str, params: Value) -> Result<(Value, bool)> {
        match self {
            Self::Local(client) => client.request(method, params).await,
            Self::Remote(client) => client.request(method, params).await.map(|v| (v, false)),
        }
    }
}

struct LocalClient {
    connector: String,
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: i64,
}

impl LocalClient {
    async fn spawn(connector: &str, command: &str, args: &[String], env: &BTreeMap<String, String>) -> Result<Self> {
        let mut cmd = Command::new(codync_agent::shell::program(command));
        cmd.args(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("could not start connector `{connector}`"))?;
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("connector `{connector}` stdin unavailable"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("connector `{connector}` stdout unavailable"))?;
        let mut client =
            Self { connector: connector.to_owned(), child, stdin, lines: BufReader::new(stdout).lines(), next_id: 1 };
        let init = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "codync-code-mode", "version": env!("CARGO_PKG_VERSION")},
        });
        let (reply, _) = client.request("initialize", init).await?;
        if !reply["protocolVersion"].is_string() {
            bail!("connector `{connector}` returned an invalid MCP handshake");
        }
        client.notify("notifications/initialized", json!({})).await?;
        Ok(client)
    }

    async fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        let mut wire = serde_json::to_vec(&json!({"jsonrpc": "2.0", "method": method, "params": params}))?;
        wire.push(b'\n');
        self.stdin.write_all(&wire).await?;
        self.stdin.flush().await?;
        Ok(())
    }

    /// Returns `(result, transport_broken)` so callers can drop a crashed process cleanly.
    async fn request(&mut self, method: &str, params: Value) -> Result<(Value, bool)> {
        let id = self.next_id;
        self.next_id += 1;
        let id_val = json!(id);
        let mut wire = serde_json::to_vec(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        wire.push(b'\n');
        if let Err(err) = self.stdin.write_all(&wire).await {
            bail!("writing to connector `{}` failed: {err}", self.connector);
        }
        if let Err(err) = self.stdin.flush().await {
            bail!("flushing connector `{}` failed: {err}", self.connector);
        }
        let conn = &self.connector;
        let read_reply = async {
            loop {
                let Some(line) = self.lines.next_line().await? else {
                    return Ok((Value::Null, true));
                };
                if line.len() > MAX_LINE_BYTES {
                    bail!("connector `{conn}` response exceeded maximum size");
                }
                let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
                if msg.get("id") != Some(&id_val) || msg.get("method").is_some() {
                    continue;
                }
                if let Some(err) = msg.get("error").filter(|e| !e.is_null()) {
                    let message = err["message"].as_str().map_or_else(|| err.to_string(), str::to_owned);
                    return Err(anyhow!("{message}"));
                }
                return Ok((msg["result"].clone(), false));
            }
        };
        match tokio::time::timeout(LOCAL_CALL_TIMEOUT, read_reply).await {
            Ok(Ok((_, true))) => Err(anyhow!("connector `{conn}` exited unexpectedly")),
            Ok(res) => res,
            Err(_) => bail!("connector `{conn}` timed out waiting for `{method}`"),
        }
    }
}

struct SlotState {
    client: Option<UpstreamClient>,
    tools: Option<Vec<ToolDetail>>,
}

struct ConnectorSlot {
    meta: ConnectorMeta,
    launch: LaunchSpec,
    state: Mutex<SlotState>,
}

impl ConnectorSlot {
    async fn ensure_tools(&self) -> Result<Vec<ToolDetail>> {
        let mut guard = self.state.lock().await;
        if let Some(tools) = &guard.tools {
            return Ok(tools.clone());
        }
        let tools = self.fetch_all_tools(&mut guard).await?;
        guard.tools = Some(tools.clone());
        Ok(tools)
    }

    async fn fetch_all_tools(&self, guard: &mut SlotState) -> Result<Vec<ToolDetail>> {
        self.ensure_client(guard).await?;
        let mut collected = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_TOOL_PAGES {
            let params = cursor.as_deref().map_or_else(|| json!({}), |c| json!({"cursor": c}));
            let res = self.send_locked(guard, "tools/list", params).await?;
            let list = res["tools"]
                .as_array()
                .ok_or_else(|| anyhow!("connector `{}` returned an invalid tools/list response", self.meta.id))?;
            for item in list {
                let Some(name) = item["name"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                collected.push(ToolDetail {
                    connector: self.meta.id.clone(),
                    name: name.to_owned(),
                    description: item["description"].as_str().unwrap_or_default().to_owned(),
                    input_schema: item
                        .get("inputSchema")
                        .filter(|v| !v.is_null())
                        .cloned()
                        .unwrap_or_else(|| json!({"type": "object", "properties": {}})),
                    annotations: item.get("annotations").filter(|v| !v.is_null()).cloned(),
                });
            }
            match res["nextCursor"].as_str().filter(|s| !s.is_empty()) {
                Some(next) => cursor = Some(next.to_owned()),
                None => break,
            }
        }
        Ok(collected)
    }

    async fn call_tool(&self, tool: &str, arguments: Value) -> Result<Value> {
        let mut guard = self.state.lock().await;
        self.ensure_client(&mut guard).await?;
        let params = json!({
            "name": tool,
            "arguments": if arguments.is_object() { arguments } else { json!({}) },
        });
        self.send_locked(&mut guard, "tools/call", params).await
    }

    async fn send_locked(&self, guard: &mut SlotState, method: &str, params: Value) -> Result<Value> {
        let Some(client) = &mut guard.client else {
            bail!("connector `{}` is not connected", self.meta.id);
        };
        match client.request(method, params).await {
            Ok((val, false)) => Ok(val),
            Ok((_, true)) => {
                guard.client = None;
                bail!("connector `{}` disconnected", self.meta.id);
            }
            Err(err) => {
                // Only drop client state if child exited; if it answered a JSON-RPC error, keep it alive.
                if let UpstreamClient::Local(local) = client
                    && local.child.try_wait().ok().flatten().is_some()
                {
                    guard.client = None;
                }
                Err(err)
            }
        }
    }

    async fn ensure_client(&self, guard: &mut SlotState) -> Result<()> {
        if let Some(UpstreamClient::Local(local)) = &mut guard.client
            && local.child.try_wait().ok().flatten().is_some()
        {
            guard.client = None;
        }
        if guard.client.is_some() {
            return Ok(());
        }
        let client = match &self.launch {
            LaunchSpec::LocalHostApi { port, token } => {
                let (command, args, env) = fetch_local_runtime(*port, token, &self.meta.id).await?;
                UpstreamClient::Local(LocalClient::spawn(&self.meta.id, &command, &args, &env).await?)
            }
            LaunchSpec::RemoteHostApi { port, token } => {
                UpstreamClient::Remote(RemoteClient::new(self.meta.id.clone(), *port, token.clone()))
            }
            #[cfg(test)]
            LaunchSpec::DirectLocal { command, args, env } => {
                UpstreamClient::Local(LocalClient::spawn(&self.meta.id, command, args, env).await?)
            }
        };
        guard.client = Some(client);
        Ok(())
    }
}

type Catalog = (Vec<ConnectorMeta>, HashMap<String, Arc<ConnectorSlot>>);

enum CatalogSource {
    HostApi {
        bot: String,
        port: u16,
        token: String,
    },
    #[cfg(test)]
    Static(Vec<(ConnectorMeta, LaunchSpec)>),
}

pub(crate) struct UpstreamPool {
    source: CatalogSource,
    catalog: OnceCell<Catalog>,
}

impl UpstreamPool {
    pub(crate) fn new(bot: String, port: u16, token: String) -> Self {
        Self { source: CatalogSource::HostApi { bot, port, token }, catalog: OnceCell::new() }
    }

    #[cfg(test)]
    pub(crate) fn from_specs(specs: Vec<(ConnectorMeta, LaunchSpec)>) -> Self {
        Self { source: CatalogSource::Static(specs), catalog: OnceCell::new() }
    }

    async fn ensure_catalog(&self) -> Result<&Catalog> {
        self.catalog
            .get_or_try_init(|| async {
                let specs = match &self.source {
                    CatalogSource::HostApi { bot, port, token } => {
                        fetch_code_mode_connectors(*port, token, bot).await?
                    }
                    #[cfg(test)]
                    CatalogSource::Static(specs) => specs.clone(),
                };
                let mut metas = Vec::with_capacity(specs.len());
                let mut slots = HashMap::with_capacity(specs.len());
                for (meta, launch) in specs {
                    let id = meta.id.clone();
                    metas.push(meta.clone());
                    slots.insert(
                        id,
                        Arc::new(ConnectorSlot {
                            meta,
                            launch,
                            state: Mutex::new(SlotState { client: None, tools: None }),
                        }),
                    );
                }
                Ok((metas, slots))
            })
            .await
    }

    pub(crate) async fn list_connectors(&self) -> Result<Vec<ConnectorMeta>> {
        let (metas, _) = self.ensure_catalog().await?;
        Ok(metas.clone())
    }

    pub(crate) async fn has_connector(&self, id: &str) -> Result<bool> {
        let (_, slots) = self.ensure_catalog().await?;
        Ok(slots.contains_key(id))
    }

    pub(crate) async fn search_tools(
        &self,
        connector: Option<&str>,
        query: Option<&str>,
        limit: Option<usize>,
    ) -> Result<SearchReport> {
        let (metas, slots) = self.ensure_catalog().await?;
        let target_slots: Vec<Arc<ConnectorSlot>> = if let Some(id) = connector.filter(|s| !s.is_empty()) {
            let slot = slots.get(id).ok_or_else(|| anyhow!("connector `{id}` is not enabled for this bot"))?;
            vec![slot.clone()]
        } else {
            metas.iter().filter_map(|m| slots.get(&m.id).cloned()).collect()
        };

        let terms: Vec<String> =
            query.unwrap_or_default().split_whitespace().map(str::to_lowercase).filter(|s| !s.is_empty()).collect();
        let cap = limit.unwrap_or(DEFAULT_SEARCH_LIMIT).clamp(1, MAX_SEARCH_LIMIT);

        let mut tools = Vec::new();
        let mut errors = Vec::new();
        for slot in target_slots {
            match slot.ensure_tools().await {
                Ok(list) => {
                    for tool in list {
                        if matches_terms(&tool, &terms) {
                            tools.push(ToolSummary {
                                connector: tool.connector,
                                name: tool.name,
                                description: tool.description,
                            });
                            if tools.len() >= cap {
                                return Ok(SearchReport { tools, errors });
                            }
                        }
                    }
                }
                Err(err) => {
                    errors.push(json!({"connector": slot.meta.id, "error": format!("{err:#}")}));
                }
            }
        }
        Ok(SearchReport { tools, errors })
    }

    pub(crate) async fn get_tool(&self, connector: &str, tool_name: &str) -> Result<ToolDetail> {
        let (_, slots) = self.ensure_catalog().await?;
        let slot =
            slots.get(connector).ok_or_else(|| anyhow!("connector `{connector}` is not enabled for this bot"))?;
        let tools = slot.ensure_tools().await?;
        tools
            .into_iter()
            .find(|t| t.name == tool_name)
            .ok_or_else(|| anyhow!("tool `{tool_name}` was not found on connector `{connector}`"))
    }

    pub(crate) async fn call_raw(&self, connector: &str, tool_name: &str, arguments: Value) -> Result<Value> {
        let (_, slots) = self.ensure_catalog().await?;
        let slot =
            slots.get(connector).ok_or_else(|| anyhow!("connector `{connector}` is not enabled for this bot"))?;
        slot.call_tool(tool_name, arguments).await
    }

    pub(crate) async fn call(&self, connector: &str, tool_name: &str, arguments: Value) -> Result<Value> {
        let raw = self.call_raw(connector, tool_name, arguments).await?;
        unwrap_call_result(raw).map_err(|msg| anyhow!("{msg}"))
    }
}

fn matches_terms(tool: &ToolDetail, terms: &[String]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let name = tool.name.to_lowercase();
    let desc = tool.description.to_lowercase();
    terms.iter().all(|t| name.contains(t) || desc.contains(t))
}

/// Converts a standard MCP `tools/call` result into concise JS-friendly data, turning `isError: true` into an `Err`.
pub(crate) fn unwrap_call_result(raw: Value) -> std::result::Result<Value, String> {
    if raw["isError"] == true {
        let msg = extract_text_blocks(&raw["content"]).unwrap_or_else(|| raw.to_string());
        return Err(if msg.is_empty() { "tool call failed".to_owned() } else { msg });
    }
    if let Some(structured) = raw.get("structuredContent").filter(|v| !v.is_null()) {
        return Ok(structured.clone());
    }
    if let Some(items) = raw["content"].as_array() {
        if items.len() == 1 && items[0]["type"] == "text" {
            let text = items[0]["text"].as_str().unwrap_or_default();
            if let Ok(parsed) = serde_json::from_str::<Value>(text)
                && matches!(
                    parsed,
                    Value::Object(_) | Value::Array(_) | Value::Bool(_) | Value::Number(_) | Value::Null
                )
            {
                return Ok(parsed);
            }
            return Ok(Value::String(text.to_owned()));
        }
        if !items.is_empty() && items.iter().all(|i| i["type"] == "text") {
            let text = extract_text_blocks(&raw["content"]).unwrap_or_default();
            return Ok(Value::String(text));
        }
    }
    Ok(raw)
}

fn extract_text_blocks(content: &Value) -> Option<String> {
    let items = content.as_array()?;
    let texts: Vec<&str> = items.iter().filter(|i| i["type"] == "text").filter_map(|i| i["text"].as_str()).collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

async fn fetch_code_mode_connectors(port: u16, token: &str, bot: &str) -> Result<Vec<(ConnectorMeta, LaunchSpec)>> {
    let res = crate::http()
        .post(format!("http://127.0.0.1:{port}/api/codeModeConnectors"))
        .bearer_auth(token)
        .json(&json!({"botId": bot}))
        .timeout(HOST_API_TIMEOUT)
        .send()
        .await
        .map_err(|e| anyhow!("can't reach the Codync host: {e}"))?;
    let ok = res.status().is_success();
    let v: Value = res.json().await?;
    if !ok {
        bail!("{}", v["error"].as_str().unwrap_or("the Codync host refused codeModeConnectors"));
    }
    let items = v["items"].as_array().ok_or_else(|| anyhow!("invalid connector list from host"))?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(id) = item["id"].as_str().filter(|s| !s.is_empty()) else { continue };
        let kind = item["kind"].as_str().unwrap_or("remote");
        let meta = ConnectorMeta {
            id: id.to_owned(),
            name: item["name"].as_str().unwrap_or(id).to_owned(),
            description: item["description"].as_str().unwrap_or_default().to_owned(),
            kind: kind.to_owned(),
        };
        let launch = if kind == "local" {
            LaunchSpec::LocalHostApi { port, token: token.to_owned() }
        } else {
            LaunchSpec::RemoteHostApi { port, token: token.to_owned() }
        };
        out.push((meta, launch));
    }
    Ok(out)
}

async fn fetch_local_runtime(
    port: u16,
    token: &str,
    connector: &str,
) -> Result<(String, Vec<String>, BTreeMap<String, String>)> {
    let res = crate::http()
        .post(format!("http://127.0.0.1:{port}/api/connectorRuntime"))
        .bearer_auth(token)
        .json(&json!({"id": connector}))
        .timeout(HOST_API_TIMEOUT)
        .send()
        .await
        .map_err(|e| anyhow!("can't reach the Codync host: {e}"))?;
    if !res.status().is_success() {
        bail!("Connector credentials unavailable; check Credentials in Codync");
    }
    let v: Value = res.json().await?;
    let command = v["command"].as_str().ok_or_else(|| anyhow!("Not a local connector"))?.to_owned();
    let args = v["args"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    let mut env = BTreeMap::new();
    for (k, val) in v["env"].as_object().into_iter().flatten() {
        if let Some(s) = val.as_str() {
            env.insert(k.clone(), s.to_owned());
        }
    }
    Ok((command, args, env))
}
