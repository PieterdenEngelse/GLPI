//! HTTP handlers for this app's own systemd unit: the home page's status,
//! restart and journal links. The commands themselves are in crate::service.
use super::*;

pub(super) async fn service_status(State(state): State<Arc<AppState>>) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::SystemdUser) {
        return u.into_response();
    }
    match crate::service::status(state.service_restart).await {
        Ok(s) => Json(s).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

/// A write path - it stops this process - so it has its own flag, off by
/// default. 202: the restart is queued for a second from now, after this
/// reply has gone out.
pub(super) async fn service_restart(
    State(state): State<Arc<AppState>>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::SystemdUser) {
        return u.into_response();
    }
    if !state.service_restart {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Restarting glpi-inv is disabled in this backend. Start it with \
                          GLPI_INV_SERVICE_RESTART=1 in ~/.config/glpi-inv/env to allow it."
            })),
        )
            .into_response();
    }
    let command = crate::service::schedule_restart();
    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "command": command })),
    )
        .into_response()
}

#[derive(serde::Deserialize)]
pub(super) struct JournalQuery {
    after: Option<String>,
}

pub(super) async fn service_journal(
    State(state): State<Arc<AppState>>,
    Query(q): Query<JournalQuery>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::SystemdUser) {
        return u.into_response();
    }
    match crate::service::journal(q.after.as_deref()).await {
        Ok(j) => Json(j).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}
