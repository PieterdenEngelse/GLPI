//! This backend's own HTTP surface, consumed by the Dioxus frontend.
//!
//! Loopback only by default. It holds GLPI OAuth credentials, so exposing it
//! to a network would hand anyone who can reach it the ability to read GLPI
//! through this process.
use std::sync::Arc;

use axum::{
    extract::{MatchedPath, Path, Query, Request, State},
    http::{
        header::{CACHE_CONTROL, CONTENT_TYPE},
        HeaderValue, StatusCode,
    },
    middleware::{self, Next},
    response::IntoResponse,
    routing::{any, delete, get, post, put},
    Json, Router,
};
use serde::Serialize;

pub mod timing;

// Handlers, one file per page area. Split out of this file on 2026-12-04;
// the router, AppState and the shared helpers stay here.
mod agents;
mod db;
mod history;
mod inv;
mod logs;
mod reports;
mod rights;
mod rules;
mod service;
mod tuning;

use agents::*;
use db::*;
use history::*;
use inv::*;
use logs::*;
use reports::*;
use rights::*;
use rules::*;
use service::*;
use tuning::*;

use crate::glpi::{
    agents::Agent, computers::Computer, entities::Entity, groups::Group, legacy::Legacy, posture,
    refused, refused::Db, rights::RightsReport, session::SessionInfo, Client,
};

pub struct AppState {
    /// The Nix file the nginx page writes, when one is configured. Absent
    /// means the page shows its settings and explains that nothing can be
    /// changed until the one-time setup is done.
    pub nginx_tuning: Option<crate::glpi::nginx_tuning::TuningFile>,
    pub nginx_writes: bool,

    /// The Nix file the logout tile writes, when one is configured. Absent
    /// means the tile shows the settings and explains the one-time setup
    /// rather than offering a control with nowhere to write.
    pub php_tuning: Option<crate::glpi::logout::TuningFile>,
    pub php_writes: bool,
    /// GLPI_INV_PHP_INI_WRITES: the PHP page's settings, same file.
    pub php_ini_writes: bool,
    /// GLPI_INV_FPM_WRITES: the Pools tile's pool overrides, same file.
    pub fpm_writes: bool,

    /// How long this process took to answer each of its own routes. Written
    /// by the middleware below on every /api request, read by one endpoint.
    pub timings: timing::Timings,

    /// When this process started, so the timings can say what window their
    /// request counts cover.
    pub started: std::time::Instant,

    pub glpi: Client,
    /// GLPI's base URL, echoed to the UI so info panels can link into GLPI's
    /// own screens. Not a secret - it is the address the user already types -
    /// unlike the credentials beside it, which never leave this process.
    pub glpi_url: String,

    /// What this dashboard binds to, reported by the posture page. Loopback
    /// is the default and anything wider is a deliberate choice worth seeing.
    pub bind: String,

    /// The legacy v1 client, used only for what v2.3 does not expose: who may
    /// use which profile, on which entity, recursively or not. See
    /// glpi::legacy for why a second API is tolerated here.
    pub legacy: Legacy,

    /// Direct database access, when configured. None is the normal case and
    /// the app is fully functional without it - only the Refused page needs
    /// it, because that data is in neither API.
    pub db: Option<Db>,
    /// Where the dx-built web bundle lives, if it is being served.
    pub static_dir: Option<std::path::PathBuf>,
    /// Hours without contact before an agent is called stale. 26 rather than
    /// 24: the agent timer runs daily with a RandomizedDelaySec, so a strict
    /// 24 would flag healthy machines whose run drifted by minutes.
    pub stale_after_hours: i64,

    /// Reader for two of GLPI's log files, when configured. None is the
    /// normal case: the Logs page then reports that it has no route to them
    /// rather than rendering empty panes, because an empty log and an
    /// unreadable one mean opposite things.
    pub logs: Option<crate::logs::LogDir>,

    /// Whether SET GLOBAL on an InnoDB setting is permitted. See
    /// config::Config::innodb_writes - off by default, and checked in the
    /// handler rather than only in the UI.
    pub innodb_writes: bool,

    /// Whether SET GLOBAL on ANY dynamic variable is permitted. See
    /// config::Config::variable_writes - a separate and much wider flag than
    /// innodb_writes, off by default, and checked in the handler.
    pub variable_writes: bool,

    /// Whether the restart links may run scripts/db-restart.sh. A separate
    /// flag from innodb_writes, and a bigger one: see config::Config.
    /// config::Config::report_writes. Narrow by design: rows in the swcat
    /// plugin's own table, which GLPI neither logs nor derives state from.
    pub report_writes: bool,

    /// config::Config::sql_report_writes.
    pub sql_report_writes: bool,

    /// config::Config::rule_runner_writes, stale_agent_state, stale_agent_days.
    pub rule_runner_writes: bool,
    /// config::Config::swcat_settings_writes.
    pub swcat_settings_writes: bool,
    pub stale_agent_state: Option<i64>,
    pub stale_agent_days: i64,

    pub db_restart: bool,

    /// config::Config::test_db_copy.
    pub test_db_copy: bool,

    /// config::Config::service_restart.
    pub service_restart: bool,

    /// The startup file, when one is configured. See
    /// glpi::init_file - it is what makes a change outlive a restart, and
    /// its absence is why the panel otherwise says a change does not.
    pub init: Option<crate::glpi::init_file::InitFile>,
}

impl AppState {
    /// Whether the InnoDB panel may write.
    ///
    /// EITHER flag, and that is not a widening of the narrow one. The InnoDB
    /// routes reach exactly the dynamic settings under `innodb%` - 106 on
    /// this server. `variable_writes` reaches all 484 dynamic variables,
    /// which strictly contains them: with it set, every one of those 106 is
    /// already writable through `/api/mariadb/variables/{name}`. Refusing
    /// them here therefore bought no safety at all - it only made the same
    /// variable editable on one page and read-only on another, which reads
    /// as a broken panel rather than as a permission.
    ///
    /// The reverse does NOT hold and must never be added: `innodb_writes`
    /// says nothing about the other 378 and is not consent for them.
    pub fn innodb_writes_allowed(&self) -> bool {
        self.innodb_writes || self.variable_writes
    }
}

pub fn router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/api/health", get(health))
        // This app's own unit: the home page's status, restart and journal.
        .route("/api/service/status", get(service_status))
        .route("/api/service/restart", post(service_restart))
        .route("/api/service/journal", get(service_journal))
        .route("/api/agents", get(agents))
        .route("/api/entities", get(entities))
        .route("/api/groups", get(groups))
        .route("/api/dropdowns", get(dropdowns))
        .route("/api/computers", get(computers))
        .route("/api/session", get(session))
        .route("/api/authorizations", get(authorizations))
        .route("/api/posture", get(security_posture))
        .route("/api/refused", get(refused))
        .route("/api/perf", get(perf))
        .route("/api/mariadb", get(mariadb))
        .route("/api/mariadb/innodb", get(innodb))
        .route("/api/mariadb/plugins", get(mariadb_plugins))
        .route("/api/mariadb/attributes", get(mariadb_attributes))
        .route("/api/mariadb/slow-log", get(slow_log))
        .route("/api/mariadb/slow-log/entries", get(slow_log_entries))
        .route("/api/mariadb/history", get(status_history))
        .route("/api/php/history", get(php_history))
        .route("/api/php/pools", get(php_pools))
        .route("/api/php/pools/{name}", post(set_fpm_setting))
        .route("/api/php/ini", get(php_ini_settings))
        .route("/api/php/ini/{name}", post(set_php_ini_setting))
        .route("/api/nginx", get(nginx))
        .route("/api/nginx/proxy", get(nginx_proxy))
        .route("/api/nginx/tuning", get(nginx_tuning))
        .route("/api/nginx/tuning/{name}", post(set_nginx_tuning))
        .route("/api/reports", get(report_defs).post(create_report_def))
        .route(
            "/api/reports/{id}",
            delete(delete_report_def).put(update_report_def),
        )
        .route("/api/logout", get(logout_settings))
        .route("/api/logout/{name}", post(set_logout_setting))
        .route("/api/self-timing", get(self_timing))
        .route("/api/mariadb/variables", get(variables))
        .route("/api/mariadb/variables/{name}", post(set_variable))
        .route(
            "/api/mariadb/variables/{name}/persist",
            post(persist_variable),
        )
        .route("/api/mariadb/innodb/{name}", post(set_innodb))
        .route("/api/mariadb/innodb/{name}/persist", post(persist_innodb))
        // The two restart links. One route, because what differs between
        // them is a mode the script understands and this process does not
        // interpret.
        .route("/api/db/restart", post(db_restart))
        .route("/api/db/copy-test", post(db_copy_test))
        .route("/api/heidi/testdb", post(heidi_testdb))
        .route("/api/field-gaps", get(field_gaps))
        .route("/api/system-status", get(system_status))
        .route("/api/login-sessions", get(login_sessions))
        .route("/api/infocom/{itemtype}/{id}", get(infocom))
        .route("/api/rights", get(rights))
        .route("/api/rules", get(rules))
        .route("/api/rules/audit", get(rules_audit))
        .route("/api/rules/runner/stale-agent", get(stale_agent_plan))
        .route(
            "/api/rules/runner/stale-agent/apply",
            post(stale_agent_apply),
        )
        .route("/api/rules/runner/log", get(rule_runner_log))
        .route(
            "/api/rules/restore-hook",
            get(restore_hook_settings).post(set_restore_hook),
        )
        .route("/api/hardware", get(hardware))
        .route("/api/software", get(software))
        .route("/api/network", get(network))
        .route("/api/logs", get(log_list))
        .route("/api/logs/{file}", get(log_tail))
        // Under /api even for the HTML page: the dx dev server proxies /api
        // only, so a path anywhere else would be the SPA's on :8099 and this
        // page's on :3200 - one link that works in one place.
        .route("/api/sql-reports", get(sql_reports).post(create_sql_report))
        .route("/api/sql-reports/preview", post(preview_sql_report))
        .route("/api/sql-reports/build", post(build_sql_report))
        .route(
            "/api/sql-reports/{id}",
            put(update_sql_report).delete(delete_sql_report),
        )
        .route("/api/schema-map", get(schema_map))
        .route("/api/schema-map/summary", get(schema_map_summary))
        .route("/api/schema-map/regenerate", post(schema_map_regenerate))
        .route("/api/schema-map/view", get(schema_map_view))
        // Last, and the reason is a bug this cost an hour of: without it an
        // unknown /api path falls through to the SPA fallback below and comes
        // back as index.html with 200, because a path the frontend owns
        // client-side has to. The frontend then fails to parse a web page as
        // JSON and reports "error decoding response body" - which names the
        // symptom and hides the cause, since the backend was reached and
        // answered perfectly. Any method, so a mistyped POST says the same.
        //
        // matchit prefers literal and named segments over a wildcard, so
        // every route above still wins; this only catches what nothing
        // matched. /api itself is spelled separately because {*rest} needs at
        // least one segment after the slash.
        .route("/api", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found))
        // On the api router only, so serving the wasm bundle and every
        // asset beside it is not timed: those are ServeDir reading a file
        // and say nothing about what this process does.
        //
        // Applied after the routes, which is what puts it INSIDE routing -
        // MatchedPath only exists once the router has matched, and without
        // it the key would be the request URI.
        .layer(middleware::from_fn_with_state(state.clone(), record_timing))
        .with_state(state.clone());

    match &state.static_dir {
        // fallback_service, not nest("/"): the frontend is a single-page app,
        // so a path it owns client-side must still return index.html rather
        // than 404. ServeDir's own fallback does that; routing it as a nested
        // service would shadow /api instead.
        Some(dir) => api.fallback_service(
            tower::ServiceBuilder::new()
                .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
                    CACHE_CONTROL,
                    cache_control,
                ))
                .service(
                    tower_http::services::ServeDir::new(dir)
                        .fallback(tower_http::services::ServeFile::new(dir.join("index.html"))),
                ),
        ),
        // No bundle built yet: the API still works, which is what `just probe`
        // and curl use. Serving a 404 here is honest - there is nothing to
        // serve - and better than failing to start.
        None => api,
    }
}

/// Every /api path nothing else claimed.
///
/// 404 with a JSON body, so a caller that expected JSON gets JSON and a
/// caller reading the status sees the truth. The SPA fallback cannot do this
/// job: it has to answer index.html for unknown paths, because the frontend
/// owns its own routes client-side.
async fn api_not_found(uri: axum::http::Uri) -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({
            "error": format!("no such endpoint: {}", uri.path()),
        })),
    )
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    version: &'static str,
    glpi_url: String,
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        glpi_url: state.glpi_url.clone(),
    })
}

/// Errors are returned as 502 with GLPI's own message, not swallowed.
///
/// A dashboard that renders an empty list when its upstream is unreachable
/// is worse than one that says it could not look: an empty agent list and a
/// broken connection mean opposite things.
struct ApiError(anyhow::Error);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let msg = format!("{:#}", self.0);
        tracing::error!("upstream GLPI error: {msg}");
        (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": msg })),
        )
            .into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        Self(e)
    }
}

/// The rows of a GLPI collection response.
///
/// GLPI returns a bare array. Tolerate an object with a data/items key too,
/// since the HL API's envelope has changed across its own versions and
/// pinning to one shape would break on an upgrade.
fn collection(raw: &serde_json::Value) -> Vec<serde_json::Value> {
    raw.as_array()
        .cloned()
        .or_else(|| raw.get("data").and_then(|d| d.as_array()).cloned())
        .or_else(|| raw.get("items").and_then(|d| d.as_array()).cloned())
        .unwrap_or_default()
}

/// Cache policy for the web bundle.
///
/// The two halves need opposite answers, and getting it wrong is silent.
///
/// index.html is served from stable URLs - `/` and every client-side route -
/// but the filenames inside it change with every build. A cached shell
/// therefore names a *previous* build's .js, which is still sitting in the
/// same directory, so the browser loads the old application successfully.
/// Nothing errors. The new version simply "does not show up", which reads as
/// a broken deployment rather than a cached document.
///
/// Everything it names carries a content hash, so those can be cached
/// forever: a changed file is a changed URL by construction.
fn cache_control<B>(res: &axum::http::Response<B>) -> Option<HeaderValue> {
    let is_shell = res
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));

    Some(HeaderValue::from_static(if is_shell {
        "no-cache, must-revalidate"
    } else {
        "public, max-age=31536000, immutable"
    }))
}

/// Run `f` against v1 inside one session.
///
/// One session for the whole page, not one per collection: initSession is a
/// full GLPI login and the three inventory pages each read between three and
/// ten collections.
async fn with_v1<T, F, Fut>(state: &AppState, f: F) -> anyhow::Result<T>
where
    F: FnOnce(crate::glpi::legacy::Session) -> Fut,
    Fut: std::future::Future<Output = (crate::glpi::legacy::Session, anyhow::Result<T>)>,
{
    state.legacy.with_session(f).await
}
