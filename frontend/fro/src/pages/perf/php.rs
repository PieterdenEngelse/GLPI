//! Perf: the PHP history page. Split out of pages/perf.rs on 2026-12-04.
use super::*;

/// GLPI's own response times, kept.
///
/// MariaDB's history and this one answer the same question about different
/// halves of the install, and the perf page's whole thesis is the ratio
/// between them: a GLPI request costs many times the query inside it. That
/// page measures both once, now. These two keep them.
///
/// WHAT MAKES THIS ONE DIFFERENT FROM ITS SIBLING, and it is worth knowing
/// before reading a gap in a line. MariaDB's counters are sampled by an
/// EVENT inside the database, so that history survives this process being
/// stopped for a week. Nothing can time GLPI except something that can call
/// it, so this history is only as continuous as this backend has been
/// running - a gap here may be GLPI being down or may be the dashboard
/// being down, and the chart cannot tell you which.
#[component]
pub fn PerfPhp(window: String) -> Element {
    let at = api::history_window(&window);

    rsx! {
        div { class: "mb-3 flex flex-wrap items-center gap-x-4 gap-y-2",
            Link { to: Route::Perf {}, class: "link link-primary text-sm", "\u{2190} Perf" }
            Link {
                to: Route::PerfHistory { window: at.to_string() },
                class: "link link-primary text-sm",
                "MariaDB \u{2192}"
            }
            InfoButton {
                label: "What is this".to_string(),
                title: "How long GLPI has been taking to answer".to_string(),
                body: "Two of GLPI's own endpoints, timed once a minute and kept, so the \
                       figures on the perf page can be read as normal or not instead of \
                       just as numbers. status.php runs GLPI's health checks and index.php \
                       renders the login page - both unauthenticated and cheap, which is \
                       what makes them safe to call forever. They are a FLOOR, not a \
                       typical page: the overhead every request pays before doing anything \
                       particular, so a real list view costs this plus its own \
                       work.\n\n\
                       THESE ARE GAUGES, not counters. A response time is already a \
                       reading, so unlike the MariaDB counters nothing is differenced and \
                       a restart cannot corrupt a point.\n\n\
                       THIS SAMPLER ADDS LOAD TO WHAT IT MEASURES, which the perf page \
                       otherwise refuses to do, and that is a deliberate trade for having \
                       an overnight record at all. Two requests a minute, 2880 a day. It is \
                       the only sampler here with a dial: GLPI_INV_PHP_SAMPLE_SECONDS, 0 \
                       to stop.\n\n\
                       A GAP IS AMBIGUOUS HERE and is not on the MariaDB page. Those \
                       counters are sampled by an EVENT inside the database and survive \
                       this dashboard being stopped; nothing but this process can time \
                       GLPI, so a hole in these lines may be GLPI down or may be the \
                       dashboard down. The chart cannot distinguish them.\n\n\
                       FAILURES ARE A SEPARATE PANEL, drawn only when there has been at \
                       least one, and those samples are left out of the response time \
                       beside it: the duration of a refused connection is not a measure of \
                       speed, and averaging it in makes an outage look like things got \
                       faster."
                    .to_string(),
            }
        }

        div { class: "mb-3 flex flex-wrap items-baseline gap-x-3 gap-y-1 text-sm",
            span { class: "text-base-content/60", "Window:" }
            for w in api::HISTORY_WINDOWS.iter() {
                Link {
                    key: "{w}",
                    class: if *w == at { "link link-primary font-semibold" } else { "link" },
                    to: Route::PerfPhp { window: (*w).to_string() },
                    "{w}"
                }
            }
        }

        PhpHistoryPanel { window: at.to_string() }
    }
}

/// The PHP history, drawn by the same components as the MariaDB one.
///
/// Only the fetch differs - the backend answers both in one shape for
/// exactly this reason, so the two pages cannot drift apart in how a series
/// is rendered.
#[component]
pub(super) fn PhpHistoryPanel(window: String) -> Element {
    // Same shape as StatusHistoryPanel's fetch below, and for the same
    // reason: the bucketing that makes a year drawable at sixty points is
    // the backend's, so each window is its own request.
    //
    // use_reactive! is what makes it RE-request. `window` is a plain prop,
    // not a signal, and use_resource only re-runs when a signal read inside
    // its closure changes - so cloning the prop in from outside gives the
    // resource nothing to depend on. Switching window renders this
    // component again with a new prop, but hooks persist across that, and
    // the future would never run a second time. use_reactive! declares the
    // dependency explicitly.
    let report = use_resource(use_reactive!(|window| {
        let window = window.clone();
        async move { api::fetch_php_history(&window).await }
    }));

    let numbers = use_signal(|| false);

    rsx! {
        match &*report.read_unchecked() {
            None => rsx! {},
            Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
            Some(Ok(r)) if !r.configured => rsx! {
                div { class: "alert alert-info text-sm",
                    "This backend has no database URL, so it has nowhere to keep a timing. \
                     The readings on the perf page still work - they are taken live - but \
                     nothing is being recorded."
                }
            },
            Some(Ok(r)) if r.sampler_off() => rsx! {
                div { class: "alert alert-info text-sm", "{api::SAMPLER_OFF}" }
            },
            Some(Ok(r)) if !r.sampling => rsx! {
                div { class: "alert alert-info text-sm",
                    "Nothing has been recorded. Either sampling is switched off with \
                     GLPI_INV_PHP_SAMPLE_SECONDS=0, or this backend has not been up long \
                     enough to take a sample - unlike the MariaDB history, nothing collects \
                     these while the dashboard is down."
                }
            },
            Some(Ok(r)) => {
                let h = r.history.clone().unwrap_or(api::StatusHistory {
                    hours: 0,
                    since: None,
                    until: None,
                    samples: 0,
                    span_seconds: None,
                    missing: Vec::new(),
                    series: Vec::new(),
                });
                rsx! { StatusHistoryBody { history: h, numbers } }
            }
        }
    }
}
