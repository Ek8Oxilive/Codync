//! Claude's windows that arrive without a check: its status line and the ACP adapter's rate-limit event, each on
//! the login it came from. The `/usage` check itself is the agent crate's (`codync_agent::usage::claude`).

use codync_agent::usage::claude;
use serde_json::Value;

use super::{Reading, Window};
use crate::hub::Hub;

/// `POST /ingest/statusline` body: Claude Code's statusline JSON, from a session on `profile` (the default login
/// without one).
pub fn ingest_statusline(hub: &Hub, profile: Option<&str>, body: &Value) {
    let windows = claude::statusline(body);
    if !windows.is_empty() {
        land(hub, "statusline", profile, windows);
    }
}

/// The Claude config folder the calling session runs on: `CLAUDE_CONFIG_DIR`, else `~/.claude`.
pub fn session_config_dir() -> Option<String> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".claude")))?;
    Some(dir.to_string_lossy().into_owned())
}

/// Which login a status line's session is on: `Some(None)` the host's default, `Some(Some(id))` a login profile,
/// `None` a Claude folder the host doesn't know (the terminal's own `~/.claude` while the host runs on another),
/// whose limits must not land on the default login's row.
pub fn statusline_login(profile: Option<&str>, config_dir: Option<&str>) -> Option<Option<String>> {
    if let Some(profile) = profile {
        return Some(Some(profile.to_owned()));
    }
    let Some(dir) = config_dir.filter(|dir| !dir.is_empty()) else { return Some(None) };
    login_of_folder(
        std::path::Path::new(dir),
        &crate::service::data_dir(),
        std::env::var_os("CLAUDE_CONFIG_DIR"),
        dirs::home_dir(),
    )
}

fn login_of_folder(
    dir: &std::path::Path,
    data_dir: &std::path::Path,
    host_config: Option<std::ffi::OsString>,
    home: Option<std::path::PathBuf>,
) -> Option<Option<String>> {
    let same = |a: &std::path::Path, b: &std::path::Path| a.components().eq(b.components());
    let host_default = host_config.map(std::path::PathBuf::from).or_else(|| home.map(|home| home.join(".claude")))?;
    if same(dir, &host_default) {
        return Some(None);
    }
    let profiles = data_dir.join("login-profiles").join("claude");
    let id = dir.strip_prefix(&profiles).ok()?.components().next()?.as_os_str().to_str()?;
    uuid::Uuid::parse_str(id).ok().map(|id| Some(id.to_string()))
}

/// Claude ACP adapter: `usage_update._meta["_claude/rateLimit"]` (the SDK's `SDKRateLimitInfo`).
pub fn ingest_claude_rate_limit(hub: &Hub, profile: Option<&str>, info: &Value) {
    let windows = claude::rate_limit(info);
    if !windows.is_empty() {
        land(hub, "agent", profile, windows);
    }
}

/// Some of the windows, from the status line or a rate-limit event, land on the login they came from.
fn land(hub: &Hub, source: &'static str, profile: Option<&str>, windows: Vec<Window>) {
    let Ok(reader) = super::services::reader("claude") else { return };
    hub.update_usage(|usage| usage.land(reader, source, profile, Reading::Some(windows)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_status_line_from_another_claude_folder_is_not_the_default_login() {
        use std::path::{Path, PathBuf};
        let id = "10f741ab-3983-42fb-9ada-c10f9e127c14";
        let data = Path::new("/h/.codync");
        let find =
            |dir: &str| login_of_folder(Path::new(dir), data, Some("/h/.claude-pro".into()), Some(PathBuf::from("/h")));
        assert_eq!(find("/h/.claude-pro/"), Some(None));
        assert_eq!(find("/h/.claude"), None, "the terminal's own login, not the host's");
        assert_eq!(find(&format!("/h/.codync/login-profiles/claude/{id}/")), Some(Some(id.to_owned())));
        assert_eq!(
            login_of_folder(Path::new("/h/.claude"), data, None, Some(PathBuf::from("/h"))),
            Some(None),
            "without CLAUDE_CONFIG_DIR the default is ~/.claude"
        );
    }

    #[test]
    fn unified_windows_land_on_the_login_the_event_came_from() {
        use crate::LockExt;

        let hub = super::super::services::tests::hub();
        let reader = super::super::services::reader("claude").expect("reader");
        hub.update_usage(|usage| usage.list_login_profiles(reader, None, vec![("work".into(), "Work".into())]));
        ingest_claude_rate_limit(
            &hub,
            Some("work"),
            &json!({"status": "allowed", "unifiedWindows": {"seven_day_overage_included": {"utilization": 0.06}}}),
        );
        let usage = hub.usage.locked();
        assert_eq!(usage.windows("claude", Some("work")).expect("work")[0].id, "seven_day_fable");
    }
}
