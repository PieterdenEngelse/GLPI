//! Calls and response types for db. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// What the MariaDB instance behind GLPI reports about itself.
///
/// Every field is `Option` or defaulted for the reason the whole file is: a
/// backend one version ahead must degrade to a blank cell, not a parse
/// failure that blanks the page.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct ServerFacts {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub flavour: String,
    #[serde(default)]
    pub uptime_seconds: u64,
    #[serde(default)]
    pub variables: Vec<ServerSetting>,
    #[serde(default)]
    pub engines: Vec<(String, String)>,
    #[serde(default)]
    pub glpi_tables: u64,
    #[serde(default)]
    pub glpi_bytes: u64,
    #[serde(default)]
    pub glpi_other_engines: Vec<(String, String)>,
}

/// One of the ten settings on the server panel. Mirrors the backend's
/// ServerSetting - `origin` is the field the panel is really for, since a
/// value equal to its default says nothing about whether anyone chose it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct ServerSetting {
    pub name: String,
    pub value: String,
    /// None where the server publishes no default. Not a divergence - there
    /// is nothing on the other side to differ from.
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct MariadbReport {
    /// False when the app has no database URL. The page says so rather than
    /// rendering an empty table - "not configured" and "nothing found" are
    /// opposite answers.
    #[serde(default)]
    pub configured: bool,
    pub facts: Option<ServerFacts>,
}

/// One plugin as the server describes it. Every field defaulted, like the
/// rest of this module: a backend that stops sending one degrades to a blank
/// cell instead of failing the whole panel.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Plugin {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub maturity: String,
    /// None for a plugin compiled into the server binary, which is all of
    /// them on this install.
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub load_option: String,
    #[serde(default)]
    pub description: String,
}

/// The plugins of one type, grouped and ordered by the backend.
///
/// The page does not sort these: largest group first is the backend's
/// decision and re-sorting here would be two orders of the same list.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct PluginType {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub plugins: Vec<Plugin>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct PluginsReport {
    /// False when the app has no database URL, exactly as MariadbReport uses
    /// it: six empty groups and "cannot look" are opposite answers.
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub types: Vec<PluginType>,
}

/// Whether the slow query log is on and where it writes.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub threshold_seconds: f64,
    #[serde(default)]
    pub log_output: String,
    /// Readable over SQL. Without it there is nothing for the button to run.
    #[serde(default)]
    pub to_table: bool,
    #[serde(default)]
    pub to_file: bool,
    #[serde(default)]
    pub file: String,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogReport {
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub settings: Option<SlowLogSettings>,
}

/// One logged query. `rows_examined` against `rows_sent` is the field pair
/// worth reading - the duration says it was slow, the ratio says why.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowQuery {
    #[serde(default)]
    pub start_time: String,
    #[serde(default)]
    pub seconds: f64,
    #[serde(default)]
    pub lock_seconds: f64,
    #[serde(default)]
    pub rows_sent: u64,
    #[serde(default)]
    pub rows_examined: u64,
    #[serde(default)]
    pub db: String,
    #[serde(default)]
    pub sql_text: String,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogEntries {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub entries: Vec<SlowQuery>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogEntriesReport {
    #[serde(default)]
    pub configured: bool,
    /// False when log_output omits TABLE: the table is then empty by design,
    /// which is not the same as nothing being slow.
    #[serde(default)]
    pub to_table: bool,
    #[serde(default)]
    pub limit: u32,
    #[serde(default)]
    pub entries: Option<SlowLogEntries>,
}

/// One attribute of a GLPI table, carrying each property a client shows for
/// it.
///
/// Duplicates the backend's struct deliberately, as every type here does, and
/// every field is `Option` or defaulted for the same reason: a backend that
/// drops a field should blank one cell rather than fail the whole page.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Attribute {
    #[serde(default)]
    pub position: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub datatype: String,
    /// None where the type takes no parenthesised part, as `timestamp` does.
    #[serde(default)]
    pub length_set: Option<String>,
    #[serde(default)]
    pub unsigned: bool,
    #[serde(default)]
    pub allow_null: bool,
    #[serde(default)]
    pub zerofill: bool,
    /// None is the designer's "No default" - nothing to fall back on, so the
    /// attribute must be given a value. Distinct from a default of NULL.
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub collation: Option<String>,
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub virtuality: Option<String>,
    #[serde(default)]
    pub invisible: bool,
    #[serde(default)]
    pub compressed: bool,
    /// PRI, MUL, UNI or empty - what the designer draws as key icons.
    #[serde(default)]
    pub key: String,
}

/// One property, as the backend sends it: heading, where its value is read
/// from, and what it means.
///
/// A tuple rather than a struct because that is the shape the backend's const
/// is in, and naming it twice would be two places to keep in step.
pub type AttributeProperty = (String, String, String);

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct AttributesReport {
    /// False when the app has no database URL. Applies to `attributes` only -
    /// `properties` is the app's own list and arrives either way.
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub table: String,
    /// How many tables the schema holds, so the page can say what this one is
    /// one of. None when the database cannot be read.
    #[serde(default)]
    pub tables_total: Option<usize>,
    #[serde(default)]
    pub attributes: Vec<Attribute>,
    #[serde(default)]
    pub properties: Vec<AttributeProperty>,
}

/// One group of InnoDB settings. The grouping is the backend's, and the
/// order of the groups is the order they are rendered in - the panel does
/// not sort them, because the order is a reading order rather than
/// alphabetical.
/// One setting, with the server's own description of it when the server has
/// one. `help` is None for the two this server reports but does not
/// document; the panel says that rather than showing an empty button.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbSetting {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub help: Option<String>,
    /// Startup-only on this server - 31 of 137. The row renders as text.
    #[serde(default)]
    pub read_only: bool,
    /// Every value the server will accept, for booleans and enums. Empty for
    /// everything else, which is what makes it the test for "does this row
    /// get a dropdown".
    #[serde(default)]
    pub options: Vec<String>,
    /// The server's own word: BOOLEAN, ENUM, BIGINT UNSIGNED, DOUBLE,
    /// VARCHAR and so on. Anything this app does not recognise falls back to
    /// a text box rather than to nothing.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub min: Option<String>,
    #[serde(default)]
    pub max: Option<String>,
    #[serde(default)]
    pub block: Option<String>,
    #[serde(default)]
    pub default: Option<String>,
    /// What the startup file asks for, if it names this setting. None means
    /// a restart hands it back to my.cnf and the compiled default; a value
    /// differing from `value` means the file and the running server disagree.
    #[serde(default)]
    pub persisted: Option<String>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbGroup {
    pub category: String,
    #[serde(default)]
    pub variables: Vec<InnodbSetting>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbReport {
    #[serde(default)]
    pub configured: bool,
    /// Whether the backend will accept a change at all. False is the default
    /// and the panel says why rather than hiding its controls.
    #[serde(default)]
    pub writes_enabled: bool,
    /// Where persisted settings are written. None means no startup file is
    /// configured, and the panel says a change lasts until the next restart
    /// rather than offering to keep it.
    #[serde(default)]
    pub persist_path: Option<String>,
    #[serde(default)]
    pub groups: Vec<InnodbGroup>,
}

/// What a write did: what was asked for, and what the server reports now.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbChange {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub requested: String,
    #[serde(default)]
    pub value: String,
}

/// One system variable, with the tier the backend put it in.
///
/// `tier` is the backend's word and is rendered as given. Classifying here
/// too would mean two lists of names drifting apart, and the backend's is
/// the one with tests behind it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Variable {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub tier: String,
    /// What it is for, as against `tier`, which is what changing it costs.
    /// The backend's opinion - see its `vargroup` module. Defaulted like the
    /// rest, so a backend that has not got this field yet degrades to one
    /// unnamed group rather than failing to parse.
    #[serde(default)]
    pub group: String,
    /// Whether SET GLOBAL can touch this at all, which is NOT `!read_only`:
    /// a SESSION ONLY variable reports READ_ONLY = NO and still has no global
    /// value. 13 rows on this server sit in the live tier and cannot be set.
    #[serde(default)]
    pub settable: bool,
    /// The server's own word for the type, which decides the control.
    #[serde(default)]
    pub kind: String,
    /// Everything an enum or boolean accepts. Empty for everything else, and
    /// the reason a select can never propose a value the server refuses.
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub min: Option<String>,
    #[serde(default)]
    pub max: Option<String>,
    #[serde(default)]
    pub default: Option<String>,
    /// Why this one needs confirming first, when it does. The backend decides
    /// and sends the text - duplicating the list here would be two lists.
    #[serde(default)]
    pub hazard: Option<String>,
    /// What the startup file asks for, when it names this variable.
    ///
    /// Beside `value`, not instead of it: a line in that file is what the
    /// NEXT start applies, and the running server can have been set to
    /// something else since. The two disagreeing is the finding.
    #[serde(default)]
    pub persisted: Option<String>,
}

/// Every system variable the server has, in one response.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct VariablesReport {
    #[serde(default)]
    pub configured: bool,
    /// Whether this backend accepts writes at all. False is the default, so a
    /// backend too old to say anything is read as refusing - the safe way for
    /// that guess to be wrong.
    #[serde(default)]
    pub writes_enabled: bool,
    /// Where a kept value is written, if anywhere. None means nothing can
    /// outlive a restart, and the page says so rather than offering a Keep
    /// control that writes to nothing.
    #[serde(default)]
    pub persist_path: Option<String>,
    #[serde(default)]
    pub variables: Vec<Variable>,
}

/// Keep a variable across restarts, or stop keeping it.
///
/// `Some(value)` writes it into the file MariaDB replays at startup; None
/// drops the line and leaves the running server exactly as it is - what
/// changes is the next start, not this one.
pub async fn persist_variable(name: &str, value: Option<&str>) -> Result<(), String> {
    let req =
        reqwest::Client::new().post(api_url(&format!("/api/mariadb/variables/{name}/persist")));
    let req = match value {
        Some(v) => req.json(&serde_json::json!({ "value": v })),
        None => req,
    };

    let r = req.send().await.map_err(|e| e.to_string())?;
    if r.status().is_success() {
        return Ok(());
    }
    let status = r.status();
    match r.json::<serde_json::Value>().await {
        Ok(v) => Err(v
            .get("error")
            .and_then(|e| e.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| status.to_string())),
        Err(_) => Err(status.to_string()),
    }
}

/// What came back from trying to set a variable.
///
/// The confirm case is not an error and must not render as one: nothing has
/// gone wrong, the server is intact, and what is being asked for is a second
/// press with the consequence in view.
pub enum SetOutcome {
    Done(VariableChange),
    NeedsConfirmation(String),
}

/// What a write did, and whether it survives a restart.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct VariableChange {
    #[serde(default)]
    pub value: String,
    /// Whether the startup file now carries it too. Setting keeps by
    /// default, so false means there was nowhere to keep it - which the row
    /// has to say, because the change itself did happen.
    #[serde(default)]
    pub kept: bool,
}

/// Set one system variable on the running server.
///
/// `confirm` is only consulted for the nine names the backend guards; for
/// everything else the first request is the only one. The 409 that asks for
/// it is deliberately distinguished from the 400 that means the value itself
/// is wrong, because they need opposite things from the reader.
pub async fn set_variable(name: &str, value: &str, confirm: bool) -> Result<SetOutcome, String> {
    let r = reqwest::Client::new()
        .post(api_url(&format!("/api/mariadb/variables/{name}")))
        .json(&serde_json::json!({ "value": value, "confirm": confirm }))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if r.status().is_success() {
        return r
            .json::<VariableChange>()
            .await
            .map(SetOutcome::Done)
            .map_err(|e| e.to_string());
    }

    let status = r.status();
    let body = r.json::<serde_json::Value>().await.ok();
    if status == reqwest::StatusCode::CONFLICT {
        if let Some(w) = body
            .as_ref()
            .and_then(|v| v.get("warning"))
            .and_then(|w| w.as_str())
        {
            return Ok(SetOutcome::NeedsConfirmation(w.to_string()));
        }
    }
    Err(body
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
        .unwrap_or_else(|| status.to_string()))
}

/// The whole variable space, about 700 rows. Its own request for the same
/// reason the InnoDB one is: only the tier pages read it, and the panels
/// that load with the page must not pay for it.
pub async fn fetch_variables() -> Result<VariablesReport, ApiError> {
    get_json::<VariablesReport>("/api/mariadb/variables").await
}

/// Every InnoDB setting the server has, grouped. Its own request rather than
/// part of the facts: 137 rows that only one panel reads.
pub async fn fetch_innodb() -> Result<InnodbReport, ApiError> {
    get_json::<InnodbReport>("/api/mariadb/innodb").await
}

/// Set one InnoDB setting, and report what it became.
///
/// The only request this app makes that is not a GET. A refusal comes back
/// as 400 with the reason in `error`, and that sentence is what the panel
/// shows: the server's own objection beats anything this layer could invent
/// about why a value was not taken.
pub async fn set_innodb(name: &str, value: &str) -> Result<InnodbChange, String> {
    let r = reqwest::Client::new()
        .post(api_url(&format!("/api/mariadb/innodb/{name}")))
        .json(&serde_json::json!({ "value": value }))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if r.status().is_success() {
        return r.json::<InnodbChange>().await.map_err(|e| e.to_string());
    }
    // The body carries the reason; the status alone would reduce "takes one
    // of OFF, ON" to "400".
    let status = r.status();
    match r.json::<serde_json::Value>().await {
        Ok(v) => Err(v
            .get("error")
            .and_then(|e| e.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| status.to_string())),
        Err(_) => Err(status.to_string()),
    }
}

/// Keep a setting across restarts, or stop keeping it.
///
/// `Some(value)` writes it into the file MariaDB replays at startup; None
/// drops the line, leaving the running server exactly as it is - what is
/// being changed is the next restart, not this one.
pub async fn persist_innodb(name: &str, value: Option<&str>) -> Result<(), String> {
    let url = api_url(&format!("/api/mariadb/innodb/{name}/persist"));
    let req = reqwest::Client::new().post(url);
    let req = match value {
        Some(v) => req.json(&serde_json::json!({ "value": v })),
        None => req,
    };

    let r = req.send().await.map_err(|e| e.to_string())?;
    if r.status().is_success() {
        return Ok(());
    }
    let status = r.status();
    match r.json::<serde_json::Value>().await {
        Ok(v) => Err(v
            .get("error")
            .and_then(|e| e.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| status.to_string())),
        Err(_) => Err(status.to_string()),
    }
}

/// What scripts/db-restart.sh said.
///
/// `code` is the script's own exit status and the UI reads it rather than the
/// HTTP status: 0 done, 2 misuse, 3 not possible on this operating system, 4
/// tried and failed. 3 is not an error - on NixOS it is the normal answer for
/// the settings link, and what comes back is the instructions.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RestartRun {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub preview: bool,
}

/// Ask the backend to run the restart script.
///
/// `preview` sets DRY_RUN in the script, which prints the commands and runs
/// nothing - that is what both links do first, so nothing restarts until a
/// second, separate click.
pub async fn db_restart(
    mode: &str,
    settings: &[String],
    preview: bool,
) -> Result<RestartRun, String> {
    let body = serde_json::json!({ "mode": mode, "settings": settings, "preview": preview });
    let res = reqwest::Client::new()
        .post(api_url("/api/db/restart"))
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let msg = res
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str().map(String::from)))
            .unwrap_or_else(|| status.to_string());
        return Err(msg);
    }
    res.json::<RestartRun>().await.map_err(|e| e.to_string())
}

/// Ask the backend to open HeidiSQL on its saved "testdb" session.
///
/// Returns the backend's one-line confirmation. The session itself - the
/// everyday one with port 3307 - is HeidiSQL's, saved in its own settings.
pub async fn heidi_testdb() -> Result<String, String> {
    let res = reqwest::Client::new()
        .post(api_url("/api/heidi/testdb"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let ok = res.status().is_success();
    let status = res.status();
    let v = res.json::<serde_json::Value>().await.ok();
    let field = |k: &str| {
        v.as_ref()
            .and_then(|v| v.get(k).and_then(|e| e.as_str().map(String::from)))
    };
    if ok {
        Ok(field("message").unwrap_or_else(|| "HeidiSQL is opening.".to_string()))
    } else {
        Err(field("error").unwrap_or_else(|| status.to_string()))
    }
}

/// Ask the backend to copy the main MariaDB into the test one.
///
/// The answer has RestartRun's shape - code, output, script, preview - and
/// the same exit-code scheme, so it reuses the type. `preview` runs the
/// script with DRY_RUN: it lists what would be replaced and changes nothing,
/// and is allowed even when the backend's copy flag is off.
pub async fn db_copy_test(preview: bool) -> Result<RestartRun, String> {
    let res = reqwest::Client::new()
        .post(api_url("/api/db/copy-test"))
        .json(&serde_json::json!({ "preview": preview }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let msg = res
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str().map(String::from)))
            .unwrap_or_else(|| status.to_string());
        return Err(msg);
    }
    res.json::<RestartRun>().await.map_err(|e| e.to_string())
}

pub async fn fetch_mariadb() -> Result<MariadbReport, ApiError> {
    get_json::<MariadbReport>("/api/mariadb").await
}

pub async fn fetch_plugins() -> Result<PluginsReport, ApiError> {
    get_json::<PluginsReport>("/api/mariadb/plugins").await
}

pub async fn fetch_attributes() -> Result<AttributesReport, ApiError> {
    get_json::<AttributesReport>("/api/mariadb/attributes").await
}

pub async fn fetch_slow_log() -> Result<SlowLogReport, ApiError> {
    get_json::<SlowLogReport>("/api/mariadb/slow-log").await
}

/// The query behind the perf tile's button. Separate from the settings
/// because it costs a full scan of a CSV table and the settings do not.
pub async fn fetch_slow_log_entries() -> Result<SlowLogEntriesReport, ApiError> {
    get_json::<SlowLogEntriesReport>("/api/mariadb/slow-log/entries").await
}

/// What the schema map was last built from. Every field `Option`, like the
/// rest of this file, so a drifting backend leaves a blank rather than a
/// failed parse.
#[derive(serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct SchemaMapSummary {
    pub generated_at: Option<String>,
    pub glpi_version: Option<String>,
    pub database: Option<String>,
    pub tables: Option<usize>,
    pub links: Option<usize>,
    pub menu_entries: Option<usize>,
}

/// The current schema map's summary. The backend builds the map on first
/// request, so the first call after a restart takes a few seconds.
pub async fn fetch_schema_summary() -> Result<SchemaMapSummary, ApiError> {
    get_json("/api/schema-map/summary").await
}

/// Rebuild the schema map from the current database and GLPI source.
/// Nothing is written anywhere; the backend replaces its in-memory copy.
pub async fn regenerate_schema_map() -> Result<SchemaMapSummary, String> {
    let res = reqwest::Client::new()
        .post(api_url("/api/schema-map/regenerate"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let msg = res
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str().map(String::from)))
            .unwrap_or_else(|| status.to_string());
        return Err(msg);
    }
    res.json::<SchemaMapSummary>()
        .await
        .map_err(|e| e.to_string())
}

// ------------------------------------------------------------- SQL reports
