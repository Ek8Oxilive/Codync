//! A real host with a bot's "Update plan" mode: each turn's prompt asks for the checklist while it is on, the
//! user's message stays as written, and the switch survives a restart.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::host::Host;
use common::python_missing;
use serde_json::{Value, json};

const ASKED: &str = "The user turned Update plan on";

async fn plan_mode(host: &Host, bot: &str) -> Value {
    common::bot(&host.snapshot().await, bot)["planMode"].clone()
}

#[tokio::test]
async fn update_plan_mode_reaches_each_turn_while_on() {
    if python_missing() {
        return;
    }
    let mut host = Host::start().await;
    let bot = host.fixture_bot("Plans", "instructions_agent.py", "").await;
    assert_eq!(plan_mode(&host, &bot).await, false);
    host.reply(&bot, "msg-alpha").await;

    host.call("updateBot", json!({"id": bot, "planMode": true})).await;
    host.reply(&bot, "msg-bravo").await;
    // An older app's edit, which doesn't know the switch, keeps it.
    host.call("updateBot", json!({"id": bot, "pinned": true})).await;
    host.restart(|_| {}).await;
    assert_eq!(plan_mode(&host, &bot).await, true);
    host.reply(&bot, "msg-charlie").await;

    host.call("updateBot", json!({"id": bot, "planMode": false})).await;
    host.reply(&bot, "msg-delta").await;

    let prompts = host.prompts(&bot);
    let prompt = |word: &str| prompts.iter().find(|p| p.contains(word)).expect("the message reached the agent");
    assert!(!prompt("msg-alpha").contains(ASKED));
    assert!(prompt("msg-bravo").contains(ASKED), "{}", prompt("msg-bravo"));
    assert!(prompt("msg-charlie").contains(ASKED), "{}", prompt("msg-charlie"));
    assert!(!prompt("msg-delta").contains(ASKED), "{}", prompt("msg-delta"));
    let history = host.call("history", json!({"botId": bot})).await;
    let said: Vec<&str> = history["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "user")
        .filter_map(|e| e["data"]["text"].as_str())
        .collect();
    assert_eq!(said, ["msg-alpha", "msg-bravo", "msg-charlie", "msg-delta"]);
}
