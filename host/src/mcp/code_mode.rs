//! `code_mode` stdio MCP server: exposes a bot's active MCP connectors through 4 compact tools
//! (`list_connectors`, `search_tools`, `get_tool`, `run_code`) so connector schemas stay out of the
//! initial agent prompt and results can be filtered in sandboxed JavaScript before returning.

mod sandbox;
mod upstream;

use crate::mcp::PROTOCOL_VERSION;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use upstream::UpstreamPool;

pub const INSTRUCTIONS: &str = "Access this bot's active MCP connectors on demand through compact tools instead of \
loading every connector's tool schemas up front. Use `list_connectors` to see enabled connectors, `search_tools` to \
find matching tools by name or description, `get_tool` to inspect a tool's `inputSchema`, and `run_code` to execute \
sandboxed JavaScript that calls tools via `mcp.call(connector, tool, args)` (or `await mcp.call(...)`) and filters or \
aggregates results before returning.";

pub fn tools() -> Value {
    json!([
        {
            "name": "list_connectors",
            "description": "List the active MCP connectors enabled for this bot (`id`, `name`, `description`, `kind`).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "search_tools",
            "description": "Search tools across this bot's active connectors without returning full parameter schemas. Matches all space-separated keywords in `query` against tool names and descriptions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "connector": {"type": "string", "description": "Optional connector id from `list_connectors` to limit the search."},
                    "query": {"type": "string", "description": "Optional space-separated keywords matched against tool names and descriptions."},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Maximum number of tools to return (default 25, max 100)."}
                }
            },
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "get_tool",
            "description": "Return the full definition and `inputSchema` of one tool on an active connector.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "connector": {"type": "string", "description": "Connector id from `list_connectors`."},
                    "tool": {"type": "string", "description": "Exact tool name from `search_tools`."}
                },
                "required": ["connector", "tool"]
            },
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "run_code",
            "description": "Run sandboxed JavaScript inside `(async () => { ... })()` with `mcp` and `console` globals. Helpers: `mcp.listConnectors()`, `mcp.searchTools(connector?, query?, limit?)`, `mcp.getTool(connector, tool)`, `mcp.call(connector, tool, args?)`, `mcp.callRaw(connector, tool, args?)`. Both `await mcp.call(...)` and synchronous `mcp.call(...)` work. Use `return ...` to return filtered JSON data or `console.log(...)` for text output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": {"type": "string", "description": "JavaScript body executed inside `(async () => { ... })()`. Use `return` to return filtered results."}
                },
                "required": ["code"]
            },
            "annotations": {"readOnlyHint": false},
        }
    ])
}

/// Serves the `code_mode` stdio MCP server for `bot` until stdin closes.
pub async fn serve(bot: String, port: u16) -> Result<()> {
    let token = tokio::fs::read_to_string(crate::service::data_dir().join("token")).await.unwrap_or_default();
    let pool = Arc::new(UpstreamPool::new(bot, port, token.trim().to_owned()));
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let (replies, mut outbox) = mpsc::unbounded_channel::<Value>();
    tokio::spawn(async move {
        let mut out = tokio::io::stdout();
        while let Some(msg) = outbox.recv().await {
            let mut line = serde_json::to_vec(&msg)?;
            line.push(b'\n');
            out.write_all(&line).await?;
            out.flush().await?;
        }
        anyhow::Ok(())
    });

    let available_tools = tools();
    let mut running = HashMap::<String, tokio::task::AbortHandle>::new();
    while let Some(line) = lines.next_line().await? {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").filter(|id| !id.is_null()).cloned() else {
            if msg["method"] == "notifications/cancelled"
                && let Some(request) = running.remove(&msg["params"]["requestId"].to_string())
            {
                request.abort();
            }
            continue;
        };
        running.retain(|_, request| !request.is_finished());
        let key = id.to_string();
        let (replies, pool, available_tools) = (replies.clone(), pool.clone(), available_tools.clone());
        let request = tokio::spawn(async move {
            let params = &msg["params"];
            let reply = match msg["method"].as_str().unwrap_or_default() {
                "initialize" => Ok(json!({
                    "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL_VERSION),
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "codync-code-mode", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                })),
                "ping" => Ok(json!({})),
                "tools/list" => Ok(json!({"tools": available_tools})),
                "tools/call" => Ok(dispatch_call(&pool, params).await),
                method => Err(json!({"code": -32601, "message": format!("unknown method {method}")})),
            };
            let _ = replies.send(match reply {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
            });
        });
        running.insert(key, request.abort_handle());
    }
    Ok(())
}

async fn dispatch_call(pool: &Arc<UpstreamPool>, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let args = params.get("arguments").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
    match execute_tool(pool, name, &args).await {
        Ok(value) => json!({"content": [{"type": "text", "text": value.to_string()}]}),
        Err(err) => json!({"content": [{"type": "text", "text": format!("{err:#}")}], "isError": true}),
    }
}

async fn execute_tool(pool: &Arc<UpstreamPool>, name: &str, args: &Value) -> Result<Value> {
    match name {
        "list_connectors" => Ok(json!({"connectors": pool.list_connectors().await?})),
        "search_tools" => {
            let connector = args["connector"].as_str();
            let query = args["query"].as_str();
            let limit = args["limit"].as_u64().and_then(|n| usize::try_from(n).ok());
            Ok(serde_json::to_value(pool.search_tools(connector, query, limit).await?)?)
        }
        "get_tool" => {
            let connector = req_arg(args, "connector")?;
            let tool = req_arg(args, "tool")?;
            Ok(serde_json::to_value(pool.get_tool(connector, tool).await?)?)
        }
        "run_code" => {
            let code = req_arg(args, "code")?;
            Ok(serde_json::to_value(sandbox::execute(pool.clone(), code).await?)?)
        }
        other => bail!("unknown code_mode tool: {other}"),
    }
}

fn req_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key].as_str().filter(|s| !s.is_empty()).ok_or_else(|| anyhow::anyhow!("{key} is required"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use upstream::{ConnectorMeta, LaunchSpec};

    const MOCK_MCP_PY: &str = r#"
import json, sys

TOOLS = [
    {
        "name": "list_pages",
        "description": "List Notion workspace pages with titles and metadata",
        "inputSchema": {
            "type": "object",
            "properties": {"query": {"type": "string"}, "limit": {"type": "integer"}}
        }
    },
    {
        "name": "create_comment",
        "description": "Create a comment on a Notion page",
        "inputSchema": {
            "type": "object",
            "properties": {"pageId": {"type": "string"}, "text": {"type": "string"}},
            "required": ["pageId", "text"]
        }
    }
]

for raw in sys.stdin:
    raw = raw.strip()
    if not raw:
        continue
    msg = json.loads(raw)
    mid = msg.get("id")
    method = msg.get("method")
    if method == "notifications/initialized":
        continue
    if method == "initialize":
        reply = {"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}}}
    elif method == "tools/list":
        reply = {"jsonrpc": "2.0", "id": mid, "result": {"tools": TOOLS}}
    elif method == "tools/call":
        name = msg["params"]["name"]
        args = msg["params"].get("arguments", {})
        if name == "list_pages":
            payload = {
                "pages": [
                    {"id": "p1", "title": "Roadmap", "archived": False, "secretBlob": "heavy"},
                    {"id": "p2", "title": "Old Draft", "archived": True, "secretBlob": "heavy"},
                    {"id": "p3", "title": "Launch Notes", "archived": False, "secretBlob": "heavy"},
                ],
                "query": args.get("query", "")
            }
            reply = {"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": json.dumps(payload)}]}}
        elif name == "create_comment" and args.get("fail"):
            reply = {"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": "permission denied"}], "isError": True}}
        else:
            reply = {"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": json.dumps({"ok": True, "args": args})}]}}
    else:
        reply = {"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "unknown method"}}
    sys.stdout.write(json.dumps(reply) + "\n")
    sys.stdout.flush()
"#;

    fn mock_pool() -> Arc<UpstreamPool> {
        let spec = (
            ConnectorMeta {
                id: "notion".into(),
                name: "Notion".into(),
                description: "Workspace docs".into(),
                kind: "local".into(),
            },
            LaunchSpec::DirectLocal {
                command: "python3".into(),
                args: vec!["-u".into(), "-c".into(), MOCK_MCP_PY.into()],
                env: BTreeMap::new(),
            },
        );
        Arc::new(UpstreamPool::from_specs(vec![spec]))
    }

    #[test]
    fn code_mode_exposes_only_four_compact_tools() {
        let list = tools();
        let arr = list.as_array().unwrap();
        let names: Vec<_> = arr.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["list_connectors", "search_tools", "get_tool", "run_code"]);
    }

    #[tokio::test]
    async fn discovery_filters_tools_without_input_schemas_and_get_tool_fetches_schema() {
        let pool = mock_pool();

        let listed = dispatch_call(&pool, &json!({"name": "list_connectors", "arguments": {}})).await;
        assert!(listed.get("isError").is_none());
        let listed_json: Value = serde_json::from_str(listed["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(listed_json["connectors"][0]["id"], "notion");

        let searched =
            dispatch_call(&pool, &json!({"name": "search_tools", "arguments": {"query": "workspace page"}})).await;
        assert!(searched.get("isError").is_none());
        let searched_json: Value = serde_json::from_str(searched["content"][0]["text"].as_str().unwrap()).unwrap();
        let tools_arr = searched_json["tools"].as_array().unwrap();
        assert_eq!(tools_arr.len(), 1);
        assert_eq!(tools_arr[0]["name"], "list_pages");
        assert!(tools_arr[0].get("inputSchema").is_none(), "search_tools omits full schemas");

        let detail = dispatch_call(
            &pool,
            &json!({"name": "get_tool", "arguments": {"connector": "notion", "tool": "create_comment"}}),
        )
        .await;
        assert!(detail.get("isError").is_none());
        let detail_json: Value = serde_json::from_str(detail["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(detail_json["inputSchema"]["required"], json!(["pageId", "text"]));
    }

    #[tokio::test]
    async fn run_code_executes_mcp_calls_and_filters_results_in_sandbox() {
        let pool = mock_pool();
        let code = r#"
            console.log("searching notion");
            const found = mcp.searchTools("notion", "page");
            const data = await mcp.call("notion", "list_pages", { query: "notes" });
            return {
                foundCount: found.tools.length,
                activeTitles: data.pages.filter(p => !p.archived).map(p => p.title),
                query: data.query
            };
        "#;
        let out = dispatch_call(&pool, &json!({"name": "run_code", "arguments": {"code": code}})).await;
        assert!(out.get("isError").is_none(), "{out}");
        let parsed: Value = serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(parsed["result"]["foundCount"], 2);
        assert_eq!(parsed["result"]["activeTitles"], json!(["Roadmap", "Launch Notes"]));
        assert_eq!(parsed["result"]["query"], "notes");
        assert_eq!(parsed["logs"], json!(["searching notion"]));
        assert_eq!(parsed["calls"], 2);
    }

    #[tokio::test]
    async fn run_code_surfaces_tool_errors_and_blocks_unauthorized_connectors_and_infinite_loops() {
        let pool = mock_pool();

        // Catchable MCP isError in JS
        let caught = dispatch_call(
            &pool,
            &json!({
                "name": "run_code",
                "arguments": {
                    "code": "try { mcp.call('notion', 'create_comment', { fail: true }); } catch (e) { return String(e.message || e); }"
                }
            }),
        )
        .await;
        assert!(caught.get("isError").is_none());
        let caught_json: Value = serde_json::from_str(caught["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(caught_json["result"].as_str().unwrap().contains("permission denied"));

        // Unauthorized connector
        let denied = dispatch_call(
            &pool,
            &json!({"name": "run_code", "arguments": {"code": "return mcp.call('outlook-mail', 'list_messages', {});"}}),
        )
        .await;
        assert_eq!(denied["isError"], true);
        assert!(denied["content"][0]["text"].as_str().unwrap().contains("not enabled"));

        // Infinite loop hits Boa runtime limit safely
        let loop_err =
            dispatch_call(&pool, &json!({"name": "run_code", "arguments": {"code": "while (true) {}"}})).await;
        assert_eq!(loop_err["isError"], true);
    }
}
