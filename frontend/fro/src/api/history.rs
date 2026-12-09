//! Calls and response types for history. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// One plotted point.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusPoint {
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub value: f64,
}

/// One counter over the window, already a rate where it needed to become one.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusSeries {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub label: String,
    /// This app's explanation, for the panel's info button. None for a
    /// counter it has no note on.
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub gauge: bool,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub latest: f64,
    #[serde(default)]
    pub peak: f64,
    #[serde(default)]
    pub readings: usize,
    #[serde(default)]
    pub points: Vec<StatusPoint>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusHistory {
    #[serde(default)]
    pub hours: u32,
    /// The oldest sample found, which is not the window start: a sampler
    /// started an hour ago has an hour of history.
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub samples: usize,
    /// Seconds from the oldest sample to the newest. None with fewer than
    /// two samples.
    #[serde(default)]
    pub span_seconds: Option<u64>,
    /// Counters the backend expects that the sampler is not writing.
    #[serde(default)]
    pub missing: Vec<String>,
    #[serde(default)]
    pub series: Vec<StatusSeries>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusHistoryReport {
    #[serde(default)]
    pub configured: bool,
    /// The window the backend actually served, by name. The page labels from
    /// this rather than from what it requested, so an unknown name in the URL
    /// shows as the day it was answered with.
    #[serde(default)]
    pub window: String,
    /// How many days the sampler keeps. Why a year-long window can hold two
    /// weeks of data, which is a fact about the sampler and not about the
    /// server having been quiet.
    #[serde(default)]
    pub kept_days: u32,
    /// False when nothing is sampling yet - no schema, no event, or the
    /// scheduler off. Not the same as a window with no samples in it.
    #[serde(default)]
    pub sampling: bool,
    /// GLPI_INV_SAMPLER. `Some(false)`: recording is off by choice. None is
    /// a backend from before the flag existed, when the sampler always ran.
    #[serde(default)]
    pub sampler_enabled: Option<bool>,
    #[serde(default)]
    pub history: Option<StatusHistory>,
}

impl StatusHistoryReport {
    pub fn sampler_off(&self) -> bool {
        self.sampler_enabled == Some(false)
    }
}

/// What the history pages say when GLPI_INV_SAMPLER is off - one sentence
/// for both, so the two pages cannot drift apart on what turning it on does.
pub const SAMPLER_OFF: &str = "History sampling is off. To record it, set GLPI_INV_SAMPLER=1 in \
     the env file and restart glpi-inv. That creates this app's own schema glpi_inv (never \
     anything in glpi), one MariaDB EVENT that samples once a minute, and runs SET GLOBAL \
     event_scheduler=ON; it also starts timing GLPI's PHP pages.";

/// One of this backend's own routes, and what it costs to answer.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RouteTiming {
    /// The matched route, so a parameterised path stays one row.
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub sampled: usize,
    #[serde(default)]
    pub median_ms: f64,
    #[serde(default)]
    pub p95_ms: f64,
    #[serde(default)]
    pub max_ms: f64,
    #[serde(default)]
    pub last_ms: f64,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SelfTimingReport {
    #[serde(default)]
    pub uptime_seconds: u64,
    #[serde(default)]
    pub routes: Vec<RouteTiming>,
}

/// One timed thing: an endpoint of GLPI's, or a query of the kind its pages
/// run. Every field optional-by-default for the usual reason - a backend
/// that grows a field should not fail the page that has not learned it yet.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Timing {
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub best_ms: f64,
    #[serde(default)]
    pub median_ms: f64,
    #[serde(default)]
    pub worst_ms: f64,
    #[serde(default)]
    pub error: Option<String>,
}

/// A derived reading with the figures it came from. No verdicts: the
/// backend formats the value and names its inputs, and what counts as good
/// is the reader's call on their own workload.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Gauge {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub detail: String,
}

/// One of GLPI's scheduled tasks, timed by GLPI itself.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct CronTask {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub frequency: i64,
    /// GLPI's own column: 0 disabled, 1 waiting, 2 running.
    #[serde(default)]
    pub state: i64,
    #[serde(default)]
    pub last_run: Option<String>,
    #[serde(default)]
    pub avg_seconds: f64,
    #[serde(default)]
    pub max_seconds: f64,
    #[serde(default)]
    pub runs: i64,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct TableSize {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rows: i64,
    #[serde(default)]
    pub kib: i64,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct PerfReport {
    #[serde(default)]
    pub glpi_url: String,
    #[serde(default)]
    pub php: Option<String>,
    #[serde(default)]
    pub http: Vec<Timing>,
    #[serde(default)]
    pub query: Option<Timing>,
    #[serde(default)]
    pub samples: usize,
    #[serde(default)]
    pub engine: Vec<Gauge>,
    #[serde(default)]
    pub cron: Vec<CronTask>,
    #[serde(default)]
    pub tables: Vec<TableSize>,
    #[serde(default)]
    pub total_kib: i64,
    #[serde(default)]
    pub total_tables: i64,
}

/// Measured on request, never cached: the page is for reloading after a
/// change, and a cached number answers the question the reader asked before
/// they made it.
pub async fn fetch_perf() -> Result<PerfReport, ApiError> {
    get_json::<PerfReport>("/api/perf").await
}

/// The windows the history page offers, matching the backend's own list.
///
/// Duplicated deliberately, like every other type in this module: the pair
/// drifting apart degrades to the backend serving its default, which the page
/// then draws and labels from the response rather than from what it asked for.
pub const HISTORY_WINDOWS: [&str; 4] = ["day", "week", "month", "year"];

/// One window by name, or the default.
///
/// The name reaches this from the URL, so it is matched against the list
/// rather than interpolated: a window is one of four words, and anything else
/// is a stale bookmark to answer with the day rather than a string to pass on
/// into a query parameter.
pub fn history_window(asked: &str) -> &'static str {
    let asked = asked.trim().to_ascii_lowercase();
    HISTORY_WINDOWS
        .iter()
        .find(|w| **w == asked)
        .copied()
        .unwrap_or(HISTORY_WINDOWS[0])
}

pub async fn fetch_status_history(window: &str) -> Result<StatusHistoryReport, ApiError> {
    let window = history_window(window);
    get_json::<StatusHistoryReport>(&format!("/api/mariadb/history?window={window}")).await
}

pub async fn fetch_php_history(window: &str) -> Result<StatusHistoryReport, ApiError> {
    let window = history_window(window);
    get_json::<StatusHistoryReport>(&format!("/api/php/history?window={window}")).await
}

pub async fn fetch_self_timing() -> Result<SelfTimingReport, ApiError> {
    get_json::<SelfTimingReport>("/api/self-timing").await
}
