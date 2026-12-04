//! Calls and response types for this app's own systemd unit: the home
//! page's status, restart and journal links. Mirrors backend/src/service.rs.
use super::*;

/// `systemctl --user status glpi-inv`, verbatim, plus what a restart is
/// judged by. Every field Option-free on purpose: the backend always sends
/// them, and a missing one is a parse error worth seeing.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ServiceStatus {
    pub command: String,
    pub code: i32,
    pub output: String,
    pub main_pid: u32,
    pub active_since: String,
    pub this_process: bool,
    pub restart_enabled: bool,
}

/// One page of `journalctl --user -u glpi-inv`. `cursor` is None when
/// nothing new arrived; keep the previous one then.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ServiceJournal {
    pub command: String,
    pub lines: Vec<String>,
    pub cursor: Option<String>,
}

/// The backend's own sentence on a failed call, else the HTTP status.
async fn error_of(res: reqwest::Response) -> String {
    let status = res.status();
    res.json::<serde_json::Value>()
        .await
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str().map(String::from)))
        .unwrap_or_else(|| status.to_string())
}

pub async fn fetch_service_status() -> Result<ServiceStatus, String> {
    let res = reqwest::Client::new()
        .get(api_url("/api/service/status"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(error_of(res).await);
    }
    res.json().await.map_err(|e| e.to_string())
}

/// Queue the restart. Ok carries the command the backend will run; the
/// restart itself happens a second later, after this reply.
pub async fn restart_service() -> Result<String, String> {
    let res = reqwest::Client::new()
        .post(api_url("/api/service/restart"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(error_of(res).await);
    }
    let v: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(v.get("command")
        .and_then(|c| c.as_str())
        .unwrap_or_default()
        .to_string())
}

/// The last lines, or with `after` only what came after that cursor.
pub async fn fetch_service_journal(after: Option<&str>) -> Result<ServiceJournal, String> {
    let mut req = reqwest::Client::new().get(api_url("/api/service/journal"));
    if let Some(c) = after {
        req = req.query(&[("after", c)]);
    }
    let res = req.send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(error_of(res).await);
    }
    res.json().await.map_err(|e| e.to_string())
}
