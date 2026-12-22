//! Calls and types for the Trigger maker (backend/src/api/triggers.rs,
//! backend/src/glpi/triggers.rs). Duplicates the backend's types on purpose;
//! every field defaults, so a drifting backend blanks a cell, not the page.
use super::*;

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct TriggerCatalog {
    #[serde(default)]
    pub plugin_ready: bool,
    #[serde(default)]
    pub itemtypes: Vec<TriggerItemtype>,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default)]
    pub ops: Vec<String>,
    #[serde(default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub writes_enabled: bool,
    #[serde(default)]
    pub tests_enabled: bool,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct TriggerItemtype {
    #[serde(default)]
    pub menu: String,
    #[serde(default)]
    pub itemtype: String,
    #[serde(default)]
    pub table: String,
    #[serde(default)]
    pub fields: Vec<TriggerField>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct TriggerField {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
}

/// One trigger, as stored by the swcat plugin.
#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct Trigger {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub itemtype: String,
    #[serde(default)]
    pub field: String,
    #[serde(default)]
    pub on_event: String,
    #[serde(default)]
    pub condition_op: String,
    #[serde(default)]
    pub condition_value: Option<String>,
    #[serde(default)]
    pub action_type: String,
    #[serde(default)]
    pub action_args: Option<String>,
    #[serde(default)]
    pub is_active: bool,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct TriggerLogRow {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub triggers_id: i64,
    #[serde(default)]
    pub itemtype: String,
    #[serde(default)]
    pub items_id: i64,
    #[serde(default)]
    pub field: String,
    #[serde(default)]
    pub old_value: Option<String>,
    #[serde(default)]
    pub new_value: Option<String>,
    #[serde(default)]
    pub action_type: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct TriggerTest {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub steps: Vec<TriggerTestStep>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct TriggerTestStep {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub detail: String,
}

pub async fn fetch_trigger_catalog() -> Result<TriggerCatalog, ApiError> {
    get_json::<TriggerCatalog>("/api/triggers/catalog").await
}

pub async fn fetch_triggers() -> Result<Vec<Trigger>, ApiError> {
    get_json::<Vec<Trigger>>("/api/triggers").await
}

pub async fn fetch_trigger_log() -> Result<Vec<TriggerLogRow>, ApiError> {
    get_json::<Vec<TriggerLogRow>>("/api/triggers/log?limit=50").await
}

/// Saves a new trigger; the backend's own sentence on refusal.
pub async fn create_trigger(t: &Trigger) -> Result<i64, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/triggers"))
        .json(t)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return api_result(r).await.map(|_| 0);
    }
    let v: serde_json::Value = r.json().await.map_err(|e| e.to_string())?;
    Ok(v.get("id").and_then(|i| i.as_i64()).unwrap_or(0))
}

pub async fn switch_trigger(id: i64, is_active: bool) -> Result<(), String> {
    let r = reqwest::Client::new()
        .patch(api_url(&format!("/api/triggers/{id}")))
        .json(&serde_json::json!({ "is_active": is_active }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    api_result(r).await
}

pub async fn delete_trigger(id: i64) -> Result<(), String> {
    let r = reqwest::Client::new()
        .delete(api_url(&format!("/api/triggers/{id}")))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    api_result(r).await
}

pub async fn test_trigger(id: i64) -> Result<TriggerTest, String> {
    let r = reqwest::Client::new()
        .post(api_url(&format!("/api/triggers/{id}/test")))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return api_result(r).await.map(|_| TriggerTest::default());
    }
    r.json::<TriggerTest>().await.map_err(|e| e.to_string())
}
