//! HTTP handlers for history - split out of api/mod.rs on 2026-12-04.
use super::*;

/// GLPI's own response times over a window, for the PHP history page.
///
/// Answers in `StatusHistory`, the same shape as the MariaDB history, on
/// purpose: one set of chart components draws both, so the two pages cannot
/// drift apart in how they render a series.
///
/// `sampling` is false when the table is absent or the sampler never ran,
/// which is a different answer from a window with no samples in it. Unlike
/// the MariaDB history, that case is reachable by configuration:
/// GLPI_INV_PHP_SAMPLE_SECONDS=0 turns this off deliberately.
pub(super) async fn php_history(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HistoryQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let (window, hours) = history_window(q.window.as_deref());

    let Some(db) = state.db.as_ref() else {
        return Ok(Json(StatusHistoryReport {
            sampler_enabled: state.sampler,
            configured: false,
            sampling: false,
            window: window.to_string(),
            kept_days: crate::glpi::sampler::KEEP_DAYS,
            history: None,
        }));
    };
    // Sampler off: the tables may still hold old samples, but showing them
    // under a live heading would claim recording that is not happening.
    if !state.sampler {
        return Ok(Json(StatusHistoryReport {
            sampler_enabled: false,
            configured: true,
            window: window.to_string(),
            kept_days: crate::glpi::sampler::KEEP_DAYS,
            sampling: false,
            history: None,
        }));
    }

    let history = match db.php_history(hours, HISTORY_BUCKETS).await {
        Ok(h) => h,
        Err(_) => {
            return Ok(Json(StatusHistoryReport {
                sampler_enabled: state.sampler,
                configured: true,
                sampling: false,
                window: window.to_string(),
                kept_days: crate::glpi::sampler::KEEP_DAYS,
                history: None,
            }))
        }
    };

    Ok(Json(StatusHistoryReport {
        sampler_enabled: state.sampler,
        configured: true,
        // The table can exist with nothing in it - sampling switched off
        // after it had run once. An empty series list is that case, and
        // saying "sampling" there would point the reader at the data
        // instead of at the setting.
        sampling: !history.series.is_empty(),
        window: window.to_string(),
        kept_days: crate::glpi::sampler::KEEP_DAYS,
        history: Some(history),
    }))
}

/// Times one request and files it under the route that matched.
///
/// The clock starts after routing and stops when the handler's response is
/// ready, so what it measures is this process's work plus whatever the
/// handler waited on - GLPI, MariaDB - and not time on the wire.
pub(super) async fn record_timing(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> axum::response::Response {
    // Cloned before the request is consumed. A route with no MatchedPath
    // is not recorded rather than recorded under a guess: an unkeyable
    // request is rare and a wrong key is worse than a missing one.
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|m| m.as_str().to_string());

    let started = std::time::Instant::now();
    let response = next.run(req).await;

    if let Some(route) = route {
        state.timings.record(&route, started.elapsed());
    }
    response
}

#[derive(Serialize)]
pub(super) struct SelfTimingReport {
    /// Seconds this process has been up, so a count can be read as a rate
    /// and a route with one request is not mistaken for a quiet one.
    uptime_seconds: u64,
    routes: Vec<timing::RouteTiming>,
}

/// What this backend costs to answer, per route.
///
/// Measures the instrument rather than GLPI, which the rest of the perf page
/// deliberately does not - see `api::timing` for why this one is worth the
/// exception and what it does NOT justify.
pub(super) async fn self_timing(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(SelfTimingReport {
        uptime_seconds: state.started.elapsed().as_secs(),
        routes: state.timings.report(),
    })
}

/// How far back the history panel looks, and how many points it draws.
///
/// 24 hours because the question the panel answers is "and what was it
/// overnight". 60 points because the panels are small multiples a couple of
/// hundred pixels wide - more points than pixels is detail nobody can see,
/// paid for in payload.
pub(super) const HISTORY_HOURS: u32 = 24;
pub(super) const HISTORY_BUCKETS: usize = 60;

/// The windows the history page offers, by the name its links use.
///
/// Named rather than taking an hour count from the query string: a window is
/// a reading decision - how much to average into one point - and four of them
/// cover the questions anyone asks of a counter. An hours parameter would also
/// let a caller ask for a window the sampler cannot answer without the page
/// being able to say so.
///
/// Note what the longer two are against the sampler's retention: samples are
/// pruned to `sampler::KEEP_DAYS`, so month and year show everything kept
/// rather than everything named. That is why the report carries `kept_days` -
/// the page states the gap instead of drawing empty time.
pub(super) const HISTORY_WINDOWS: [(&str, u32); 4] = [
    ("day", HISTORY_HOURS),
    ("week", 24 * 7),
    ("month", 24 * 30),
    ("year", 24 * 365),
];

/// What the caller asked for, before it is matched against what exists.
#[derive(serde::Deserialize)]
pub(super) struct HistoryQuery {
    window: Option<String>,
}

/// The window's name and hours, falling back to the day rather than failing.
///
/// An unknown name is a link this app does not have - a typed URL, or an old
/// bookmark - and answering it with the default is better than a 400 the page
/// would render as a broken history.
pub(super) fn history_window(asked: Option<&str>) -> (&'static str, u32) {
    let asked = asked.unwrap_or("").trim().to_ascii_lowercase();
    HISTORY_WINDOWS
        .iter()
        .find(|(name, _)| *name == asked)
        .copied()
        .unwrap_or(HISTORY_WINDOWS[0])
}

#[derive(Serialize)]
pub(super) struct StatusHistoryReport {
    /// False when GLPI_DB_URL is unset.
    configured: bool,
    /// The window actually served, by name. Echoed because the request may
    /// have asked for one this build does not have, and the page draws the
    /// link set from this rather than from what it sent.
    window: String,
    /// How long the sampler keeps a sample. The page needs it to say why a
    /// year-long window holds two weeks of data, which is a fact about the
    /// sampler rather than about the server being quiet.
    kept_days: u32,
    /// False when the sampler has never run - no schema, no event, or the
    /// event scheduler off. Distinct from a window with no samples in it,
    /// which is what a server that has been down looks like.
    sampling: bool,
    /// GLPI_INV_SAMPLER. False: nothing is recorded by choice, and the page
    /// names the setting instead of suggesting anything is broken.
    sampler_enabled: bool,
    history: Option<crate::glpi::refused::StatusHistory>,
}

/// The sampled counters, as something the perf page can draw.
///
/// Reads `glpi_inv.status_samples`, which is this app's own schema and NOT
/// GLPI's - the rule that this app does not write behind GLPI is intact, and
/// a history table inside `glpi` would have broken it for a dashboard's
/// convenience.
pub(super) async fn status_history(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HistoryQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let (window, hours) = history_window(q.window.as_deref());
    let kept_days = crate::glpi::sampler::KEEP_DAYS;

    let Some(db) = state.db.as_ref() else {
        return Ok(Json(StatusHistoryReport {
            sampler_enabled: state.sampler,
            configured: false,
            window: window.to_string(),
            kept_days,
            sampling: false,
            history: None,
        }));
    };
    // Sampler off: the tables may still hold old samples, but showing them
    // under a live heading would claim recording that is not happening.
    if !state.sampler {
        return Ok(Json(StatusHistoryReport {
            sampler_enabled: false,
            configured: true,
            window: window.to_string(),
            kept_days: crate::glpi::sampler::KEEP_DAYS,
            sampling: false,
            history: None,
        }));
    }

    let history = match db.status_history(hours, HISTORY_BUCKETS).await {
        Ok(h) => h,
        // The table not existing is the un-set-up case, not a failure: the
        // page then says how to start sampling instead of showing an error
        // that reads as the database being broken.
        Err(_) => {
            return Ok(Json(StatusHistoryReport {
                sampler_enabled: state.sampler,
                configured: true,
                window: window.to_string(),
                kept_days,
                sampling: false,
                history: None,
            }))
        }
    };

    Ok(Json(StatusHistoryReport {
        sampler_enabled: state.sampler,
        configured: true,
        window: window.to_string(),
        kept_days,
        sampling: true,
        history: Some(history),
    }))
}
