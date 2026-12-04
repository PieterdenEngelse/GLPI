//! HTTP handlers for logs - split out of api/mod.rs on 2026-12-04.
use super::*;

#[derive(Serialize)]
pub(super) struct LogListResponse {
    configured: bool,
    /// Every *.log GLPI's directory actually holds. Empty with `error` set
    /// when the directory cannot be listed - distinct from an empty
    /// directory, which is a real and different answer.
    entries: Vec<crate::logs::Entry>,
    error: Option<String>,
}

/// What logs exist, rather than what this app guessed would exist.
///
/// Listing is deliberately separate from reading: the names and sizes of
/// every log are cheap and harmless, while the contents are served for two
/// files only. GLPI's own viewer works the same way round - `LogParser`
/// scandirs the directory, then shows one file on request.
pub(super) async fn log_list(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(dir) = state.logs.as_ref() else {
        return Ok(Json(LogListResponse {
            configured: false,
            entries: Vec::new(),
            error: None,
        }));
    };

    Ok(Json(match dir.list() {
        Ok(entries) => LogListResponse {
            configured: true,
            entries,
            error: None,
        },
        Err(e) => LogListResponse {
            configured: true,
            entries: Vec::new(),
            error: Some(e),
        },
    }))
}

#[derive(Serialize)]
pub(super) struct LogResponse {
    /// False when GLPI_INV_LOG_DIR is unset. The UI distinguishes this from
    /// a configured-but-unreadable directory, which is a different fix.
    configured: bool,
    #[serde(flatten)]
    tail: Option<crate::logs::Tail>,
    /// The names this endpoint will serve, so the UI need not hardcode them.
    allowed: Vec<&'static str>,
}

/// The tail of one of GLPI's own log files.
///
/// `file` is matched against an allowlist inside logs::LogDir, not joined
/// onto the directory and hoped for - a path parameter that reaches the
/// filesystem is how a diagnostic view becomes an arbitrary file read.
pub(super) async fn log_tail(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(file): axum::extract::Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let allowed = crate::logs::ALLOWED.to_vec();

    let Some(dir) = state.logs.as_ref() else {
        return Ok(Json(LogResponse {
            configured: false,
            tail: None,
            allowed,
        }));
    };

    Ok(Json(LogResponse {
        configured: true,
        tail: Some(dir.tail(&file)),
        allowed,
    }))
}
