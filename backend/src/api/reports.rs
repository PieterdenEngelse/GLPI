//! HTTP handlers for reports - split out of api/mod.rs on 2026-12-04.
use super::*;

/// Saved report definitions.
///
/// An empty list when the swcat plugin has never been installed, rather than
/// an error: "no reports defined" and "plugin absent" are different facts but
/// the builder can show both honestly, and a 500 here would make an unused
/// feature look broken.
pub(super) async fn report_defs(State(state): State<Arc<AppState>>) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };

    match db.report_defs().await {
        Ok(defs) => Json(serde_json::json!({
            "definitions": defs,
            // The UI needs this to decide whether to offer a save button at
            // all, rather than offering one that always 403s.
            "writes_enabled": state.report_writes,
        }))
        .into_response(),
        Err(e) => db_error(&e),
    }
}

pub(super) async fn create_report_def(
    State(state): State<Arc<AppState>>,
    Json(def): Json<crate::glpi::reports::NewReport>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };

    if !state.report_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Report definitions are read-only in this backend. Start it with \
                          GLPI_INV_REPORT_WRITES=1 to allow saving.",
            })),
        )
            .into_response();
    }

    match db.create_report_def(&def).await {
        // The inner Result is the definition being refused, which is the
        // caller's mistake and not a failure - 400 with the reason, so the
        // builder can put it beside the field.
        Ok(Err(invalid)) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": invalid.message() })),
        )
            .into_response(),
        Ok(Ok(id)) => {
            tracing::info!("report definition {id} created: {}", def.name);
            Json(serde_json::json!({
                "id": id,
                "note": "Saved. It appears in GLPI under Tools > Reports immediately - the \
                         plugin rebuilds that menu from this table on every request.",
            }))
            .into_response()
        }
        Err(e) => db_error(&e),
    }
}

pub(super) async fn update_report_def(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(def): Json<crate::glpi::reports::NewReport>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };

    // The same flag as create and delete, deliberately: an edit writes
    // nothing those two together could not (docs/claude/writes.md).
    if !state.report_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Report definitions are read-only in this backend. Start it with \
                          GLPI_INV_REPORT_WRITES=1 to allow editing.",
            })),
        )
            .into_response();
    }

    match db.update_report_def(id, &def).await {
        Ok(Err(invalid)) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": invalid.message() })),
        )
            .into_response(),
        Ok(Ok(true)) => {
            tracing::info!("report definition {id} updated: {}", def.name);
            Json(serde_json::json!({ "updated": id })).into_response()
        }
        Ok(Ok(false)) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "No such report definition." })),
        )
            .into_response(),
        Err(e) => db_error(&e),
    }
}

pub(super) async fn delete_report_def(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };

    if !state.report_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Report definitions are read-only in this backend. Start it with \
                          GLPI_INV_REPORT_WRITES=1 to allow deleting.",
            })),
        )
            .into_response();
    }

    match db.delete_report_def(id).await {
        Ok(true) => {
            tracing::info!("report definition {id} deleted");
            Json(serde_json::json!({ "deleted": id })).into_response()
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "No such report definition." })),
        )
            .into_response(),
        Err(e) => db_error(&e),
    }
}

// ------------------------------------------------------------- SQL reports

pub(super) async fn sql_reports(State(state): State<Arc<AppState>>) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    let present = match db.sql_reports_table_exists().await {
        Ok(p) => p,
        Err(e) => return db_error(&e),
    };
    let reports = if present {
        match db.sql_reports().await {
            Ok(r) => r,
            Err(e) => return db_error(&e),
        }
    } else {
        Vec::new()
    };
    Json(serde_json::json!({
        "reports": reports,
        // False until the updated swcat plugin has run once in GLPI: it
        // creates the table. The UI says that rather than showing an empty
        // list, which would read as "no reports yet".
        "table_present": present,
        "writes_enabled": state.sql_report_writes,
        "preview_rows": crate::glpi::sql_reports::PREVIEW_ROWS,
    }))
    .into_response()
}

#[derive(serde::Deserialize)]
pub(super) struct PreviewBody {
    query: String,
}

/// Runs a query read-only and returns at most PREVIEW_ROWS rows. Writes
/// nothing, so no flag - but it is held to exactly the rules the plugin
/// applies, because it runs as this app's own (all-privileges) account.
pub(super) async fn preview_sql_report(
    State(state): State<Arc<AppState>>,
    Json(body): Json<PreviewBody>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    match db.sql_preview(&body.query).await {
        Ok(Ok(p)) => Json(p).into_response(),
        Ok(Err(why)) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": why })),
        )
            .into_response(),
        Err(e) => db_error(&e),
    }
}

/// The graphical builder: a spec in, one SELECT out, checked against the
/// live catalogue (glpi::sql_builder). Writes nothing, so no flag; the SQL it
/// returns still goes through the same check and read-only preview.
pub(super) async fn build_sql_report(
    State(state): State<Arc<AppState>>,
    Json(spec): Json<crate::glpi::sql_builder::Spec>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    let map = match crate::glpi::schema_map::get(db).await {
        Ok(m) => m,
        Err(e) => return db_error(&e),
    };
    match crate::glpi::sql_builder::build(&map, &spec) {
        Ok(sql) => match crate::glpi::sql_reports::check(&sql) {
            None => Json(serde_json::json!({ "sql": sql })).into_response(),
            // Only a value can trip this - "into" typed in a condition, say.
            Some(why) => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("The generated query would be refused: {why} Check the condition values.") })),
            )
                .into_response(),
        },
        Err(why) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": why }))).into_response(),
    }
}

pub(super) fn sql_writes_refused(what: &str) -> axum::response::Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": format!(
                "SQL reports are read-only in this backend. Start it with \
                 GLPI_INV_SQL_REPORT_WRITES=1 to allow {what}."
            ),
        })),
    )
        .into_response()
}

pub(super) async fn save_sql(
    state: &AppState,
    id: Option<i64>,
    body: &crate::glpi::sql_reports::NewSqlReport,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    if !state.sql_report_writes {
        return sql_writes_refused("saving");
    }
    match db.sql_reports_table_exists().await {
        Ok(true) => {}
        Ok(false) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "The swcat plugin has not created its SQL reports table yet: deploy \
                              the updated plugin and open any GLPI page once.",
                })),
            )
                .into_response()
        }
        Err(e) => return db_error(&e),
    }
    match db.save_sql_report(id, body).await {
        Ok(Ok(id)) => {
            tracing::info!("SQL report {id} saved: {}", body.name);
            Json(serde_json::json!({ "id": id })).into_response()
        }
        Ok(Err(why)) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": why })),
        )
            .into_response(),
        Err(e) => db_error(&e),
    }
}

pub(super) async fn create_sql_report(
    State(state): State<Arc<AppState>>,
    Json(body): Json<crate::glpi::sql_reports::NewSqlReport>,
) -> axum::response::Response {
    save_sql(&state, None, &body).await
}

pub(super) async fn update_sql_report(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(body): Json<crate::glpi::sql_reports::NewSqlReport>,
) -> axum::response::Response {
    save_sql(&state, Some(id), &body).await
}

pub(super) async fn delete_sql_report(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    if !state.sql_report_writes {
        return sql_writes_refused("deleting");
    }
    match db.delete_sql_report(id).await {
        Ok(true) => {
            tracing::info!("SQL report {id} deleted");
            Json(serde_json::json!({ "deleted": id })).into_response()
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "No such SQL report." })),
        )
            .into_response(),
        Err(e) => db_error(&e),
    }
}

/// The same answer every report endpoint gives when GLPI_DB_URL is unset.
pub(super) fn no_db() -> axum::response::Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({
            "error": "No database connection is configured, so report definitions cannot be \
                      read. Set GLPI_DB_URL.",
        })),
    )
        .into_response()
}

pub(super) fn db_error(e: &anyhow::Error) -> axum::response::Response {
    (
        StatusCode::BAD_GATEWAY,
        Json(serde_json::json!({ "error": format!("{e:#}") })),
    )
        .into_response()
}
