//! HTTP handlers for db - split out of api/mod.rs on 2026-12-04.
use super::*;

/// What this app can say about refused submissions, including "nothing,
/// because no database access is configured".
#[derive(Serialize)]
pub(super) struct MariadbReport {
    /// False when GLPI_DB_URL is unset, exactly as the refused report uses
    /// it: "not configured" and "nothing to report" must not render alike.
    configured: bool,
    facts: Option<crate::glpi::refused::ServerFacts>,
}

/// Every plugin the server has, grouped by type.
///
/// Separate from /api/mariadb for the same reason as the InnoDB settings:
/// 71 rows against that payload's ten, wanted by one sub-tab only.
#[derive(serde::Serialize)]
pub(super) struct PluginsReport {
    /// False when GLPI_DB_URL is unset. An empty list and an unconfigured
    /// backend are opposite answers and the page renders them differently.
    configured: bool,
    types: Vec<crate::glpi::refused::PluginType>,
}

/// One GLPI table's attributes, and the properties a client shows for each.
///
/// The two travel together because the page reads them against each other:
/// five attributes and fourteen properties is the whole answer, and sending
/// them from two endpoints would let a page render half of it.
///
/// `properties` does not depend on `configured`. It is this app's list rather
/// than the server's, so it is answerable with no database at all - and a
/// page that hid it when the database was unreachable would withhold the half
/// that was never in doubt.
#[derive(serde::Serialize)]
pub(super) struct AttributesReport {
    /// False when GLPI_DB_URL is unset. Applies to `attributes` only.
    configured: bool,
    /// The table these attributes belong to, echoed so the page names it
    /// rather than implying five is a fact about GLPI's schema at large.
    table: &'static str,
    /// How many tables the schema holds, so the page can say what the one
    /// below is one of. None when the database cannot be read.
    tables_total: Option<usize>,
    attributes: Vec<crate::glpi::refused::Attribute>,
    /// Heading, information_schema source, meaning. Source is empty where the
    /// server publishes nothing for that property.
    properties: &'static [(&'static str, &'static str, &'static str); 14],
}

/// What the MariaDB instance behind GLPI actually is.
///
/// No entity scoping here, unlike `refused`: nothing in this answer is a
/// row of GLPI's data. It is the server's own description of itself, which
/// has no owner and no entity.
pub(super) async fn mariadb(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(db) = state.db.as_ref() else {
        return Ok(Json(MariadbReport {
            configured: false,
            facts: None,
        }));
    };
    Ok(Json(MariadbReport {
        configured: true,
        facts: Some(db.server_facts().await?),
    }))
}

/// What the server has loaded, by kind.
///
/// Read live rather than listed here: the types are whatever this build
/// compiled in, and a list written into the app would answer for the server
/// it was written against and no other.
pub(super) async fn mariadb_plugins(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(db) = state.db.as_ref() else {
        return Ok(Json(PluginsReport {
            configured: false,
            types: Vec::new(),
        }));
    };
    Ok(Json(PluginsReport {
        configured: true,
        types: db.plugins().await?,
    }))
}

/// The table HeidiSQL's designer was open on, and the one the attributes link
/// reads.
///
/// One table rather than a picker over 447: the question this answers is what
/// an attribute is as against what a property is, and that is the same answer
/// whichever table is in front of you. `table_attributes` takes the name, so
/// a picker is a UI away rather than a rewrite.
pub(super) const HEIDI_TABLE: &str = "glpi_alerts";

/// Whether the slow query log is on, for the perf page's tile.
///
/// Cheap by construction: four variables and no table scan, so the tile can
/// be part of the page load. What the log CONTAINS is the next handler, and
/// it is a button rather than a fetch for exactly that reason.
#[derive(Serialize)]
pub(super) struct SlowLogReport {
    /// False when GLPI_DB_URL is unset. "Cannot look" and "logging nothing"
    /// are opposite answers.
    configured: bool,
    settings: Option<crate::glpi::refused::SlowLogSettings>,
}

pub(super) async fn slow_log(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(db) = state.db.as_ref() else {
        return Ok(Json(SlowLogReport {
            configured: false,
            settings: None,
        }));
    };
    Ok(Json(SlowLogReport {
        configured: true,
        settings: Some(db.slow_log_settings().await?),
    }))
}

/// How many of the slowest queries the button asks for.
///
/// Twenty because the tile is a starting point, not a report: past the first
/// handful the answer is a digest tool, and the tile says so rather than
/// paging a CSV table that cannot be indexed.
pub(super) const SLOW_LOG_LIMIT: u32 = 20;

#[derive(Serialize)]
pub(super) struct SlowLogEntriesReport {
    configured: bool,
    /// False when log_output does not include TABLE - there is then nothing
    /// in mysql.slow_log to read however much the server is logging, and an
    /// empty list would say the opposite.
    to_table: bool,
    limit: u32,
    entries: Option<crate::glpi::refused::SlowLogEntries>,
}

/// The query the perf tile's button runs.
///
/// A GET, because it reads and nothing else: the button is a control in the
/// page's terms, not a write in HTTP's.
pub(super) async fn slow_log_entries(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(db) = state.db.as_ref() else {
        return Ok(Json(SlowLogEntriesReport {
            configured: false,
            to_table: false,
            limit: SLOW_LOG_LIMIT,
            entries: None,
        }));
    };

    // Checked before the scan rather than after: with log_output at FILE the
    // table is empty by design, and reporting that as "no slow queries" would
    // be the one wrong answer this endpoint can give.
    let settings = db.slow_log_settings().await?;
    if !settings.to_table {
        return Ok(Json(SlowLogEntriesReport {
            configured: true,
            to_table: false,
            limit: SLOW_LOG_LIMIT,
            entries: None,
        }));
    }

    Ok(Json(SlowLogEntriesReport {
        configured: true,
        to_table: true,
        limit: SLOW_LOG_LIMIT,
        entries: Some(db.slow_log_entries(SLOW_LOG_LIMIT).await?),
    }))
}

/// One table's attributes, with the properties a client shows for each.
///
/// Separate from /api/mariadb/plugins because it answers a different question
/// about the same client, and because the properties half is answerable with
/// no database at all.
pub(super) async fn mariadb_attributes(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let properties = &refused::ATTRIBUTE_PROPERTIES;

    let Some(db) = state.db.as_ref() else {
        return Ok(Json(AttributesReport {
            configured: false,
            table: HEIDI_TABLE,
            tables_total: None,
            attributes: Vec::new(),
            properties,
        }));
    };
    Ok(Json(AttributesReport {
        configured: true,
        table: HEIDI_TABLE,
        tables_total: Some(db.glpi_table_count().await? as usize),
        attributes: db.table_attributes(HEIDI_TABLE).await?,
        properties,
    }))
}

/// Every InnoDB setting, grouped.
///
/// Separate from /api/mariadb because of its size: 137 rows on this server
/// against the facts payload's ten, and only one panel wants them. The
/// grouping is this app's - MariaDB publishes none - and lives beside the
/// rules that decide it, in glpi::refused.
#[derive(Serialize)]
pub(super) struct InnodbReport {
    configured: bool,
    /// Whether this backend will accept a change. The panel renders its
    /// controls either way and says why they are disabled - a page that
    /// simply shows no buttons leaves the reader to guess whether the
    /// settings are read-only or the app is.
    writes_enabled: bool,
    /// Where persisted settings are written, if anywhere. Shown rather than
    /// hidden: a reader who wonders what "kept at startup" means should be
    /// able to go and read the file.
    persist_path: Option<String>,
    groups: Vec<refused::InnodbGroup>,
}

/// Every system variable, in four tiers.
#[derive(Serialize)]
pub(super) struct VariablesReport {
    configured: bool,
    /// Whether this backend will accept a write at all. The page asks so it
    /// can say why a row has no control, rather than rendering one that is
    /// refused on use.
    writes_enabled: bool,
    /// Where a kept value is written, when anywhere. None means a change
    /// cannot outlive a restart, which the page says plainly rather than
    /// offering a Keep control that writes to nothing.
    persist_path: Option<String>,
    variables: Vec<refused::Variable>,
}

/// The whole variable space, each row tagged with what changing it costs and
/// with what the server will accept for it.
///
/// This used to say "no write path, deliberately", on the grounds that a SET
/// GLOBAL reachable for any variable the server has is a different decision
/// from the one made for InnoDB's 137. That was right, and the decision has
/// since been taken rather than drifted into: `set_variable` below is that
/// write, it has a flag of its own rather than inheriting the InnoDB one, and
/// the nine names that can take the server or GLPI down are set only on a
/// second, informed request. The old reasoning is kept here because it is
/// still the argument for every one of those guards.
pub(super) async fn variables(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let persist_path = state.init.as_ref().map(|f| f.path().display().to_string());

    let Some(db) = state.db.as_ref() else {
        return Ok(Json(VariablesReport {
            configured: false,
            writes_enabled: state.variable_writes,
            persist_path,
            variables: Vec::new(),
        }));
    };

    // What the startup file asks for, folded into the rows it is about, so a
    // row can show "this is what a restart will give you" beside what the
    // server has now. An unreadable file reads as nothing persisted rather
    // than failing the page: the variables are still worth seeing, and the
    // disagreement is what the column is for.
    let persisted = state
        .init
        .as_ref()
        .map(|f| f.read().unwrap_or_default())
        .unwrap_or_default();

    let mut variables = db.variables().await?;
    for v in &mut variables {
        v.persisted = persisted.get(&v.name).cloned();
    }

    Ok(Json(VariablesReport {
        configured: true,
        writes_enabled: state.variable_writes,
        persist_path,
        variables,
    }))
}

/// Set one system variable on the running server.
///
/// The general case of `set_innodb`, behind its own flag, and with one step
/// that write does not have: a variable named in `glpi::hazard` is answered
/// 409 with the reason the first time and only set when the caller comes back
/// with `confirm`. The two-visit shape is the restart links' - preview, then
/// commit - because the cost is invisible in the control that performs it.
///
/// 409 rather than 400 so the page can tell "come back and mean it" from "the
/// server will not take that value", which look identical at 400 and need
/// opposite things from the reader.
pub(super) async fn set_variable(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(body): Json<VariableWrite>,
) -> axum::response::Response {
    if !state.variable_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "System variables are read-only in this backend. Start it with \
                          GLPI_INV_VARIABLE_WRITES=1 to allow changes.",
            })),
        )
            .into_response();
    }
    let Some(db) = state.db.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No database connection is configured, so there is no server to set."
            })),
        )
            .into_response();
    };

    // Before the write and before any validation: what this asks the reader
    // is whether they want the consequence, which does not depend on whether
    // the value parses.
    if let Some(why) = crate::glpi::hazard::hazard(&name) {
        if !body.confirm {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "confirm_required": true,
                    "name": name,
                    "warning": why,
                })),
            )
                .into_response();
        }
        tracing::warn!("confirmed hazard: SET GLOBAL {name} = {:?}", body.value);
    }

    match db.set_variable(&name, &body.value).await {
        Ok(done) => {
            tracing::info!(
                "SET GLOBAL {} = {:?}, now {:?}",
                done.name,
                body.value,
                done.value
            );
            // Setting keeps, unless there is nowhere to keep it.
            //
            // The two were separate endpoints at first and the split was
            // wrong in practice: a value set and not kept reverts at the next
            // restart with nothing on the row saying it will, so the control
            // that appeared to work was the one that silently did not last.
            // Making the common case the default leaves un-keeping as the
            // deliberate act, which is the right way round - it is the
            // reversible one.
            //
            // A failure to keep does NOT fail the request. The server has
            // already taken the value; reporting an error now would describe
            // a write that happened as one that did not. It comes back as
            // `kept`, and the page says which.
            let kept = match state.init.as_ref() {
                Some(init) => match init.upsert(&done.name, &done.literal) {
                    Ok(()) => true,
                    Err(e) => {
                        tracing::warn!("set {} but could not keep it: {e:#}", done.name);
                        false
                    }
                },
                None => false,
            };

            Json(VariableChange {
                name: done.name,
                requested: body.value,
                value: done.value,
                kept,
            })
            .into_response()
        }
        Err(e) => bad_request(e),
    }
}

/// What a write did, and whether it will still be true after a restart.
#[derive(Serialize)]
pub(super) struct VariableChange {
    name: String,
    /// What was asked for.
    requested: String,
    /// What the server reports now. Not the same thing: a numeric value is
    /// rounded to the setting's block size, and a buffer pool resize is
    /// asynchronous, so this can lag or differ.
    value: String,
    /// Whether the startup file now carries it. False means the change is
    /// real but lasts only until the next restart - either because no
    /// startup file is configured, or because writing it failed.
    kept: bool,
}

/// Keep a variable across restarts, or stop keeping it.
///
/// The general case of `persist_innodb`, writing to the same file and under
/// the same flag as the general write. `Some(body)` adds or replaces the
/// line; no body drops it, which changes the next startup and deliberately
/// leaves the running server exactly as it is - silently reverting a live
/// value would be a second change nobody asked for.
///
/// Hazards are NOT re-confirmed here, and that is deliberate: a line in this
/// file does nothing until the next restart, and it can be removed again
/// before then. What needs the second look is `set_variable`, which takes
/// effect at once. The one thing that cannot be allowed is persisting a value
/// the running server would refuse - that line would fail at startup and, per
/// `glpi::init_file`, silently drop every line below it - so it goes
/// through the same `variable_literal` gate the write does.
pub(super) async fn persist_variable(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    body: Option<Json<VariableWrite>>,
) -> axum::response::Response {
    if !state.variable_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "System variables are read-only in this backend. Start it with \
                          GLPI_INV_VARIABLE_WRITES=1 to allow changes.",
            })),
        )
            .into_response();
    }
    let Some(init) = state.init.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No startup file is configured, so there is nowhere to keep this. \
                          Set GLPI_INV_INIT_FILE, and point MariaDB's init-file at the same \
                          path - it cannot be under /home, which the mysql unit cannot see.",
            })),
        )
            .into_response();
    };

    let Some(Json(body)) = body else {
        return match init.remove(&name) {
            Ok(()) => {
                tracing::info!("no longer persisting {name}");
                Json(serde_json::json!({ "name": name, "persisted": null })).into_response()
            }
            Err(e) => bad_request(e),
        };
    };

    let Some(db) = state.db.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No database connection is configured, so nothing can be checked \
                          against the server.",
            })),
        )
            .into_response();
    };

    match db.variable_literal(&name, &body.value).await {
        Ok((canonical, literal)) => match init.upsert(&canonical, &literal) {
            Ok(()) => {
                tracing::info!("persisting {canonical} = {:?}", body.value);
                Json(serde_json::json!({
                    "name": canonical,
                    "persisted": body.value,
                }))
                .into_response()
            }
            Err(e) => bad_request(e),
        },
        Err(e) => bad_request(e),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct VariableWrite {
    // pub(super): the PHP and nginx setters in tuning.rs read it too.
    pub(super) value: String,
    /// Absent means no. Only consulted for a name `glpi::hazard` knows; for
    /// every other variable the first request is the only one.
    #[serde(default)]
    confirm: bool,
}

/// What a write did, in the server's terms rather than the page's.
#[derive(Serialize)]
pub(super) struct InnodbChange {
    name: String,
    /// What was asked for.
    requested: String,
    /// What the server reports now. Not the same thing: a numeric value is
    /// rounded to the setting's block size, and a buffer pool resize is
    /// asynchronous, so this can lag or differ.
    value: String,
}

/// How long GLPI takes to answer, measured now.
///
/// Measured per request rather than cached: the page exists to be reloaded
/// after a change, and a cached figure would answer the question the reader
/// asked five minutes ago. It costs ten small HTTP requests to GLPI, which
/// is why nothing else on this dashboard calls it.
pub(super) async fn perf(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        crate::glpi::perf::measure(&state.glpi_url, state.db.as_ref()).await?,
    ))
}

pub(super) async fn innodb(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(db) = state.db.as_ref() else {
        return Ok(Json(InnodbReport {
            configured: false,
            writes_enabled: false,
            persist_path: None,
            groups: Vec::new(),
        }));
    };

    // What the startup file asks for, folded into the rows it is about, so
    // the panel can put "this is what a restart will give you" beside "this
    // is what the server has". An unreadable file is reported as nothing
    // persisted rather than failing the whole panel: the settings are still
    // worth seeing, and the mismatch column is where the problem shows.
    let persisted = state
        .init
        .as_ref()
        .map(|f| f.read().unwrap_or_default())
        .unwrap_or_default();

    let mut groups = db.innodb_variables().await?;
    for group in &mut groups {
        for v in &mut group.variables {
            v.persisted = persisted.get(&v.name).cloned();
        }
    }

    Ok(Json(InnodbReport {
        configured: true,
        writes_enabled: state.innodb_writes_allowed(),
        persist_path: state.init.as_ref().map(|f| f.path().display().to_string()),
        groups,
    }))
}

/// Keep one InnoDB setting across restarts, or stop keeping it.
///
/// Writes the file MariaDB replays at startup. Gated exactly as the live
/// write is - this is the same change, made to apply again unattended - and
/// validated through the same path, because a value nobody is watching when
/// it runs is the last place to accept one the server might refuse.
pub(super) async fn persist_innodb(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    body: Option<Json<InnodbWrite>>,
) -> axum::response::Response {
    if !state.innodb_writes_allowed() {
        return refused_write();
    }
    let Some(init) = state.init.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No startup file is configured, so there is nowhere to keep this.                           Set GLPI_INV_INNODB_INIT_FILE, and point MariaDB's init-file at                           the same path."
            })),
        )
            .into_response();
    };

    // No body means stop persisting it. The setting keeps whatever it is
    // set to now - dropping the line is about the next restart, not this
    // one, and silently reverting a running server would be a second change
    // nobody asked for.
    let Some(Json(body)) = body else {
        return match init.remove(&name) {
            Ok(()) => {
                tracing::info!("no longer persisting {name}");
                Json(serde_json::json!({ "name": name, "persisted": null })).into_response()
            }
            Err(e) => bad_request(e),
        };
    };

    let Some(db) = state.db.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No database connection is configured, so nothing can be checked                           against the server."
            })),
        )
            .into_response();
    };

    match db.innodb_literal(&name, &body.value).await {
        Ok((canonical, literal)) => match init.upsert(&canonical, &literal) {
            Ok(()) => {
                tracing::info!("persisting {canonical} = {:?}", body.value);
                Json(serde_json::json!({
                    "name": canonical,
                    "persisted": body.value,
                }))
                .into_response()
            }
            Err(e) => bad_request(e),
        },
        Err(e) => bad_request(e),
    }
}

/// Which restart, and whether to only show what would happen.
#[derive(serde::Deserialize)]
pub(super) struct RestartRequest {
    /// "plain" or "settings". Anything else is the script's to reject - it
    /// prints its own usage and exits 2 - so this process does not keep a
    /// second list of valid modes that could disagree with the first.
    mode: String,
    #[serde(default)]
    settings: Vec<String>,
    /// True runs it with DRY_RUN=1: the script prints the commands and runs
    /// nothing. The links use this for the preview shown before confirming.
    #[serde(default)]
    preview: bool,
}

/// Restart GLPI's database, or restart it carrying a non-default InnoDB
/// setting.
///
/// THIS PROCESS DECIDES ALMOST NOTHING. It checks its flag, then runs
/// scripts/db-restart.sh and returns what the script said, verbatim and with
/// the script's own exit code. Everything that varies - the operating system,
/// the unit name, whether the config file is writable, which settings are
/// refused outright - is in the script, where it can be read and run by hand
/// by whoever is about to let it restart their database.
///
/// The escalation is the script's too, and it is polkit rather than a sudo
/// rule: a human consents to this specific restart, at the moment it happens.
/// The flag here is a separate question - whether an install offers the
/// control at all.
#[derive(Debug, serde::Deserialize)]
pub(super) struct CopyTestRequest {
    #[serde(default)]
    preview: bool,
}

/// Replace the TEST MariaDB's contents with a fresh copy of the main one.
///
/// Like db_restart: checks its flag, runs scripts/db-copy-test.sh, and
/// returns what the script said with its own exit code. A preview runs with
/// DRY_RUN and is allowed with the flag off, so the button can always say
/// what it would do. 409 when a copy is already running - see db_copy.
pub(super) async fn db_copy_test(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CopyTestRequest>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::Systemd) {
        return u.into_response();
    }
    if !state.test_db_copy && !req.preview {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Copying to the test database is disabled in this backend. Add \
                          GLPI_INV_TEST_DB_COPY=1 to ~/.config/glpi-inv/env and restart \
                          glpi-inv.service to allow it. Previews work without it."
            })),
        )
            .into_response();
    }

    match crate::db_copy::run(req.preview).await {
        Ok(run) => {
            if !run.preview {
                tracing::warn!("db-copy-test.sh exited {}", run.code);
            }
            Json(run).into_response()
        }
        Err(e) => {
            let status = if e.starts_with("A copy is already running") {
                StatusCode::CONFLICT
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (status, Json(serde_json::json!({ "error": e }))).into_response()
        }
    }
}

/// Open HeidiSQL on the TEST database: its saved session named "testdb".
///
/// The session - a copy of the everyday one with port 3307 - lives in
/// HeidiSQL's own settings, so this never sees or passes a password. Passing
/// one as -p would put it in argv, readable by every local user through ps.
///
/// FIXED COMMAND, NOTHING FROM THE REQUEST. The body is ignored, so this
/// endpoint can only ever start this one program with this one argument.
///
/// Launched through `systemd-run --user` rather than as a child of this
/// process: glpi-inv.service is restarted by every deploy, and with the
/// default KillMode a child would be killed with it - closing the reader's
/// HeidiSQL window mid-edit. A transient unit of its own outlives us.
///
/// Not a write, so no GLPI_INV_* flag: it starts a desktop client and changes
/// no data. What the client then does is the reader's own business, on the
/// test server.
pub(super) async fn heidi_testdb(State(state): State<Arc<AppState>>) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::SystemdUser) {
        return u.into_response();
    }
    let Some(home) = std::env::var_os("HOME") else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "HOME is not set, so HeidiSQL cannot be found" })),
        )
            .into_response();
    };
    // The wrapper, not the store binary: on NixOS HeidiSQL only finds its
    // client library inside the wrapper's sandbox (heidisql-nixos-ldconfig).
    let heidi = std::path::Path::new(&home).join(".local/bin/heidisql");
    if !heidi.exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": format!("HeidiSQL was not found at {}", heidi.display())
            })),
        )
            .into_response();
    }

    let out = tokio::process::Command::new("systemd-run")
        .args(["--user", "--collect", "--quiet", "--"])
        .arg(&heidi)
        .arg("--description=testdb")
        .output()
        .await;
    match out {
        Ok(o) if o.status.success() => Json(serde_json::json!({
            "launched": true,
            "message": "HeidiSQL is opening the testdb session (127.0.0.1:3307)."
        }))
        .into_response(),
        Ok(o) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!(
                    "systemd-run exited {}: {}",
                    o.status,
                    String::from_utf8_lossy(&o.stderr).trim()
                )
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("could not run systemd-run: {e}") })),
        )
            .into_response(),
    }
}

pub(super) async fn db_restart(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RestartRequest>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::Systemd) {
        return u.into_response();
    }
    // A preview runs nothing, so it is allowed to describe what the control
    // would do even where the control is off: a reader deserves to see why a
    // disabled link exists. The script's settings mode on NixOS is pure
    // instructions anyway, which is the case this matters for.
    if !state.db_restart && !req.preview {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Restarting the database is disabled in this backend. Start it \
                          with GLPI_INV_DB_RESTART=1 to allow it - and note that a restart \
                          takes every in-flight inventory import with it."
            })),
        )
            .into_response();
    }

    match crate::db_restart::run(&req.mode, &req.settings, req.preview).await {
        Ok(run) => {
            if !run.preview {
                tracing::warn!(
                    "db-restart.sh {} {:?} exited {}",
                    req.mode,
                    req.settings,
                    run.code
                );
            }
            Json(run).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub(super) fn refused_write() -> axum::response::Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "Engine settings are read-only in this backend. Start it with \
                      GLPI_INV_INNODB_WRITES=1 for these settings alone, or \
                      GLPI_INV_VARIABLE_WRITES=1, which already covers them."
        })),
    )
        .into_response()
}

pub(super) fn bad_request(e: anyhow::Error) -> axum::response::Response {
    let msg = format!("{e:#}");
    tracing::warn!("refused: {msg}");
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": msg })),
    )
        .into_response()
}

/// Change one InnoDB setting on the running server.
///
/// The only request this backend makes that is not a read. Three refusals
/// before it reaches SQL, in this order: writes must be enabled, a database
/// must be configured, and the setting must be one the server reports as
/// writable - the last two are decided in glpi::refused, against the server,
/// not against anything the page sent.
///
/// A rejected value answers 400 with the reason in `error`, not 502: the
/// request was understood and refused, and the panel prints that sentence
/// beside the row. 502 stays what it has always been here - the upstream
/// could not be reached or failed.
pub(super) async fn set_innodb(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(body): Json<InnodbWrite>,
) -> axum::response::Response {
    if !state.innodb_writes_allowed() {
        return refused_write();
    }
    let Some(db) = state.db.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No database connection is configured, so there is no server to set."
            })),
        )
            .into_response();
    };

    match db.set_innodb_setting(&name, &body.value).await {
        Ok(value) => {
            tracing::info!("SET GLOBAL {name} = {:?}, now {value:?}", body.value);
            Json(InnodbChange {
                name,
                requested: body.value,
                value,
            })
            .into_response()
        }
        Err(e) => bad_request(e),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct InnodbWrite {
    value: String,
}

/// The database the map is read from. Unlike the Refused page this one has
/// nothing to fall back to without it, so a missing GLPI_DB_URL is an error
/// that names the setting rather than an empty map.
pub(super) fn schema_db(state: &AppState) -> Result<&Db, ApiError> {
    state.db.as_ref().ok_or_else(|| {
        ApiError(anyhow::anyhow!(
            "GLPI_DB_URL is not set, so there is no database to map"
        ))
    })
}

pub(super) async fn schema_map(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let m = crate::glpi::schema_map::get(schema_db(&state)?).await?;
    Ok(Json(m.as_ref().clone()))
}

pub(super) async fn schema_map_summary(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let m = crate::glpi::schema_map::get(schema_db(&state)?).await?;
    Ok(Json(m.summary()))
}

/// Rebuilds the map from the current database and GLPI source. Writes
/// nothing - the result lives in this process's memory - so no flag.
pub(super) async fn schema_map_regenerate(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let m = crate::glpi::schema_map::regenerate(schema_db(&state)?).await?;
    Ok(Json(m.summary()))
}

pub(super) async fn schema_map_view() -> impl IntoResponse {
    axum::response::Html(include_str!("../glpi/schema_map.html"))
}

// ----------------------------------------------------------- report builder
