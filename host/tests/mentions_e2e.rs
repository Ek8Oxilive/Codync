//! A real host: `@Name` of another bot in a chat with one bot tells that bot's agent to ask it, and the user's words
//! stay as written.

use common::host::Host;
use common::python_missing;
use serde_json::json;

const ASKED: &str = "the user @-mentioned";

#[tokio::test]
async fn a_mention_of_another_bot_reaches_the_chats_bot_as_a_note() {
    if python_missing() {
        return;
    }
    let host = Host::start().await;
    let bot = host.fixture_bot("Chat", "instructions_agent.py", "").await;
    let other = host.fixture_bot("Notion", "instructions_agent.py", "").await;
    host.reply(&bot, "plain-alpha @nobody").await;
    host.reply(&bot, "ask-bravo @Notion what is new").await;
    host.reply(&bot, "self-charlie @Chat").await;

    let prompts = host.prompts(&bot);
    let prompt = |word: &str| prompts.iter().find(|p| p.contains(word)).expect("the message reached the agent");
    assert!(!prompt("plain-alpha").contains(ASKED));
    assert!(prompt("ask-bravo").contains(&format!("Notion (id {other})")), "{}", prompt("ask-bravo"));
    assert!(!prompt("self-charlie").contains(ASKED));
    let history = host.call("history", json!({"botId": bot})).await;
    let said: Vec<&str> = history["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|e| e["kind"] == "user")
        .filter_map(|e| e["data"]["text"].as_str())
        .collect();
    assert_eq!(said, ["plain-alpha @nobody", "ask-bravo @Notion what is new", "self-charlie @Chat"]);
}
