//! Sandboxed JavaScript runner (`boa_engine`) for `code_mode`'s `run_code` tool.

use super::upstream::UpstreamPool;
use anyhow::{Result, anyhow, bail};
use boa_engine::builtins::promise::PromiseState;
use boa_engine::object::JsObject;
use boa_engine::object::builtins::JsPromise;
use boa_engine::property::Attribute;
use boa_engine::vm::RuntimeLimits;
use boa_engine::{Context, JsError, JsNativeError, JsResult, JsValue, NativeFunction, Source, js_string};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

const MAX_CODE_BYTES: usize = 128 * 1024;
const MAX_UPSTREAM_CALLS: usize = 64;
const MAX_JSON_DEPTH: usize = 64;
const MAX_LOG_BYTES: usize = 32 * 1024;
const MAX_OUTPUT_CHARS: usize = 100_000;
const RUN_TIMEOUT: Duration = Duration::from_secs(120);
const LOOP_LIMIT: u64 = 1_000_000;
const RECURSION_LIMIT: usize = 256;
const STACK_LIMIT: usize = 10_000;

struct Bridge {
    pool: Arc<UpstreamPool>,
    handle: Handle,
    deadline: Instant,
    calls: usize,
    logs: Vec<String>,
    log_bytes: usize,
}

impl Bridge {
    fn push_log(&mut self, line: &str) {
        if self.log_bytes >= MAX_LOG_BYTES {
            return;
        }
        let room = MAX_LOG_BYTES - self.log_bytes;
        let clipped: String = line.chars().take(room).collect();
        self.log_bytes += clipped.len();
        self.logs.push(clipped);
    }

    fn take_call_budget(&mut self) -> std::result::Result<(Arc<UpstreamPool>, Handle, Duration), String> {
        if self.calls >= MAX_UPSTREAM_CALLS {
            return Err(format!("exceeded maximum of {MAX_UPSTREAM_CALLS} MCP calls per run_code invocation"));
        }
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!("run_code exceeded {}s timeout", RUN_TIMEOUT.as_secs()));
        }
        self.calls += 1;
        Ok((self.pool.clone(), self.handle.clone(), remaining))
    }

    fn block_on<T>(
        &mut self,
        fut: impl FnOnce(Arc<UpstreamPool>) -> std::pin::Pin<Box<dyn Future<Output = Result<T>> + Send>>,
    ) -> JsResult<T> {
        let (pool, handle, remaining) =
            self.take_call_budget().map_err(|msg| JsError::from(JsNativeError::error().with_message(msg)))?;
        let res = handle.block_on(async move {
            tokio::time::timeout(remaining, fut(pool)).await.map_err(|_| anyhow!("upstream MCP call timed out"))?
        });
        res.map_err(|err| JsError::from(JsNativeError::error().with_message(format!("{err:#}"))))
    }
}

thread_local! {
    static BRIDGE: RefCell<Option<Bridge>> = const { RefCell::new(None) };
}

struct BridgeGuard;

impl Drop for BridgeGuard {
    fn drop(&mut self) {
        BRIDGE.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunOutput {
    pub result: Value,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub logs: Vec<String>,
    pub calls: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

pub(crate) async fn execute(pool: Arc<UpstreamPool>, code: &str) -> Result<RunOutput> {
    if code.trim().is_empty() {
        bail!("code must not be empty");
    }
    if code.len() > MAX_CODE_BYTES {
        bail!("code exceeds maximum size of {MAX_CODE_BYTES} bytes");
    }
    let handle = Handle::current();
    let code = code.to_owned();
    tokio::task::spawn_blocking(move || run_sync(pool, handle, &code)).await?
}

fn run_sync(pool: Arc<UpstreamPool>, handle: Handle, code: &str) -> Result<RunOutput> {
    BRIDGE.with(|slot| {
        *slot.borrow_mut() = Some(Bridge {
            pool,
            handle,
            deadline: Instant::now() + RUN_TIMEOUT,
            calls: 0,
            logs: Vec::new(),
            log_bytes: 0,
        });
    });
    let _guard = BridgeGuard;

    let mut context = Context::builder().build().map_err(|e| anyhow!("{e}"))?;
    let mut limits = RuntimeLimits::default();
    limits.set_loop_iteration_limit(LOOP_LIMIT);
    limits.set_recursion_limit(RECURSION_LIMIT);
    limits.set_stack_size_limit(STACK_LIMIT);
    context.set_runtime_limits(limits);
    register_globals(&mut context)?;

    let wrapped = format!("(async () => {{\n{code}\n}})()");
    let value = context
        .eval(Source::from_bytes(wrapped.as_bytes()))
        .map_err(|e| anyhow!("{}", format_js_error(&e, &mut context)))?;
    let () = context.run_jobs();

    let (logs, calls) = take_bridge_stats();
    let result_value = if let Some(obj) = value.as_object()
        && let Ok(promise) = JsPromise::from_object(obj.clone())
    {
        match promise.state() {
            PromiseState::Fulfilled(v) => js_to_json(&v, &mut context)?,
            PromiseState::Rejected(err) => {
                let msg =
                    err.to_string(&mut context).map_or_else(|_| "script error".to_owned(), |s| s.to_std_string_lossy());
                if logs.is_empty() {
                    bail!("{msg}");
                }
                bail!("{msg}\nLogs:\n{}", logs.join("\n"));
            }
            PromiseState::Pending => bail!("script returned an unresolved promise"),
        }
    } else {
        js_to_json(&value, &mut context)?
    };

    let (result, truncated) = cap_output(result_value);
    Ok(RunOutput { result, logs, calls, truncated })
}

fn take_bridge_stats() -> (Vec<String>, usize) {
    BRIDGE.with(|slot| {
        let mut guard = slot.borrow_mut();
        match guard.as_mut() {
            Some(bridge) => (std::mem::take(&mut bridge.logs), bridge.calls),
            None => (Vec::new(), 0),
        }
    })
}

fn format_js_error(err: &JsError, context: &mut Context) -> String {
    err.try_native(context).map_or_else(|_| err.to_string(), |native| native.to_string())
}

fn register_globals(context: &mut Context) -> Result<()> {
    let mcp = JsObject::with_null_proto();
    for (name, func) in [
        ("listConnectors", NativeFunction::from_fn_ptr(js_list_connectors)),
        ("searchTools", NativeFunction::from_fn_ptr(js_search_tools)),
        ("getTool", NativeFunction::from_fn_ptr(js_get_tool)),
        ("call", NativeFunction::from_fn_ptr(js_call)),
        ("callRaw", NativeFunction::from_fn_ptr(js_call_raw)),
    ] {
        let fn_val = JsValue::from(func.to_js_function(context.realm()));
        mcp.set(js_string!(name), fn_val, false, context).map_err(|e| anyhow!("{e}"))?;
    }
    context.register_global_property(js_string!("mcp"), mcp, Attribute::READONLY).map_err(|e| anyhow!("{e}"))?;

    let console = JsObject::with_null_proto();
    for name in ["log", "info", "warn", "error"] {
        let fn_val = JsValue::from(NativeFunction::from_fn_ptr(js_console_log).to_js_function(context.realm()));
        console.set(js_string!(name), fn_val, false, context).map_err(|e| anyhow!("{e}"))?;
    }
    context
        .register_global_property(js_string!("console"), console, Attribute::READONLY)
        .map_err(|e| anyhow!("{e}"))?;

    let helper = format!(
        "function __codync_clone(value, depth) {{ \
            if (depth > {MAX_JSON_DEPTH}) {{ throw new RangeError('Value depth limit exceeded'); }} \
            if (value === undefined) {{ return null; }} \
            if (value === null || typeof value !== 'object') {{ return value; }} \
            if (Array.isArray(value)) {{ \
                var arr = []; \
                for (var i = 0; i < value.length; i++) {{ arr.push(__codync_clone(value[i], depth + 1)); }} \
                return arr; \
            }} \
            if (typeof value.toJSON === 'function') {{ return __codync_clone(value.toJSON(), depth + 1); }} \
            var out = {{}}; \
            var keys = Object.keys(value); \
            for (var i = 0; i < keys.length; i++) {{ \
                var v = value[keys[i]]; \
                if (v !== undefined && typeof v !== 'function' && typeof v !== 'symbol') {{ \
                    out[keys[i]] = __codync_clone(v, depth + 1); \
                }} \
            }} \
            return out; \
        }}"
    );
    context.eval(Source::from_bytes(helper.as_bytes())).map_err(|e| anyhow!("{e}"))?;
    Ok(())
}

fn with_bridge<T>(f: impl FnOnce(&mut Bridge) -> JsResult<T>) -> JsResult<T> {
    BRIDGE.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let bridge = borrow
            .as_mut()
            .ok_or_else(|| JsError::from(JsNativeError::error().with_message("code_mode runtime is unavailable")))?;
        f(bridge)
    })
}

#[expect(clippy::unnecessary_wraps, reason = "Boa NativeFunction signature requires JsResult")]
fn js_console_log(_this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let mut parts = Vec::with_capacity(args.len());
    for arg in args {
        let formatted = if let Some(s) = arg.as_string() {
            s.to_std_string_lossy()
        } else if arg.is_undefined() {
            "undefined".to_owned()
        } else if arg.is_null() {
            "null".to_owned()
        } else if let Ok(v) = js_to_json(arg, context) {
            serde_json::to_string(&v).unwrap_or_else(|_| "null".to_owned())
        } else {
            arg.to_string(context).map_or_else(|_| "[value]".to_owned(), |s| s.to_std_string_lossy())
        };
        parts.push(formatted);
    }
    let line = parts.join(" ");
    let _ = with_bridge(|bridge| {
        bridge.push_log(&line);
        Ok(())
    });
    Ok(JsValue::undefined())
}

fn js_list_connectors(_this: &JsValue, _args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let list = with_bridge(|bridge| bridge.block_on(|pool| Box::pin(async move { pool.list_connectors().await })))?;
    json_to_js(&serde_json::to_value(list).unwrap_or(Value::Array(Vec::new())), context)
}

fn js_search_tools(_this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let (connector, query, limit) = parse_search_args(args, context)?;
    let positional_single = args.len() == 1 && args.first().is_some_and(|v| !v.is_object()) && query.is_none();
    let report = with_bridge(|bridge| {
        let connector = connector.clone();
        let query = query.clone();
        bridge.block_on(move |pool| {
            Box::pin(async move {
                let resolved_connector = match connector {
                    Some(c) if positional_single => {
                        if pool.has_connector(&c).await? {
                            (Some(c), None)
                        } else {
                            (None, Some(c))
                        }
                    }
                    other => (other, query),
                };
                pool.search_tools(resolved_connector.0.as_deref(), resolved_connector.1.as_deref(), limit).await
            })
        })
    })?;
    json_to_js(&serde_json::to_value(report).unwrap_or(Value::Null), context)
}

fn parse_search_args(
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<(Option<String>, Option<String>, Option<usize>)> {
    let Some(first) = args.first() else {
        return Ok((None, None, None));
    };
    if first.is_undefined() || first.is_null() {
        let query = opt_string(args.get(1), context)?;
        let limit = opt_usize(args.get(2), context);
        return Ok((None, query, limit));
    }
    if let Some(obj) = first.as_object() {
        let connector = opt_string(obj.get(js_string!("connector"), context).ok().as_ref(), context)?;
        let query = opt_string(obj.get(js_string!("query"), context).ok().as_ref(), context)?;
        let limit = opt_usize(obj.get(js_string!("limit"), context).ok().as_ref(), context);
        return Ok((connector, query, limit));
    }
    let first_str = opt_string(Some(first), context)?;
    let query = opt_string(args.get(1), context)?;
    let limit = opt_usize(args.get(2), context);
    Ok((first_str, query, limit))
}

fn js_get_tool(_this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let connector = req_string(args.first(), "connector", context)?;
    let tool = req_string(args.get(1), "tool", context)?;
    let detail = with_bridge(|bridge| {
        let connector = connector.clone();
        let tool = tool.clone();
        bridge.block_on(move |pool| Box::pin(async move { pool.get_tool(&connector, &tool).await }))
    })?;
    json_to_js(&serde_json::to_value(detail).unwrap_or(Value::Null), context)
}

fn js_call(_this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    run_tool_call(args, context, false)
}

fn js_call_raw(_this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    run_tool_call(args, context, true)
}

fn run_tool_call(args: &[JsValue], context: &mut Context, raw: bool) -> JsResult<JsValue> {
    let connector = req_string(args.first(), "connector", context)?;
    let tool = req_string(args.get(1), "tool", context)?;
    let tool_args = match args.get(2) {
        None => json!({}),
        Some(v) if v.is_undefined() || v.is_null() => json!({}),
        Some(v) => {
            js_to_json(v, context).map_err(|e| JsError::from(JsNativeError::typ().with_message(e.to_string())))?
        }
    };
    if !tool_args.is_object() {
        return Err(JsNativeError::typ().with_message("mcp.call arguments must be an object").into());
    }
    let res = with_bridge(|bridge| {
        let connector = connector.clone();
        let tool = tool.clone();
        let tool_args = tool_args.clone();
        bridge.block_on(move |pool| {
            Box::pin(async move {
                if raw {
                    pool.call_raw(&connector, &tool, tool_args).await
                } else {
                    pool.call(&connector, &tool, tool_args).await
                }
            })
        })
    })?;
    json_to_js(&res, context)
}

fn req_string(value: Option<&JsValue>, field: &str, context: &mut Context) -> JsResult<String> {
    let Some(val) = value.filter(|v| !v.is_undefined() && !v.is_null()) else {
        return Err(JsNativeError::typ().with_message(format!("{field} is required")).into());
    };
    if let Some(s) = val.as_string() {
        let out = s.to_std_string_lossy();
        if !out.is_empty() {
            return Ok(out);
        }
    }
    let s = val.to_string(context)?.to_std_string_lossy();
    if s.is_empty() {
        return Err(JsNativeError::typ().with_message(format!("{field} must be a non-empty string")).into());
    }
    Ok(s)
}

fn opt_string(value: Option<&JsValue>, context: &mut Context) -> JsResult<Option<String>> {
    let Some(val) = value.filter(|v| !v.is_undefined() && !v.is_null()) else {
        return Ok(None);
    };
    if let Some(s) = val.as_string() {
        return Ok(Some(s.to_std_string_lossy()));
    }
    Ok(Some(val.to_string(context)?.to_std_string_lossy()))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the number is finite and capped to u32::MAX first"
)]
fn opt_usize(value: Option<&JsValue>, context: &mut Context) -> Option<usize> {
    let val = value.filter(|v| !v.is_undefined() && !v.is_null())?;
    let num = val.to_number(context).ok()?;
    (num.is_finite() && num >= 1.0).then_some(num.min(f64::from(u32::MAX)) as usize)
}

fn json_to_js(value: &Value, context: &mut Context) -> JsResult<JsValue> {
    JsValue::from_json(value, context)
}

fn js_to_json(value: &JsValue, context: &mut Context) -> Result<Value> {
    if value.is_undefined() || value.is_null() {
        return Ok(Value::Null);
    }
    let clone_val = context.global_object().get(js_string!("__codync_clone"), context).map_err(|e| anyhow!("{e}"))?;
    let clone_fn = clone_val.as_object().ok_or_else(|| anyhow!("missing clone helper"))?;
    let walked = clone_fn
        .call(&JsValue::undefined(), &[value.clone(), JsValue::from(0)], context)
        .map_err(|e| anyhow!("{}", format_js_error(&e, context)))?;
    walked.to_json(context).map_err(|e| anyhow!("{e}"))
}

fn cap_output(value: Value) -> (Value, bool) {
    let text = serde_json::to_string(&value).unwrap_or_default();
    if text.chars().count() <= MAX_OUTPUT_CHARS {
        return (value, false);
    }
    let clipped: String = text.chars().take(MAX_OUTPUT_CHARS).collect();
    (Value::String(format!("{clipped}\n…[output truncated at {MAX_OUTPUT_CHARS} chars]")), true)
}
