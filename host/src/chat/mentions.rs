//! `@Name` of another bot in a message to a chat with one bot (a group has its members, [`super::group`]): the
//! bot of the chat is told to ask it with `message_bot`, so the user needn't remember who to ask where, and the reply
//! comes back into the conversation through the chat's own bot, as any asked bot's does ([`super::team`]).

use super::group::mentions;
use crate::store::{BotConfig, Store};
use anyhow::Result;

/// The visible bots, other than `me`, that `text` @-mentions by full name (as the composer's list writes it), or
/// else by its name without spaces or its first word. A full name beats a shorter one it starts with (`@Notion S`
/// is Notion S, not Notion).
pub fn named(store: &Store, me: &BotConfig, text: &str) -> Result<Vec<BotConfig>> {
    if !text.contains('@') {
        return Ok(Vec::new());
    }
    let matched: Vec<BotConfig> = super::team::visible_bots(store)?
        .into_iter()
        .filter(|b| b.id != me.id && super::group::names(text, b))
        .collect();
    let exact: Vec<BotConfig> =
        matched.iter().filter(|b| mentions(text, &b.name.trim().to_lowercase())).cloned().collect();
    Ok(if exact.is_empty() { matched } else { exact })
}

/// What the turn tells the chat's bot after the user's message, which the transcript keeps as written.
pub fn note(named: &[BotConfig]) -> String {
    let who: Vec<String> = named.iter().map(|b| format!("{} (id {})", b.name, b.id)).collect();
    format!(
        "[Codync: the user @-mentioned {} in this message: another of their bots, which is not part of this chat. \
         Ask each with message_bot, with a self-contained request made of what the user wants from it, then tell \
         the user you asked. Its reply comes back to you as a new turn: pass it on. Don't answer in its place.]",
        who.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(id: &str, name: &str) -> BotConfig {
        serde_json::from_value(serde_json::json!({"id": id, "name": name, "backend": "claude"})).expect("a bot")
    }

    #[test]
    fn note_names_each_bot_with_its_id() {
        let note = note(&[bot("b1", "Notion"), bot("b2", "Mail")]);
        assert!(note.contains("Notion (id b1), Mail (id b2)"));
        assert!(note.contains("message_bot"));
    }
}
