//! Calls and response types for reports. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// One saved report definition.
///
/// Every field `Option` or `#[serde(default)]` for the reason the whole file
/// follows: a backend that drifts should blank a cell, never fail the parse.
#[derive(Clone, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct ReportDef {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    /// `None` means every item type carrying the grouped field.
    #[serde(default)]
    pub itemtypes: Option<Vec<String>>,
    #[serde(default)]
    pub group_by: String,
    #[serde(default)]
    pub rollup: bool,
    /// Owner types counted through their link tables, in a second table.
    #[serde(default)]
    pub relations: Option<Vec<String>>,
    /// Column name to required value. `None` when there are none.
    #[serde(default)]
    pub filters: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    pub is_active: bool,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct ReportList {
    #[serde(default)]
    pub definitions: Vec<ReportDef>,
    /// Whether GLPI_INV_REPORT_WRITES is set on the backend. The form is
    /// hidden when it is not, rather than shown and answered 403 on submit.
    #[serde(default)]
    pub writes_enabled: bool,
}

pub async fn fetch_reports() -> Result<ReportList, ApiError> {
    get_json::<ReportList>("/api/reports").await
}

/// Saves a definition. The backend's own `error` is lifted out of the body:
/// a refused definition says which field is wrong and in what way, and that
/// sentence belongs beside the field rather than in a status code.
pub async fn create_report(def: &ReportDef) -> Result<(), String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/reports"))
        .json(&report_body(def))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    api_result(r).await
}

/// Replaces a saved definition in place, keeping its id - and so its GLPI
/// menu entry and any link to it.
pub async fn update_report(id: i64, def: &ReportDef) -> Result<(), String> {
    let r = reqwest::Client::new()
        .put(api_url(&format!("/api/reports/{id}")))
        .json(&report_body(def))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    api_result(r).await
}

/// The backend's `NewReport`: everything but the id and `is_active`.
pub(super) fn report_body(def: &ReportDef) -> serde_json::Value {
    serde_json::json!({
        "name": def.name,
        "itemtypes": def.itemtypes,
        "group_by": def.group_by,
        "rollup": def.rollup,
        "relations": def.relations,
        "filters": def.filters,
    })
}

pub async fn delete_report(id: i64) -> Result<(), String> {
    let r = reqwest::Client::new()
        .delete(api_url(&format!("/api/reports/{id}")))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    api_result(r).await
}

/// A saved SQL report: one read-only SELECT the swcat plugin renders in GLPI.
#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct SqlReport {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub date_mod: Option<String>,
    /// The latest run in GLPI (previews here do not count).
    #[serde(default)]
    pub last_run: Option<String>,
    #[serde(default)]
    pub last_ms: Option<u32>,
    #[serde(default)]
    pub last_rows: Option<u32>,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct SqlReportList {
    #[serde(default)]
    pub reports: Vec<SqlReport>,
    /// False until the updated swcat plugin has run once in GLPI.
    #[serde(default)]
    pub table_present: bool,
    /// Whether GLPI_INV_SQL_REPORT_WRITES is set.
    #[serde(default)]
    pub writes_enabled: bool,
    #[serde(default)]
    pub preview_rows: Option<usize>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct SqlPreview {
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<Option<String>>>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub ms: Option<u64>,
}

pub async fn fetch_sql_reports() -> Result<SqlReportList, ApiError> {
    get_json::<SqlReportList>("/api/sql-reports").await
}

/// Runs a query read-only on the backend. The error is the backend's own
/// sentence: why the query was refused, or MariaDB's message.
pub async fn preview_sql(query: &str) -> Result<SqlPreview, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/sql-reports/preview"))
        .json(&serde_json::json!({ "query": query }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(api_result(r).await.err().unwrap_or_default());
    }
    r.json::<SqlPreview>().await.map_err(|e| e.to_string())
}

/// Creates (`id` None) or replaces a saved SQL report.
pub async fn save_sql_report(
    id: Option<i64>,
    name: &str,
    query: &str,
    comment: &str,
    is_active: bool,
) -> Result<(), String> {
    let body = serde_json::json!({
        "name": name, "query": query, "comment": comment, "is_active": is_active,
    });
    let c = reqwest::Client::new();
    let req = match id {
        None => c.post(api_url("/api/sql-reports")),
        Some(id) => c.put(api_url(&format!("/api/sql-reports/{id}"))),
    };
    let r = req.json(&body).send().await.map_err(|e| e.to_string())?;
    api_result(r).await
}

pub async fn delete_sql_report(id: i64) -> Result<(), String> {
    let r = reqwest::Client::new()
        .delete(api_url(&format!("/api/sql-reports/{id}")))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    api_result(r).await
}

// ---------------------------------------------------------- report builder UI

/// The parts of the schema map the graphical builder needs. Columns are the
/// backend's tuples: name, type, nullable, default.
#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct MapTable {
    #[serde(default)]
    pub t: String,
    #[serde(default)]
    pub c: Vec<(String, String, u8, Option<String>)>,
    /// Outgoing links: (column, target table).
    #[serde(default)]
    pub o: Vec<(String, String)>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct MapLabel {
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct MapInfo {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct BuilderSchema {
    #[serde(default)]
    pub tables: Vec<MapTable>,
    #[serde(default)]
    pub labels: std::collections::BTreeMap<String, std::collections::BTreeMap<String, MapLabel>>,
    #[serde(default)]
    pub info: std::collections::BTreeMap<String, MapInfo>,
}

pub async fn fetch_builder_schema() -> Result<BuilderSchema, ApiError> {
    get_json::<BuilderSchema>("/api/schema-map").await
}

/// Turns the builder's choices into SQL on the backend, which checks every
/// name against the live catalogue. The error is the backend's sentence.
pub async fn build_sql(spec: &serde_json::Value) -> Result<String, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/sql-reports/build"))
        .json(spec)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(api_result(r).await.err().unwrap_or_default());
    }
    let v = r
        .json::<serde_json::Value>()
        .await
        .map_err(|e| e.to_string())?;
    v.get("sql")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .ok_or_else(|| "The backend returned no SQL.".to_string())
}

// ----------------------------------------------------------- php-fpm pools
