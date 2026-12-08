//! Local AI: the agent `local` runs OpenCode (the registry build, which Codync already drives over ACP) on the
//! OpenAI-compatible servers found on this computer: Ollama, LM Studio, llama.cpp's `llama-server`, vLLM and the like,
//! plus one server the user adds (`LOCAL_AI_URL`, and `LOCAL_AI_API_KEY` when it wants one, kept as the agent's
//! saved environment variables like any other agent's keys).
//!
//! Nothing here talks to the model: the servers are probed (`GET <base>/models`) to know which answer and which
//! models they hold, and those become providers in the config OpenCode starts with (`OPENCODE_CONFIG_CONTENT`), so the
//! model picker lists them and the bot's MCP servers, tools and permissions work as they do for OpenCode.
//! Only this computer's loopback is probed by itself; the user's own server may be anywhere.

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};
use std::time::Duration;

/// The backend id bots pick.
pub const BACKEND: &str = "local";
/// The saved variable holding the user's own server (its base address, `/v1` or not).
pub const ENV_URL: &str = "LOCAL_AI_URL";
/// The saved variable holding that server's key, when it wants one.
pub const ENV_KEY: &str = "LOCAL_AI_API_KEY";
/// What the saved server goes by in the model picker.
const CUSTOM_ID: &str = "custom";
/// How long a server may take to list its models; a server that is up answers at once.
const PROBE_TIMEOUT: Duration = Duration::from_millis(900);

/// A server that is usually found on this computer: its provider id, its name, and the address it listens on.
const KNOWN: [(&str, &str, &str); 6] = [
    ("ollama", "Ollama", "http://127.0.0.1:11434/v1"),
    ("lmstudio", "LM Studio", "http://127.0.0.1:1234/v1"),
    ("llamacpp", "llama.cpp", "http://127.0.0.1:8080/v1"),
    ("vllm", "vLLM", "http://127.0.0.1:8000/v1"),
    ("jan", "Jan", "http://127.0.0.1:1337/v1"),
    ("koboldcpp", "KoboldCpp", "http://127.0.0.1:5001/v1"),
];

/// A server that answered, with the models it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub id: String,
    pub name: String,
    /// The OpenAI-compatible base address, ending in `/v1`.
    pub url: String,
    pub models: Vec<String>,
    /// The user's own server, not one of the usual ones.
    pub custom: bool,
    key: Option<String>,
}

impl Server {
    /// What clients get: never the key, only whether there is one.
    pub fn public(&self) -> Value {
        json!({"id": self.id, "name": self.name, "url": self.url, "models": self.models, "custom": self.custom,
            "hasKey": self.key.is_some()})
    }
}

/// The user's own server as saved: its address and key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Own {
    pub url: String,
    pub key: Option<String>,
}

impl Own {
    /// From the agent's saved variables (`env`, name and value); `None` while no address is saved.
    pub fn from_env(env: &[(String, String)]) -> Option<Self> {
        let get = |name: &str| env.iter().find(|(k, v)| k == name && !v.trim().is_empty()).map(|(_, v)| v.trim());
        Some(Self { url: get(ENV_URL)?.to_owned(), key: get(ENV_KEY).map(str::to_owned) })
    }
}

/// `raw` as an OpenAI-compatible base address ending in `/v1`: http or https, no credentials in it.
pub fn base_url(raw: &str) -> Result<String> {
    let raw = raw.trim().trim_end_matches('/');
    let Ok(url) = reqwest::Url::parse(raw) else { bail!("`{raw}` isn't an address (http://127.0.0.1:11434/v1).") };
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        bail!("The server's address must start with http:// or https://.");
    }
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        bail!("Leave the key out of the address: it has its own field.");
    }
    Ok(if raw.ends_with("/v1") { raw.to_owned() } else { format!("{raw}/v1") })
}

/// The ids `GET <url>/models` lists, sorted. An OpenAI-compatible list (`data[].id`), or Ollama's `models[].name`.
async fn probe(url: &str, key: Option<&str>) -> Result<Vec<String>> {
    let mut request = crate::http().get(format!("{url}/models")).timeout(PROBE_TIMEOUT);
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let response = request.send().await?;
    if !response.status().is_success() {
        bail!("answered {}", response.status());
    }
    let body: Value = response.json().await?;
    Ok(model_ids(&body))
}

fn model_ids(body: &Value) -> Vec<String> {
    let list = body["data"].as_array().or_else(|| body["models"].as_array());
    let mut ids: Vec<String> = list
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()).or_else(|| m.as_str()))
        .map(str::to_owned)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Probes one server: it counts only when it answers with a model list. A server with no model is listed too (its
/// models may load on demand), so a person sees it is up.
pub async fn check(own: &Own) -> Result<Server> {
    let url = base_url(&own.url)?;
    let models = probe(&url, own.key.as_deref())
        .await
        .map_err(|e| anyhow::anyhow!("The server at {url} didn't list its models ({e})."))?;
    Ok(Server { id: CUSTOM_ID.into(), name: "Custom".into(), url, models, custom: true, key: own.key.clone() })
}

/// Every server answering on this computer, the usual ones first, then the user's own (`own`, when saved and up).
pub async fn detect(own: Option<&Own>) -> Vec<Server> {
    let usual = futures::future::join_all(KNOWN.iter().map(|&(id, name, url)| async move {
        let models = probe(url, None).await.ok()?;
        Some(Server { id: id.into(), name: name.into(), url: url.into(), models, custom: false, key: None })
    }));
    let own = async {
        match own {
            Some(own) => {
                check(own).await.map_err(|e| tracing::debug!(error = format!("{e:#}"), "local AI: own server")).ok()
            }
            None => None,
        }
    };
    let (usual, own) = tokio::join!(usual, own);
    usual.into_iter().flatten().chain(own).collect()
}

/// OpenCode's config for `servers`: each one a provider of its own (`ollama/qwen3`, `lmstudio/…`), and nothing else,
/// so the cloud providers the user may have set up for OpenCode don't appear in a local bot's picker.
pub fn opencode_config(servers: &[Server]) -> Value {
    let mut providers = Map::new();
    for server in servers {
        let mut options = json!({"baseURL": server.url});
        if let Some(key) = &server.key {
            options["apiKey"] = key.clone().into();
        }
        let models: Map<String, Value> = server.models.iter().map(|m| (m.clone(), json!({"name": m}))).collect();
        providers.insert(
            server.id.clone(),
            json!({"npm": "@ai-sdk/openai-compatible", "name": server.name, "options": options, "models": models}),
        );
    }
    json!({
        "$schema": "https://opencode.ai/config.json",
        "enabled_providers": servers.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
        "provider": providers,
    })
}

/// A bot that picked the agent `local` starts OpenCode with `servers`: its config, and a database of its own, since the
/// registry build's first start on the user's would migrate their OpenCode 1.x sessions one way. `read_only` (a plan
/// thread) adds the permissions that make every write and command ask.
pub fn launch_env(env: &mut Vec<(String, String)>, servers: &[Server], read_only: bool, data_dir: &std::path::Path) {
    env.retain(|(name, _)| !matches!(name.as_str(), ENV_URL | ENV_KEY | "OPENCODE_CONFIG_CONTENT" | "OPENCODE_DB"));
    let mut config = opencode_config(servers);
    if read_only {
        config["permission"] = codync_agent::readonly::opencode_config()["permission"].clone();
    }
    env.push(("OPENCODE_CONFIG_CONTENT".into(), config.to_string()));
    env.push(("OPENCODE_DB".into(), data_dir.join("local-ai").join("opencode.db").to_string_lossy().into_owned()));
}

/// `localAi`: the servers answering now and the user's saved one (`saved`: whether it is set and has a key, never the
/// key). With `url` (and `key`) in the body it tries that address instead, so Settings can check it before saving.
pub async fn api(hub: &crate::hub::Hub, body: &Value) -> Result<Value> {
    let (vars, _grants) = crate::agent::auth::launch_env(&hub.store, BACKEND, None)?;
    let saved = Own::from_env(&vars);
    let typed = body["url"].as_str().map(str::trim).filter(|u| !u.is_empty());
    if let Some(url) = typed {
        let key = body["key"].as_str().map(str::trim).filter(|k| !k.is_empty()).map(str::to_owned);
        let server = check(&Own { url: url.to_owned(), key }).await?;
        return Ok(json!({"servers": [server.public()], "saved": saved_summary(saved.as_ref())}));
    }
    let servers = detect(saved.as_ref()).await;
    Ok(
        json!({"servers": servers.iter().map(Server::public).collect::<Vec<_>>(), "saved": saved_summary(saved.as_ref())}),
    )
}

fn saved_summary(own: Option<&Own>) -> Value {
    own.map_or(Value::Null, |own| json!({"url": own.url, "hasKey": own.key.is_some()}))
}

/// The refusal for a bot started with no server up.
pub fn none_found() -> anyhow::Error {
    codync_agent::acp::Failure::error(
        codync_agent::acp::FailureKind::NotSetUp,
        "No local AI server answers on this computer. Start Ollama, LM Studio or llama.cpp's llama-server (or add your own server in Settings > Local AI), then try again.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(id: &str, models: &[&str], key: Option<&str>) -> Server {
        Server {
            id: id.into(),
            name: id.into(),
            url: format!("http://127.0.0.1:1/{id}/v1"),
            models: models.iter().map(|m| (*m).into()).collect(),
            custom: false,
            key: key.map(str::to_owned),
        }
    }

    #[test]
    fn an_address_ends_in_v1_whatever_was_typed() {
        for raw in ["http://127.0.0.1:11434", "http://127.0.0.1:11434/", " http://127.0.0.1:11434/v1/ "] {
            assert_eq!(base_url(raw).unwrap(), "http://127.0.0.1:11434/v1", "{raw}");
        }
        assert_eq!(base_url("https://ai.example.com/openai").unwrap(), "https://ai.example.com/openai/v1");
    }

    #[test]
    fn an_address_is_http_without_credentials() {
        for raw in ["", "nonsense", "ftp://127.0.0.1", "http://user:pass@127.0.0.1", "http://127.0.0.1/v1?key=a"] {
            assert!(base_url(raw).is_err(), "{raw} accepted");
        }
    }

    #[test]
    fn both_list_shapes_are_read() {
        let openai = json!({"data": [{"id": "b"}, {"id": "a"}, {"id": "a"}]});
        assert_eq!(model_ids(&openai), ["a", "b"]);
        let ollama = json!({"models": [{"name": "llama3:8b"}]});
        assert_eq!(model_ids(&ollama), ["llama3:8b"]);
        assert_eq!(model_ids(&json!({"error": "nope"})).len(), 0);
    }

    #[test]
    fn each_server_is_a_provider_and_only_those_are_enabled() {
        let config = opencode_config(&[server("ollama", &["qwen3:8b"], None), server("custom", &["m"], Some("sk-1"))]);
        assert_eq!(config["enabled_providers"], json!(["ollama", "custom"]));
        let ollama = &config["provider"]["ollama"];
        assert_eq!(ollama["npm"], "@ai-sdk/openai-compatible");
        assert_eq!(ollama["options"]["baseURL"], "http://127.0.0.1:1/ollama/v1");
        assert!(ollama["options"].get("apiKey").is_none());
        assert_eq!(ollama["models"]["qwen3:8b"]["name"], "qwen3:8b");
        assert_eq!(config["provider"]["custom"]["options"]["apiKey"], "sk-1");
    }

    #[test]
    fn a_key_never_reaches_a_client() {
        let public = server("custom", &[], Some("sk-secret")).public();
        assert_eq!(public["hasKey"], true);
        assert!(!public.to_string().contains("sk-secret"));
    }

    #[test]
    fn the_saved_server_is_read_from_the_agents_variables() {
        let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect::<Vec<_>>();
        assert_eq!(Own::from_env(&env(&[("PATH", "/bin")])), None);
        assert_eq!(Own::from_env(&env(&[(ENV_URL, "  ")])), None);
        let own = Own::from_env(&env(&[(ENV_URL, " http://10.0.0.2:8000 "), (ENV_KEY, "k")])).unwrap();
        assert_eq!((own.url.as_str(), own.key.as_deref()), ("http://10.0.0.2:8000", Some("k")));
    }

    #[test]
    fn the_launch_environment_carries_the_config_and_a_read_only_thread_asks() {
        let mut env = vec![(ENV_URL.to_owned(), "x".to_owned()), ("HOME".to_owned(), "/h".to_owned())];
        launch_env(&mut env, &[server("ollama", &["m"], None)], true, std::path::Path::new("/data"));
        assert!(env.iter().any(|(k, _)| k == "HOME") && !env.iter().any(|(k, _)| k == ENV_URL));
        let config = env.iter().find(|(k, _)| k == "OPENCODE_CONFIG_CONTENT").unwrap().1.parse::<Value>().unwrap();
        assert_eq!(config["permission"]["bash"], "ask");
        assert!(env.iter().any(|(k, v)| k == "OPENCODE_DB" && v == "/data/local-ai/opencode.db"));
    }

    /// A server that lists `models` the way Ollama, LM Studio and llama.cpp do, and refuses a wrong key.
    async fn fake_server(models: &'static [&'static str], key: Option<&'static str>) -> String {
        use axum::{Json, Router, http::HeaderMap, http::StatusCode, routing};
        let list = move |headers: HeaderMap| async move {
            let given = headers.get("authorization").and_then(|v| v.to_str().ok());
            if key.is_some_and(|k| given != Some(&format!("Bearer {k}"))) {
                return Err(StatusCode::UNAUTHORIZED);
            }
            Ok(Json(json!({"object": "list", "data": models.iter().map(|id| json!({"id": id})).collect::<Vec<_>>()})))
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(listener, Router::new().route("/v1/models", routing::get(list))).await.unwrap();
        });
        url
    }

    #[tokio::test]
    async fn the_users_own_server_is_checked_with_its_key() {
        let url = fake_server(&["qwen3:8b", "llama3"], Some("sk-1")).await;
        let own = |key: Option<&str>| Own { url: url.clone(), key: key.map(str::to_owned) };
        let up = check(&own(Some("sk-1"))).await.unwrap();
        assert_eq!(
            (up.models.as_slice(), up.url.as_str()),
            (&["llama3".to_owned(), "qwen3:8b".to_owned()][..], format!("{url}/v1").as_str())
        );
        let refused = check(&own(None)).await.unwrap_err().to_string();
        assert!(refused.contains("didn't list its models") && refused.contains("401"), "{refused}");
        let dead = check(&Own { url: "http://127.0.0.1:9".into(), key: None }).await;
        assert!(dead.is_err());
    }
}
