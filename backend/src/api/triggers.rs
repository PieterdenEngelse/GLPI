//! /api/triggers - the Trigger maker. See glpi/triggers.rs for what a trigger
//! is and docs/claude/writes.md for the two flags.
//!
//! GET  /api/triggers/catalog   itemtypes with fields, what can happen, the actions
//! GET  /api/triggers           every trigger
//! POST /api/triggers           a new one              GLPI_INV_TRIGGER_WRITES
//! PATCH  /api/triggers/{id}    {is_active}            GLPI_INV_TRIGGER_WRITES
//! DELETE /api/triggers/{id}    it and its log         GLPI_INV_TRIGGER_WRITES
//! GET  /api/triggers/log       the newest runs
//! POST /api/triggers/{id}/test the plugin's test page GLPI_INV_TRIGGER_TESTS
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};

use super::reports::{db_error, no_db};
use super::AppState;
use crate::glpi::triggers::{Trigger, ACTIONS, EVENTS, OPS};

fn forbidden(flag: &str, what: &str) -> axum::response::Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": format!("{what} is off in this backend. Start it with {flag}=1 to allow it."),
        })),
    )
        .into_response()
}

fn conflict(e: &anyhow::Error) -> axum::response::Response {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({ "error": format!("{e:#}") })),
    )
        .into_response()
}

pub(super) async fn catalog(State(state): State<Arc<AppState>>) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    match db.trigger_catalog().await {
        Ok(c) => Json(serde_json::json!({
            "plugin_ready": c.plugin_ready,
            "itemtypes": c.itemtypes,
            "events": EVENTS,
            "ops": OPS,
            "actions": ACTIONS,
            "writes_enabled": state.trigger_writes,
            "tests_enabled": state.trigger_tests,
        }))
        .into_response(),
        Err(e) => db_error(&e),
    }
}

pub(super) async fn list(State(state): State<Arc<AppState>>) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    match db.triggers().await {
        Ok(t) => Json(t).into_response(),
        Err(e) => db_error(&e),
    }
}

pub(super) async fn create(
    State(state): State<Arc<AppState>>,
    Json(t): Json<Trigger>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    if !state.trigger_writes {
        return forbidden("GLPI_INV_TRIGGER_WRITES", "Saving triggers");
    }
    match db.create_trigger(&t).await {
        Ok(id) => {
            tracing::info!(
                "trigger {id} created: {} {} {} -> {}",
                t.itemtype,
                t.field,
                t.condition_op,
                t.action_type
            );
            Json(serde_json::json!({ "id": id })).into_response()
        }
        Err(e) => conflict(&e),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct Switch {
    is_active: bool,
}

pub(super) async fn switch(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(s): Json<Switch>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    if !state.trigger_writes {
        return forbidden("GLPI_INV_TRIGGER_WRITES", "Switching triggers");
    }
    match db.set_trigger_active(id, s.is_active).await {
        Ok(()) => Json(serde_json::json!({ "id": id, "is_active": s.is_active })).into_response(),
        Err(e) => conflict(&e),
    }
}

pub(super) async fn delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    if !state.trigger_writes {
        return forbidden("GLPI_INV_TRIGGER_WRITES", "Deleting triggers");
    }
    match db.delete_trigger(id).await {
        Ok(()) => Json(serde_json::json!({ "deleted": id })).into_response(),
        Err(e) => conflict(&e),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct LogQuery {
    limit: Option<u32>,
}

pub(super) async fn log(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LogQuery>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    match db.trigger_log(q.limit.unwrap_or(100)).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(&e),
    }
}

/// Runs the swcat plugin's test page for one trigger and passes its steps on.
/// GLPI unreachable answers 502 with the reason, never an empty result.
pub(super) async fn test(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    if !state.trigger_tests {
        return forbidden("GLPI_INV_TRIGGER_TESTS", "Testing triggers");
    }
    let token = match db.trigger_test_token().await {
        Ok(t) => t,
        Err(e) => return conflict(&e),
    };
    let answer = state
        .glpi
        .plugin_page(
            "swcat",
            &format!("front/trigger_test.php?id={id}&token={token}"),
        )
        .await;
    let parsed = match &answer {
        Ok((status, body)) => serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .filter(|v| v.get("steps").is_some())
            .map(|v| (*status, v)),
        Err(_) => None,
    };
    match (answer, parsed) {
        // The page answered with its steps - also on a refused token (403).
        (_, Some((_, v))) => Json(v).into_response(),
        (Ok((status, body)), None) => {
            let _ = db.clear_trigger_test_token().await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({
                    "error": format!(
                        "GLPI answered {status} instead of the test page - is the swcat plugin's new code                          installed (on NixOS: after the rebuild)? {}",
                        body.chars().take(200).collect::<String>()
                    ),
                })),
            )
                .into_response()
        }
        (Err(e), None) => {
            let _ = db.clear_trigger_test_token().await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": format!("{e:#}") })),
            )
                .into_response()
        }
    }
}
