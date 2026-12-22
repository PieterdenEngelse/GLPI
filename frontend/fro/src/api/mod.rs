//! Fetch helpers for every backend endpoint, as in RERAG's api.rs.
//!
//! Components never call reqwest themselves. One module knows the paths and
//! the response shapes, so a backend change lands in one file rather than in
//! whichever component happened to be fetching.
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};

// One file per area, matching backend/src/api/. Split out of this file
// (then api.rs) on 2026-12-04. Re-exported whole, so every `api::...` path
// the pages use is unchanged.
mod agents;
mod auth;
mod db;
mod history;
mod inv;
mod logs;
mod reports;
mod rights;
mod rules;
mod service;
mod triggers;
mod tuning;

pub use agents::*;
pub use auth::*;
pub use db::*;
pub use history::*;
pub use inv::*;
pub use logs::*;
pub use reports::*;
pub use rights::*;
pub use rules::*;
pub use service::*;
pub use triggers::*;
pub use tuning::*;

/// Absolute URL for a backend path, resolved against the page's own origin.
///
/// reqwest compiled to wasm32 goes through the browser's fetch, but it still
/// parses the URL with `url::Url` first, and that REJECTS a relative path -
/// there is no base. The failure surfaces as the single phrase "builder
/// error", with no mention of the URL, so it reads like a misconfigured
/// client rather than a malformed address.
///
/// The backend serves this bundle, so its origin is always the right base and
/// nothing needs configuring. Same origin also means no CORS. RERAG's api.rs
/// guesses a port here because its frontend can run under `dx serve` on an
/// origin the backend does not own.
///
/// This app does have that split under `just dev-frontend`, and still does not
/// guess: Dioxus.toml proxies /api from the dev server to the backend, so the
/// page origin is the right base in both cases. Keeping the guess out of here
/// means there is one way URLs are built and no dev-only branch to be wrong
/// about - the difference is config in one file rather than a condition in
/// this one.
pub fn api_url(path: &str) -> String {
    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    format!("{origin}{path}")
}

/// Every registered agent with this app's staleness judgement, most overdue
/// first - the backend sorts, because the reason to open the page is to find
/// what stopped reporting.
///
/// The error is a String because the only thing the UI does with it is show
/// it. It carries GLPI's own message through the backend's 502, which is the
/// difference between "GLPI refused the token" and "no agents exist".
/// Every GET goes through here, so the three outcomes are decided once.
///
/// STATUS BEFORE BODY, and that order is the whole point. Calling `.json()`
/// straight on the response - which all 21 of these did until 2026-11-18 -
/// makes every non-2xx a decode failure, because an error envelope is never
/// the struct the caller wanted. That labelled two unrelated things as
/// version skew: a 404 for a path this build calls and the backend does not
/// have, which is roughly right, and a 502 because GLPI is down, which sends
/// the reader off to rebuild the wrong thing entirely.
async fn get_json<T: serde::de::DeserializeOwned>(path: &str) -> Result<T, ApiError> {
    let r = reqwest::get(api_url(path))
        .await
        .map_err(|e| ApiError::Unreachable(e.to_string()))?;

    let status = r.status();
    if !status.is_success() {
        let body = r.text().await.unwrap_or_default();
        return Err(ApiError::upstream(status, body));
    }

    let v = r.json::<T>().await.map_err(ApiError::unreadable)?;
    SKEW.store(false, Ordering::Relaxed);
    Ok(v)
}

/// Whether the LAST decode outcome was a failure. Set on one, cleared by any
/// success.
///
/// It latched until 2026-11-18 and the argument for that was wrong in one
/// direction: when the stale half is the deployed backend, a redeploy fixes
/// the mismatch under a page that is still open, and a latch goes on
/// accusing it for ever. Clearing on success makes the banner say what is
/// true now rather than what was ever true, and a skew that is still real
/// re-arms within a poll because the failing endpoint keeps failing.
///
/// Checking status before decoding (see `get_json`) is what makes this safe:
/// without it a 502 from GLPI being down also landed here, and flapping a
/// *wrong* label is worse than latching it.
static SKEW: AtomicBool = AtomicBool::new(false);

/// True once any fetch anywhere has failed to decode.
///
/// A plain atomic rather than a `GlobalSignal`, and that is not a style
/// choice: a signal write from inside a fetch future runs outside the Dioxus
/// runtime, which kills the task. The first attempt did exactly that and left
/// every page stuck on "Loading..." for ever - a worse failure than the one
/// being reported, and invisible to the type system.
///
/// The cost is that this is not reactive: a dot already on screen picks it up
/// on its next render rather than the instant it flips. That is enough. The
/// page whose own fetch failed re-renders immediately and says so itself, and
/// the status light re-renders on its 30-second poll and whenever its panel
/// is opened.
pub fn skew_seen() -> bool {
    SKEW.load(Ordering::Relaxed)
}

/// Why a fetch failed, because the two reasons are opposite news.
///
/// `Unreachable` is the backend: the request never got out, or nothing
/// answered it. `Unreadable` is THIS APP: the backend answered, the status
/// was accepted, and the body did not fit the struct waiting for it. That is
/// version skew between the bundle in the browser and the binary serving it -
/// every upstream is healthy.
///
/// WHICH OF THE TWO IS OLDER IS NOT KNOWABLE FROM HERE, and pretending
/// otherwise cost a wrong instruction on the day this was written: the text
/// told the reader to reload while the stale half was the deployed backend,
/// where reloading can never help. A backend older than the bundle answers a
/// path it does not have with the SPA fallback - index.html, 200 - and
/// parsing a web page as JSON lands here. So the wording names the
/// disagreement and gives both remedies rather than guessing a direction.
///
/// They were one `String` until 2026-11-18, and the cost was not cosmetic.
/// Every page rendered either as "Could not reach the backend", which is
/// false when the backend just answered with 200; and the status light
/// counted a decode failure as the DATABASE being degraded, so a stale
/// bundle presented as a fault in MariaDB and sent the reader to the wrong
/// system entirely. A skew is this app's fault and has to say so.
#[derive(Clone, PartialEq, Debug)]
pub enum ApiError {
    /// Nothing answered.
    Unreachable(String),
    /// It answered with a status this app did not ask for, and said why.
    /// Its own sentence, not a guess made from the number.
    Upstream(u16, String),
    /// It answered 2xx; this bundle could not read the reply.
    Unreadable(String),
    /// It answered 501: the backend works, but the host it runs on cannot do
    /// this (no systemd, no /proc, not NixOS). Its own sentence. Neither a
    /// fault nor an empty result, so it gets its own state.
    Unavailable(String),
}

impl ApiError {
    /// Build an `Unreadable` and record it app-wide.
    ///
    /// The recording is the point. The status light polls four endpoints of
    /// its own, so a skew met by any OTHER fetch - an agent list, a perf
    /// reading, the variables table - used to leave the dot green while the
    /// page under it said the bundle and the backend disagree. Same
    /// contradiction the two variants exist to end, one level up.
    fn unreadable<E: std::fmt::Display>(e: E) -> Self {
        SKEW.store(true, Ordering::Relaxed);
        ApiError::Unreadable(e.to_string())
    }

    /// Build an `Upstream`, preferring the backend's own words over the
    /// status number - "no such endpoint: /api/x" beats "404".
    ///
    /// Three fallbacks deep because a refusal can arrive with nothing in it:
    /// this server answers a GET on a POST-only route with 405 and a body of
    /// zero bytes, which would otherwise render as "405: " and say less than
    /// the number alone.
    fn upstream(status: reqwest::StatusCode, body: String) -> Self {
        let parsed = serde_json::from_str::<serde_json::Value>(&body).ok();
        // backend/src/platform.rs: 501 with an `unavailable` key is a host
        // without the capability, not a refusal.
        if status == reqwest::StatusCode::NOT_IMPLEMENTED {
            if let Some(v) = parsed.as_ref().filter(|v| v.get("unavailable").is_some()) {
                let msg = v
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("Not available on this host.")
                    .to_string();
                return ApiError::Unavailable(msg);
            }
        }
        let msg = parsed
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .filter(|m| !m.trim().is_empty())
            .or_else(|| {
                let t = body.trim();
                (!t.is_empty()).then(|| t.chars().take(200).collect())
            })
            .unwrap_or_else(|| {
                status
                    .canonical_reason()
                    .unwrap_or("no message")
                    .to_string()
            });
        ApiError::Upstream(status.as_u16(), msg)
    }

    /// True when the fault is this app's, not an upstream's.
    pub fn is_skew(&self) -> bool {
        matches!(self, ApiError::Unreadable(_))
    }

    /// True when the backend answered and refused.
    pub fn is_upstream(&self) -> bool {
        matches!(self, ApiError::Upstream(..))
    }

    /// True when this host cannot serve the page at all.
    pub fn is_unavailable(&self) -> bool {
        matches!(self, ApiError::Unavailable(_))
    }
}

impl std::fmt::Display for ApiError {
    /// The bare message. Callers own the framing, because what to say about
    /// a skew depends on whether there is room to say "reload".
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unreachable(m) | ApiError::Unreadable(m) | ApiError::Unavailable(m) => {
                write!(f, "{m}")
            }
            ApiError::Upstream(status, m) => write!(f, "{status}: {m}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Health {
    pub status: String,
    pub version: String,
    /// Where GLPI itself lives, so info panels can link into its screens.
    pub glpi_url: String,
}

/// Liveness, plus the GLPI address.
///
/// The status dot and the error bar only care whether this succeeded; the
/// body matters just enough to build links, and every field is read through
/// serde so a shape change degrades rather than being treated as "down".
pub async fn fetch_health() -> Result<Health, ApiError> {
    get_json::<Health>("/api/health").await
}

/// Success, or the backend's `error` string, or the bare status.
async fn api_result(r: reqwest::Response) -> Result<(), String> {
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
