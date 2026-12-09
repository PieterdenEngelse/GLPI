//! Perf: the status history page (/perf/history). Split out of pages/perf.rs on 2026-12-04.
use super::*;

/// The history's own page.
///
/// Everything here was on /perf until the charts outgrew it. Nothing about
/// the data changed with the move - same endpoint, same sampler - only the
/// room each plot gets, which is what the info buttons and the doubled plot
/// size are for.
#[component]
pub fn PerfHistory(window: String) -> Element {
    // Matched against the four names here as well as in the backend, so the
    // strip can mark one link as current even before the response arrives.
    let at = api::history_window(&window);

    rsx! {
        div { class: "mb-3 flex flex-wrap items-center gap-x-4 gap-y-2",
            Link { to: Route::Perf {}, class: "link link-primary text-sm", "\u{2190} Perf" }
            InfoButton {
                label: "What is this".to_string(),
                title: "Readings the server kept, not readings taken now".to_string(),
                body: "The perf page measures GLPI the moment it is opened, which means an \
                       instrument creating the load it reports on, against an install that \
                       is otherwise idle. This page is the opposite and the two are worth \
                       reading together: these are the server's own counters, sampled once \
                       a minute by a MariaDB EVENT into glpi_inv.status_samples and read \
                       back, so whatever actually ran - GLPI's cron, a person in the UI, an \
                       agent submitting an inventory - is still here afterwards. RATES, NOT \
                       TOTALS. Almost every counter MariaDB publishes is cumulative since \
                       startup, so its raw value only rises and says nothing about any \
                       particular minute; what is drawn is the difference between \
                       consecutive samples, per minute. The two thread counts are gauges, \
                       already a reading, and are drawn as they came. A RESTART RESETS \
                       EVERY COUNTER to zero, making that difference negative - those \
                       intervals are dropped rather than drawn as zero, because no reading \
                       exists for them and a zero would claim the server went quiet at the \
                       moment it was restarting. EACH PANEL HAS ITS OWN Y SCALE, zero to \
                       its own peak, so the shapes are comparable and the heights are not. \
                       Every panel carries its own button explaining what that counter is \
                       and when it is worth looking at."
                    .to_string(),
            }
        }

        // Between the page's own explanation and the charts, because it
        // changes what the charts are rather than adding to them.
        div { class: "mb-3 flex flex-wrap items-baseline gap-x-3 gap-y-1 text-sm",
            span { class: "text-base-content/60", "Window:" }
            for w in api::HISTORY_WINDOWS.iter() {
                Link {
                    key: "{w}",
                    class: if *w == at {
                        "link link-primary font-semibold"
                    } else {
                        "link"
                    },
                    to: Route::PerfHistory { window: (*w).to_string() },
                    "{w}"
                }
            }
        }

        StatusHistoryPanel { window: at.to_string() }
    }
}

/// The history's span in words, when the window asks for materially more
/// than exists - otherwise None, and nothing is said.
///
/// The threshold is nine tenths rather than equality: a day window against
/// a day of samples is always a few minutes short of its own name, and
/// announcing that on every page view would be noise rather than a finding.
pub(super) fn short_window(span_seconds: Option<u64>, window_hours: u32) -> Option<String> {
    let span = span_seconds?;
    let asked = window_hours as u64 * 3600;
    (asked > 0 && span * 10 < asked * 9).then(|| fmt_span(span))
}

/// A duration a sentence can hold: "3 hours", "1 day 13 hours".
pub(super) fn fmt_span(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, (secs % 86_400) / 3600, (secs % 3600) / 60);
    match (d, h) {
        (0, 0) => format!("{m} minute{}", plural(m)),
        (0, _) => format!("{h} hour{}", plural(h)),
        (_, 0) => format!("{d} day{}", plural(d)),
        _ => format!("{d} day{} {h} hour{}", plural(d), plural(h)),
    }
}

pub(super) fn plural(n: u64) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// The one part of this page that is not a reading taken now.
///
/// Everything else here measures the install at the moment the page opened,
/// which is an instrument creating the load it reports on. These panels are
/// the server's own counters, sampled every minute by a MariaDB EVENT into
/// `glpi_inv.status_samples` and read back - so an overnight spike is still
/// there in the morning, which no amount of measuring now can reach.
///
/// SMALL MULTIPLES rather than sixteen series on one chart, and that is not a
/// layout preference. Sixteen series needs sixteen distinguishable hues,
/// which do not exist - past eight, a generated hue is indistinguishable from
/// an existing one for a colourblind reader. One series per panel needs no
/// categorical palette at all: the title names the line, so there is no
/// legend and no identity carried by colour.
#[component]
pub(super) fn StatusHistoryPanel(window: String) -> Element {
    // Re-fetched per window rather than filtered client-side: the bucketing
    // that makes a year drawable at sixty points is the backend's, and asking
    // it for a month of minutes to average them here would be the payload
    // this app spends its time avoiding.
    // use_reactive! for the same reason as the PHP panel above: `window` is
    // a plain prop rather than a signal, so without it the resource has no
    // dependency to re-run on and the first window fetched is the only one
    // ever shown.
    let report = use_resource(use_reactive!(|window| {
        let window = window.clone();
        async move { api::fetch_status_history(&window).await }
    }));

    // The table view the accessibility pass requires: the chart is the
    // overview, and this is where an exact figure comes from.
    let numbers = use_signal(|| false);

    rsx! {
        match &*report.read_unchecked() {
            None => rsx! {},
            Some(Err(_)) => rsx! {},
            Some(Ok(r)) if !r.configured => rsx! {},
            Some(Ok(r)) if r.sampler_off() => rsx! {
                div { class: "alert alert-info text-sm", "{api::SAMPLER_OFF}" }
            },
            Some(Ok(r)) if !r.sampling => rsx! {
                Panel {
                    title: "History".to_string(),
                    subtitle: "nothing is sampling".to_string(),
                    info: "These panels read glpi_inv.status_samples, which a MariaDB EVENT \
                           fills once a minute. The backend creates both at startup and \
                           turns the event scheduler on, so reaching this state means that \
                           failed - most likely the account does not hold CREATE on the \
                           server, or this is a server the app only reads. The backend log \
                           says which. Note what it creates: glpi_inv, this app's OWN \
                           schema. It writes nothing to glpi, which is the line it does \
                           not cross whatever it needs somewhere to store readings."
                        .to_string(),
                    div { class: "text-sm text-base-content/70",
                        "No sampler. The backend tried to create one at startup and could \
                         not, so there is no history to draw and this page is back to \
                         measuring only the moment it was opened."
                    }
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
                // Said once, above the charts, whenever the window names
                // more time than exists. Without it, picking week, month
                // and year in turn draws three identical charts with
                // nothing on the page admitting why - which is exactly how
                // it reads as the window control being broken.
                //
                // Keyed on the SPAN, not on retention. Retention is only
                // the binding limit once the sampler has been running
                // longer than it keeps; before that the limit is simply how
                // long it has been running, and blaming retention would be
                // the wrong answer for the first fortnight.
                let short = short_window(h.span_seconds, h.hours);
                rsx! {
                    if let Some(span) = short {
                        div { class: "mb-3 text-xs text-base-content/60",
                            "There is {span} of history, so this window draws all of it. \
                             Every window longer than that draws the same chart - only \
                             the ones shorter than it differ."
                            if r.kept_days > 0 && h.hours > r.kept_days * 24 {
                                " Even once there is more, the sampler keeps {r.kept_days} \
                                 days, which is this window's real ceiling."
                            }
                        }
                    }
                    StatusHistoryBody { history: h, numbers }
                }
            }
        }
    }
}
