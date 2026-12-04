//! Calls and response types for rules. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// One of GLPI's rule collections, counted.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RuleCollection {
    #[serde(default)]
    pub rule_type: String,
    /// GLPI's own label, translated by the install rather than by this app.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub active: usize,
    /// Rules that refuse an import rather than letting it through. Zero for
    /// every collection but the import one, where it is the whole point.
    #[serde(default)]
    pub denies: usize,
    /// Rules carrying GLPI's "Skip remaining rules" action. Structurally zero
    /// for a collection that already stops at the first match, which is why
    /// the import tile does not report it.
    #[serde(default)]
    pub stops: usize,
    /// The rules themselves, in GLPI's ranking order. Empty from a backend
    /// that does not send them yet, which renders as a link with nothing
    /// under it rather than as a failed page.
    #[serde(default)]
    pub rules: Vec<RuleSummary>,
}

/// One rule, as much of it as can be read without interpreting it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RuleSummary {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ranking: i64,
    #[serde(default)]
    pub is_active: bool,
    /// Sets `_ignore_import`: this one can refuse a submission outright.
    #[serde(default)]
    pub denies: bool,
    #[serde(default)]
    pub criteria: usize,
    #[serde(default)]
    pub actions: usize,
}

/// The rule collections the Rules page tiles.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RulesReport {
    /// False when GLPI served no rule collections at all. Not the same as
    /// empty collections, which is an answer.
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub collections: Vec<RuleCollection>,
    /// Rule types GLPI declined to serve - a 403, meaning the account's
    /// profile lacks READ on them. Their rules exist and are not in the counts
    /// above, which is why this is rendered rather than ignored.
    #[serde(default)]
    pub refused: Vec<String>,
}

impl RulesReport {
    /// One collection by GLPI's identifier. The tiles ask by name rather than
    /// by position: the order is GLPI's and is not promised to anyone.
    pub fn collection(&self, rule_type: &str) -> Option<&RuleCollection> {
        self.collections.iter().find(|c| c.rule_type == rule_type)
    }
}

pub async fn fetch_rules() -> Result<RulesReport, ApiError> {
    get_json::<RulesReport>("/api/rules").await
}

/// One structural fault on one rule. Mirrors backend `glpi::rule_audit::Finding`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleFinding {
    #[serde(default)]
    pub rule_type: String,
    #[serde(default)]
    pub rules_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ranking: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub other_id: Option<i64>,
    #[serde(default)]
    pub other_name: Option<String>,
    #[serde(default)]
    pub source: String,
}

/// One collection's audit. Mirrors backend `glpi::rule_audit::CollectionAudit`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleCollectionAudit {
    #[serde(default)]
    pub rule_type: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub active: usize,
    #[serde(default)]
    pub stops_on_first_match: Option<bool>,
    /// Set when the collection could not be read. Never render as clean.
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub findings: Vec<RuleFinding>,
}

pub async fn fetch_rule_audit() -> Result<Vec<RuleCollectionAudit>, ApiError> {
    get_json::<Vec<RuleCollectionAudit>>("/api/rules/audit").await
}

/// One computer the stale-agent rule matches. Mirrors backend
/// `glpi::rule_runner::StaleAgentMatch`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StaleAgentMatch {
    #[serde(default)]
    pub computers_id: i64,
    #[serde(default)]
    pub computer_name: Option<String>,
    #[serde(default)]
    pub agent_name: Option<String>,
    #[serde(default)]
    pub days_silent: Option<i64>,
    #[serde(default)]
    pub status_name: Option<String>,
    #[serde(default)]
    pub already_done: bool,
}

/// Mirrors backend `glpi::rule_runner::StaleAgentPlan`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StaleAgentPlan {
    #[serde(default)]
    pub days: i64,
    #[serde(default)]
    pub target_status_id: Option<i64>,
    #[serde(default)]
    pub target_status_name: Option<String>,
    #[serde(default)]
    pub problem: Option<String>,
    #[serde(default)]
    pub writes_enabled: bool,
    #[serde(default)]
    pub matches: Vec<StaleAgentMatch>,
}

/// Mirrors backend `glpi::rule_runner::ApplyResult`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleApplyResult {
    #[serde(default)]
    pub computers_id: i64,
    #[serde(default)]
    pub computer_name: Option<String>,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    /// Defaults to true so an older backend, which has no log, does not
    /// raise a "not logged" warning on every row.
    #[serde(default = "yes")]
    pub logged: bool,
}

pub(super) fn yes() -> bool {
    true
}

/// One row of glpi_inv.rule_actions. Mirrors backend `glpi::rule_log::Action`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleAction {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub items_id: i64,
    #[serde(default)]
    pub item_name: Option<String>,
    #[serde(default)]
    pub field: String,
    #[serde(default)]
    pub old_value: Option<String>,
    #[serde(default)]
    pub new_value: Option<String>,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleActionLog {
    /// False when the backend has no database: no log, not an empty one.
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub actions: Vec<RuleAction>,
}

pub async fn fetch_rule_action_log() -> Result<RuleActionLog, ApiError> {
    get_json::<RuleActionLog>("/api/rules/runner/log").await
}

pub async fn fetch_stale_agent_plan() -> Result<StaleAgentPlan, ApiError> {
    get_json::<StaleAgentPlan>("/api/rules/runner/stale-agent").await
}

/// Applies the stale-agent rule. The backend re-plans from fresh data, so
/// nothing is sent but the request itself.
pub async fn apply_stale_agent() -> Result<Vec<RuleApplyResult>, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/rules/runner/stale-agent/apply"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = r.status();
    let body = r.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        let msg = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_else(|| format!("{status}: {body}"));
        return Err(msg);
    }
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

/// The swcat restore hook's switch. Mirrors backend
/// `glpi::swcat_settings::SwcatSettings`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SwcatSettings {
    /// The plugin code that reads the switch is installed.
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub restore_status_on_inventory: bool,
    /// Empty = the plugin uses GLPI's own stale_agents_status.
    #[serde(default)]
    pub restore_from_states: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RestoreHook {
    pub settings: SwcatSettings,
    /// GLPI_INV_SWCAT_SETTINGS_WRITES is on.
    #[serde(default)]
    pub writes_enabled: bool,
}

pub async fn fetch_restore_hook() -> Result<RestoreHook, ApiError> {
    get_json::<RestoreHook>("/api/rules/restore-hook").await
}

/// Switches the hook. Returns the settings as stored afterwards.
pub async fn set_restore_hook(
    enabled: bool,
    restore_from_states: Vec<i64>,
) -> Result<RestoreHook, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/rules/restore-hook"))
        .json(&serde_json::json!({
            "enabled": enabled,
            "restore_from_states": restore_from_states,
        }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = r.status();
    let body = r.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        let msg = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_else(|| format!("{status}: {body}"));
        return Err(msg);
    }
    serde_json::from_str(&body).map_err(|e| e.to_string())
}
