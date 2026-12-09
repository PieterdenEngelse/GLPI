//! Perf: the Perf page itself (/perf). Split out of pages/perf.rs on 2026-12-04.
use super::*;

#[component]
pub fn Perf() -> Element {
    // Measured when the page opens, and again on a reload - there is no
    // refresh control, because the reading is the page.
    let report = use_resource(|| async move { api::fetch_perf().await });

    rsx! {
        div { class: "mb-3 flex flex-wrap items-center gap-x-4 gap-y-2",
            InfoButton {
                label: "What is this".to_string(),
                title: "GLPI's speed, not this app's".to_string(),
                body: "Every number on this page is a measurement of the GLPI install this \
                       dashboard watches, taken when the page was opened. Nothing here \
                       describes this app: it is the instrument, and an instrument \
                       reporting its own latency invites tuning the wrong thing. Two \
                       endpoints are timed because both are unauthenticated and cheap - \
                       status.php runs GLPI's health checks, index.php renders the login \
                       page - which makes them a FLOOR rather than a typical page: the \
                       overhead every request pays before doing anything particular. A \
                       filtered list view costs that plus its own work. Beside them is a \
                       query of the shape those list views run, against the same database. \
                       The comparison is the point. A millisecond figure alone says \
                       nothing, but a request that costs thirty times the query inside it \
                       says plainly that the database is not the thing to tune, whatever \
                       the engine panel's 137 settings suggest. The day that ratio closes \
                       is the day the database starts deciding how fast GLPI feels, and \
                       this page is where it would show. Each timing is the best and the \
                       median of several runs: a single sample reports a cold start - a \
                       fresh connection, whatever PHP has let fall out of opcache - as \
                       though it were the normal case."
                    .to_string(),
            }
        }

        match &*report.read_unchecked() {
            None => rsx! {
                div { class: "flex items-center gap-2 text-base-content/60",
                    span { class: "loading loading-spinner loading-sm" }
                    "Timing GLPI\u{2026}"
                }
            },
            Some(Err(e)) => rsx! {
                FetchError { error: e.clone() }
            },
            Some(Ok(r)) => rsx! { Readings { report: r.clone() } },
        }
    }
}

/// The readings, once there are some.
#[component]
pub(super) fn Readings(report: api::PerfReport) -> Element {
    let api::PerfReport {
        glpi_url,
        php,
        http,
        query,
        samples,
        engine,
        cron,
        tables,
        total_kib,
        total_tables,
    } = report;

    // The ratio the page exists for. Taken against the login page rather
    // than status.php: status.php is the cheapest thing GLPI serves and
    // would flatter the comparison.
    let page = http.iter().find(|t| t.what.contains("index.php"));
    let ratio = match (page, query.as_ref()) {
        (Some(p), Some(q)) if q.median_ms > 0.0 && p.error.is_none() => {
            Some(p.median_ms / q.median_ms)
        }
        _ => None,
    };

    rsx! {
        // FIRST on the page, because it is what the readings below are read
        // against: a request time measured once says nothing about whether
        // it is normal, and the history is the only thing here that can say
        // what normal has been.
        //
        // A link rather than the charts themselves. Sixteen plots above the
        // two timings made the timings the footnote, and the charts are
        // worth more room than a shared page can give them - so they have
        // their own, and this keeps the pointer where the question arises.
        div { class: "mb-4", HistoryLink {} }

        div { class: "grid gap-4 items-start lg:grid-cols-2",
            Panel {
                title: "What a GLPI request costs".to_string(),
                subtitle: format!("best and median of {samples}, measured just now"),
                info: "Both are unauthenticated and small, so this is the floor a request \
                       pays before doing anything particular - not what a filtered list \
                       view costs. Timed including the body: stopping at the headers would \
                       measure the first byte and call it the request. Connections are not \
                       pooled, because a browser arriving at GLPI does not have one either."
                    .to_string(),
                div { class: "overflow-x-auto",
                    table { class: "table table-sm",
                        tbody {
                            for t in http.iter() {
                                tr { key: "{t.what}",
                                    td { class: "align-top",
                                        div { class: "font-mono text-xs", "{t.what}" }
                                        div { class: "mt-1 max-w-sm text-xs text-base-content/60",
                                            "{t.detail}"
                                        }
                                    }
                                    td { class: "whitespace-nowrap align-top text-right",
                                        if let Some(e) = t.error.clone() {
                                            div { class: "text-xs text-error", "{e}" }
                                        } else {
                                            div { class: "font-mono text-sm", "{t.median_ms:.1} ms" }
                                            div { class: "text-xs text-base-content/60",
                                                "best {t.best_ms:.1}, worst {t.worst_ms:.1}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                p { class: "mt-3 max-w-prose text-xs text-base-content/60",
                    "Answering at "
                    span { class: "font-mono", "{glpi_url}" }
                    if let Some(v) = php.clone() {
                        ", which reports itself as "
                        span { class: "font-mono", "{v}" }
                        "."
                    } else {
                        ". The server does not volunteer its PHP version, which is a \
                         hardening choice rather than a fault."
                    }
                }
            }

            Panel {
                title: "What the database costs it".to_string(),
                subtitle: "The same install, underneath".to_string(),
                info: "A COUNT over the largest table GLPI's inventory fills - what a list \
                       view does before drawing a page of rows. The round trip from this \
                       service over the unix socket, driver included: MariaDB has no \
                       per-statement stopwatch a client can read back, so this measures \
                       what can be measured and says what is in it. The socket and driver \
                       are worth tenths of a millisecond, and where this number matters is \
                       when it stops being tenths."
                    .to_string(),
                match query {
                    None => rsx! {
                        div { class: "alert alert-info",
                            "No database connection is configured, so only the HTTP side of \
                             this page has anything to report."
                        }
                    },
                    Some(q) => rsx! {
                        div { class: "font-mono text-sm", "{q.median_ms:.2} ms" }
                        div { class: "text-xs text-base-content/60",
                            "best {q.best_ms:.2}, worst {q.worst_ms:.2}"
                        }
                        p { class: "mt-2 max-w-prose text-xs text-base-content/60", "{q.detail}" }
                    },
                }

                if let Some(x) = ratio {
                    div { class: "mt-4 border-t border-base-300 pt-3",
                        p { class: "max-w-prose text-sm",
                            "A login page costs about "
                            span { class: "font-semibold", "{x:.0}\u{d7}" }
                            " the query inside it. While that holds, GLPI's speed is \
                             decided by PHP and by how many requests a page makes - not by \
                             the engine's settings, however many of them there are."
                        }
                        p { class: "mt-2 max-w-prose text-xs text-base-content/60",
                            "The ratio is what to watch rather than either number. It \
                             closes as the database outgrows memory, and that is the point \
                             at which the InnoDB panel stops being reference and starts \
                             being a tool."
                        }
                    }
                }
            }
        }

        // The two explanatory panels, side by side on anything wide enough to
        // hold them. Both are prose with a figure or two, both read after the
        // timings above rather than instead of them, and at full width each
        // left half the screen empty - their paragraphs are capped at a
        // readable measure, so the width was going spare rather than being
        // used. Stacked below lg, where two columns of prose would be two
        // narrow columns of prose.
        //
        // Route comparison first: it answers the question the two readings
        // above provoke - why the same data costs so differently depending on
        // how it is reached - and it is the DB page's "could we just read the
        // database for that?" arriving from the other side.
        div { class: "mt-4 grid gap-4 items-start lg:grid-cols-2",
            Panel {
                title: "Through the API, or straight to the database".to_string(),
                subtitle: "The same rows, two routes, two orders of magnitude".to_string(),
                info: "Both halves of this page read the same install. The difference \
                       between them is not the database being fast and GLPI being slow - \
                       it is that the two routes do different amounts of work, and almost \
                       none of the difference is spent in MariaDB. What the API adds is \
                       listed below, and what it buys is at the end of it: the direct \
                       query is quick partly because it skips every one of them. This app \
                       takes both routes deliberately - the API by default, SQL where the \
                       API cannot answer - and these numbers are the cost side of that \
                       decision, not an argument against either."
                    .to_string(),

                if let Some(x) = ratio {
                    p { class: "max-w-prose text-sm",
                        "The readings above are the two routes at their extremes: a page \
                         that does almost nothing still costs about "
                        span { class: "font-semibold", "{x:.0}\u{d7}" }
                        " a real query against the largest table GLPI fills. Every API \
                         call pays that floor before it does anything of its own."
                    }
                }

                p { class: "mt-3 max-w-prose text-sm", "Where the time goes, in order of size:" }
                ul { class: "mt-2 ml-5 max-w-prose list-disc space-y-2 text-sm",
                    li {
                        span { class: "font-medium", "PHP's per-request bootstrap. " }
                        "Autoload, configuration, session, rights setup - paid in full \
                         before GLPI looks at what was asked. It is the whole of what the \
                         two readings above measure, which is why they are called a floor: \
                         those endpoints do nearly nothing, and the time is the request \
                         existing rather than the request working."
                    }
                    li {
                        span { class: "font-medium", "The round trip and the JSON. " }
                        "A socket to localhost and a payload encoded on one side and \
                         decoded on the other. Small, but it is per request, and it is \
                         there a second time when a token has to be fetched first."
                    }
                    li {
                        span { class: "font-medium", "More SQL than one query. " }
                        "What arrives as one endpoint is several statements with the \
                         permission and entity joins the direct route has no equivalent \
                         of. Still milliseconds of database time against tens of \
                         milliseconds of everything else."
                    }
                }

                p { class: "mt-3 max-w-prose text-sm",
                    span { class: "font-medium", "The multiplier that actually bites is paging. " }
                    "A collection arrives a page at a time and every page pays the \
                     bootstrap again. Assets/Software is 1330 rows in three requests on \
                     this install - three bootstraps to answer one question - which is why \
                     a filter is a performance lever and not only a correctness one. "
                    "Pushing the condition into "
                    span { class: "font-mono text-xs", "filter=" }
                    " makes the cost scale with the answer instead of the dataset, and \
                     what it saves is whole requests rather than queries."
                }

                p { class: "mt-3 max-w-prose text-sm",
                    span { class: "font-medium", "What the slower route buys. " }
                    "Profile rights, entity scoping, fields GLPI derives rather than \
                     stores, and a response shape that survives a column being renamed \
                     upstream. The quick query enforces none of it and breaks on that \
                     rename at runtime. Speed is not the only axis, and this page is \
                     deliberately only about the one."
                }

                p { class: "mt-3 max-w-prose text-xs text-base-content/60",
                    span { class: "font-medium", "What this panel does not measure. " }
                    "No authenticated collection fetch is timed here - both HTTP readings \
                     are unauthenticated on purpose, so nothing above is a reading of what \
                     a real filtered list view costs. The floor is measured; everything a \
                     page builds on top of it is not, and would need a token and a profile \
                     to be, which would make this page an actor in the install it watches."
                }
            }

            // Its own fetch, and rendered here rather than beside the page's
            // own resource on purpose: this one costs four requests to GLPI,
            // and firing them while the timings above are being taken would
            // add load to the thing being measured. By the time this renders,
            // /api/perf has already answered.
            RuleLoad {}
        }

        // Same reasoning as RuleLoad above: its own fetch, mounted after the
        // timings so a page load does not ask the database anything while
        // the database is being timed.
        div { class: "mt-4", SlowLog {} }

        div { class: "mt-4", SelfTiming {} }

        if !engine.is_empty() {
            div { class: "mt-4",
                Panel {
                    title: "How the engine is behaving".to_string(),
                    subtitle: "Counters since the server started, not settings".to_string(),
                    info: "The DB page says what InnoDB is set to; this says what came of \
                           it. Every figure is cumulative since the server last started, so \
                           a rate here is an average over that period rather than what is \
                           happening now - an instantaneous rate needs two samples a second \
                           apart, which is a second this page is not worth. Nothing here is \
                           marked good or bad: a hit rate that is excellent for one \
                           workload is a symptom in another, and a threshold written into \
                           this app would be its opinion wearing the server's clothes. The \
                           raw numbers each reading was computed from are printed beside it \
                           so the arithmetic can be checked rather than trusted."
                        .to_string(),
                    // Four across on a wide screen rather than three: seven
                    // readings in two rows of four and three, instead of
                    // three rows with a third of the last one empty.
                    div { class: "grid gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4",
                        for g in engine.iter() {
                            div {
                                key: "{g.label}",
                                class: "rounded-box border border-base-300 p-3",
                                div { class: "text-xs text-base-content/60", "{g.label}" }
                                div { class: "font-mono text-lg", "{g.value}" }
                                p { class: "mt-1 text-xs text-base-content/60", "{g.detail}" }
                            }
                        }
                    }
                }
            }
        }

        div { class: "mt-4 grid gap-4 items-start lg:grid-cols-2",
            if !cron.is_empty() {
                Panel {
                    title: "GLPI's own background work".to_string(),
                    subtitle: "Timed by GLPI, not by this app".to_string(),
                    info: "GLPI records how long each scheduled task took, in seconds, in \
                           glpi_crontasklogs - so this is the application's own account of \
                           its background work rather than anything inferred from outside. \
                           Slowest first. A task that is scheduled but has never run shows \
                           no time at all, which is worth seeing: on an install where cron \
                           is not wired up, every one of these is quietly not happening, \
                           and the symptom is stale data rather than an error. Frequency is \
                           what GLPI intends, not what it achieved."
                        .to_string(),
                    div { class: "overflow-x-auto",
                        table { class: "table table-sm",
                            tbody {
                                for t in cron.iter() {
                                    tr { key: "{t.name}",
                                        td { class: "align-top",
                                            div { class: "font-mono text-xs", "{t.name}" }
                                            div { class: "text-xs text-base-content/60",
                                                "every {t.frequency / 60} min"
                                                if t.state == 0 {
                                                    span { class: "badge badge-ghost badge-xs ml-2",
                                                        "disabled"
                                                    }
                                                }
                                            }
                                        }
                                        td { class: "whitespace-nowrap text-right align-top",
                                            if t.runs == 0 {
                                                span { class: "text-xs text-base-content/60",
                                                    "never run"
                                                }
                                            } else {
                                                div { class: "font-mono text-sm",
                                                    "{t.avg_seconds:.2} s"
                                                }
                                                div { class: "text-xs text-base-content/60",
                                                    "worst {t.max_seconds:.2}, {t.runs} runs"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if !tables.is_empty() {
                Panel {
                    title: "Where the data is".to_string(),
                    subtitle: format!(
                        "{:.1} MiB across {total_tables} tables",
                        total_kib as f64 / 1024.0,
                    ),
                    info: "The ten largest tables, by data plus indexes. Row counts are \
                           InnoDB's estimate rather than a COUNT, because an exact figure \
                           for every table is a scan each and the question here is scale. \
                           This is the panel that decides whether anything else on this \
                           page will matter later: while the whole database fits in the \
                           buffer pool, the engine's settings cannot be felt. The tables \
                           that grow with the fleet rather than with the schema - software \
                           installs, device rows, and the history in glpi_logs, which has \
                           no ceiling at all - are the ones to watch."
                        .to_string(),
                    div { class: "overflow-x-auto",
                        table { class: "table table-sm",
                            tbody {
                                for t in tables.iter() {
                                    tr { key: "{t.name}",
                                        td { class: "font-mono text-xs", "{t.name}" }
                                        td { class: "text-right font-mono text-xs whitespace-nowrap",
                                            "{t.kib} KiB"
                                        }
                                        td { class: "text-right text-xs text-base-content/60 whitespace-nowrap",
                                            "~{t.rows} rows"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The pointer from /perf to the history, carrying enough of the history to
/// be worth following.
///
/// A bare link would be a dead end - a reader has no way to tell whether
/// there is a day of data behind it or nothing at all. The span and the
/// sample count answer that before the click, and are the same two figures
/// the history page leads with.
#[component]
pub(super) fn HistoryLink() -> Element {
    // The day, because that is what the link leads to. A longer window here
    // would advertise a span the click does not open on.
    let report = use_resource(|| async move { api::fetch_status_history("day").await });

    rsx! {
        div { class: "rounded-box border border-base-300 bg-base-100 px-4 py-3 shadow-sm",
            div { class: "flex flex-wrap items-baseline gap-x-3 gap-y-1",
                Link {
                    to: Route::PerfHistory { window: String::new() },
                    class: "link link-primary font-medium",
                    // Named for what is behind it rather than for what it is.
                    // "History" says the shape of the data and leaves the
                    // reader to guess whose - and on a page that spends every
                    // other panel separating GLPI's time from the database's,
                    // which system these counters belong to is the useful half.
                    "MariaDB"
                }
                match &*report.read_unchecked() {
                    Some(Ok(r)) if r.sampling => {
                        let h = r.history.clone().unwrap_or(api::StatusHistory {
                            hours: 0,
                            since: None,
                            until: None,
                            samples: 0,
                            span_seconds: None,
                            missing: Vec::new(),
                            series: Vec::new(),
                        });
                        let span = match (h.since.as_ref(), h.until.as_ref()) {
                            (Some(a), Some(b)) => format!("{a} to {b}"),
                            _ => "no samples yet".to_string(),
                        };
                        rsx! {
                            span { class: "text-sm text-base-content/60",
                                "{h.series.len()} counters, {h.samples} samples \u{b7} {span}"
                            }
                        }
                    }
                    // Nothing sampling, or not configured. The link still
                    // goes - the page it lands on explains why there is
                    // nothing there, which is more use than a link that
                    // disappears.
                    Some(Ok(r)) if r.sampler_off() => rsx! {
                        span { class: "text-sm text-base-content/60", "sampler off" }
                    },
                    Some(Ok(_)) => rsx! {
                        span { class: "text-sm text-base-content/60", "not sampling yet" }
                    },
                    _ => rsx! {},
                }

                // PHP immediately after MariaDB, on the same line: the two
                // are the halves of the comparison this whole page is built
                // on - a GLPI request costs many times the query inside it -
                // and these are the kept versions of each side.
                //
                // The rule keeps them apart where the row wraps. Both
                // summaries are dotted lists of their own, so without it
                // "...15k samples" runs straight into "PHP" and reads as one
                // sentence about one thing.
                span { class: "text-base-content/30", "\u{2502}" }

                Link {
                    to: Route::PerfPhp { window: String::new() },
                    class: "link link-primary font-medium",
                    "PHP"
                }
                // Its own fetch rather than a second field on the one above:
                // different endpoint, different sampler, and one can be
                // empty while the other is full.
                PhpLinkSummary {}

                // nginx last, because it is the outermost layer and the one
                // that costs least: a request meets it first and leaves it
                // having spent almost nothing there. Reading the row left to
                // right is then the request's own order, cheapest last.
                span { class: "text-base-content/30", "\u{2502}" }

                Link {
                    to: Route::PerfNginx {},
                    class: "link link-primary font-medium",
                    "nginx"
                }
                NginxLinkSummary {}
            }

            p { class: "mt-2 text-sm text-base-content/70",
                "Everything else on this page is measured now, by an instrument that had to \
                 create the load it reports. These two are what actually ran."
            }
        }
    }
}

/// The figures beside the PHP link, or why there are none.
///
/// Split out rather than inlined because it needs its own fetch, and a
/// component is the smallest thing that can have one without the MariaDB
/// summary waiting on it.
#[component]
pub(super) fn PhpLinkSummary() -> Element {
    let report = use_resource(|| async move { api::fetch_php_history("day").await });

    rsx! {
        match &*report.read_unchecked() {
            Some(Ok(r)) if r.sampling => {
                let h = r.history.clone().unwrap_or(api::StatusHistory {
                    hours: 0,
                    since: None,
                    until: None,
                    samples: 0,
                    span_seconds: None,
                    missing: Vec::new(),
                    series: Vec::new(),
                });
                // The latest reading of each endpoint rather than a sample
                // count: unlike the counters, the useful summary of a
                // response time is the response time.
                let latest = h
                    .series
                    .iter()
                    .map(|s| format!("{} {:.0}ms", s.label, s.latest))
                    .collect::<Vec<_>>()
                    .join(" \u{b7} ");
                rsx! {
                    span { class: "text-sm text-base-content/60",
                        "{latest} \u{b7} {h.samples} samples"
                    }
                }
            }
            Some(Ok(r)) if r.sampler_off() => rsx! {
                span { class: "text-sm text-base-content/60", "sampler off" }
            },
            Some(Ok(_)) => rsx! {
                span { class: "text-sm text-base-content/60", "not sampling yet" }
            },
            _ => rsx! {},
        }
    }
}

/// What this dashboard costs to answer its own requests.
///
/// THE EXCEPTION TO THIS PAGE'S RULE, and the rule still holds everywhere
/// else. This page measures GLPI because an instrument reporting on itself
/// invites tuning the wrong thing - this process had used 0.01 CPU seconds
/// across its four runtime threads after nearly nine hours, and nothing in
/// this panel is a reason to tune it.
///
/// What it is for is the decomposition. A route's time here INCLUDES what it
/// waited on, so /api/rules at ~250ms is almost entirely GLPI's PHP while
/// /api/mariadb/attributes at ~2ms is a local query - two orders of
/// magnitude apart, in one table, saying which half of a page load belongs
/// to which system. The panels above make that comparison for GLPI as a
/// whole; this one makes it per route.
#[component]
pub(super) fn SelfTiming() -> Element {
    let report = use_resource(|| async move { api::fetch_self_timing().await });

    rsx! {
        match &*report.read_unchecked() {
            None => rsx! {},
            Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
            Some(Ok(r)) if r.routes.is_empty() => rsx! {},
            Some(Ok(r)) => rsx! { SelfTimingPanel { report: r.clone() } },
        }
    }
}

#[component]
pub(super) fn SelfTimingPanel(report: api::SelfTimingReport) -> Element {
    let total: u64 = report.routes.iter().map(|r| r.count).sum();
    // The split the panel exists to show. Not computed from a list of which
    // routes call GLPI - that would be a second place to keep true - but
    // from the figures themselves: anything an order of magnitude past a
    // local query is waiting on something.
    let upstream = report.routes.iter().filter(|r| r.median_ms >= 50.0).count();

    rsx! {
        Panel {
            title: "What this dashboard costs to answer".to_string(),
            subtitle: format!(
                "{total} requests over {}",
                fmt_uptime(report.uptime_seconds)
            ),
            info: "Every other figure on this page measures GLPI. This one measures this \
                   backend, which the page otherwise deliberately avoids - an instrument \
                   reporting its own latency invites tuning the wrong thing, and this \
                   process is not the bottleneck in anything: its four runtime threads had \
                   used 0.01 CPU seconds between them after nearly nine hours of \
                   uptime.\n\n\
                   WHAT MAKES IT WORTH SHOWING, against the expectation that it would read \
                   zero: a route's time INCLUDES whatever it waited on. Measured on this \
                   install, /api/agents answers in about 440ms and /api/mariadb/plugins in \
                   about 0.8ms - two to three orders of magnitude apart, because the first \
                   spends its time inside GLPI's PHP and the second inside a local socket \
                   query. That split is the panel. The readings above compare GLPI against \
                   its database for the install as a whole; this is the same comparison \
                   per route, which is the part that says which half of any given page \
                   load belongs to which system.\n\n\
                   IT IS STILL NOT A REASON TO TUNE THIS PROCESS. The slowest route in the \
                   table costs less than a quarter of one GLPI page request, and the rows \
                   that look slow are slow because of what they are waiting for. A median \
                   at or above 50ms is coloured for exactly that reason - it marks a route \
                   that is waiting on something upstream, not one that is computing.\n\n\
                   THE CLOCK runs from after routing to the response being ready, so it \
                   excludes time on the wire, and it is attached to the api routes only - \
                   serving the wasm bundle and its assets is a file read and says nothing \
                   about this process.\n\n\
                   ROWS ARE MATCHED ROUTES, not request paths, so /api/logs/{file} stays \
                   one row however many files were tailed. Keying by the path would let a \
                   parameterised route grow a key per request, which is a leak driven by \
                   whatever a client asks for.\n\n\
                   THE FIGURES ARE A WINDOW of the last 200 requests per route, because a \
                   percentile over every request since boot describes a server that no \
                   longer exists; the count beside them is not windowed and is every \
                   request since this process started. Percentiles are nearest-rank, so \
                   every number shown is a request that actually happened rather than an \
                   interpolation between two. One oddity worth knowing: this panel's own \
                   fetch is a request, so /api/self-timing appears in its own table."
                .to_string(),

            div { class: "overflow-x-auto",
                table { class: "table table-xs",
                    thead {
                        tr {
                            th { "route" }
                            th { class: "text-right", "n" }
                            th { class: "text-right", "median" }
                            th { class: "text-right", "p95" }
                            th { class: "text-right", "max" }
                        }
                    }
                    tbody {
                        for r in report.routes.iter() {
                            tr { key: "{r.path}",
                                td { class: "font-mono text-xs", "{r.path}" }
                                td { class: "text-right text-xs text-base-content/60", "{r.count}" }
                                // Coloured on the one distinction that
                                // matters here: a route past ~50ms is
                                // waiting on something upstream, and that
                                // is not a fault of this process.
                                td {
                                    class: if r.median_ms >= 50.0 { "text-right font-mono text-xs text-warning" } else { "text-right font-mono text-xs" },
                                    "{r.median_ms:.1}"
                                }
                                td { class: "text-right font-mono text-xs text-base-content/70", "{r.p95_ms:.1}" }
                                td { class: "text-right font-mono text-xs text-base-content/70", "{r.max_ms:.1}" }
                            }
                        }
                    }
                }
            }
            p { class: "mt-2 text-xs text-base-content/60",
                if upstream > 0 {
                    "{upstream} of {report.routes.len()} routes sit above 50ms, and every one \
                     of those is waiting on GLPI or on a query rather than computing \
                     anything. Milliseconds are the whole table: the slowest route here \
                     costs less than a quarter of one GLPI page request."
                } else {
                    "Nothing here is above 50ms, so no route is waiting on anything \
                     measurable. That is the expected reading when only local routes have \
                     been called."
                }
            }
        }
    }
}

/// Seconds as something a subtitle can hold.
pub(super) fn fmt_uptime(secs: u64) -> String {
    match secs {
        s if s < 90 => format!("{s}s"),
        s if s < 5400 => format!("{}m", s / 60),
        s => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

/// What the server itself thinks was slow.
///
/// The only thing on this page that is a RECORD rather than a reading. Every
/// other figure here is taken now, against an idle install, by an instrument
/// that had to create the load it measured. This one is whatever actually ran
/// - GLPI's own cron, a browser session, an agent submitting an inventory -
/// caught at the moment it was slow, which is the moment nothing is watching.
///
/// Two fetches, and the split is the point. The settings are four variables
/// and ride with the page. The entries are a full scan of `mysql.slow_log`,
/// which is a CSV table and carries no index, so they are a button: a page
/// that scanned a growing log on every open would become the thing this page
/// exists to notice.
#[component]
pub(super) fn SlowLog() -> Element {
    let settings = use_resource(|| async move { api::fetch_slow_log().await });

    // The result of the button, and whether it is in flight. Not a
    // use_resource: that would run on mount, which is exactly what the split
    // above is avoiding.
    let run = use_signal(|| None::<Result<api::SlowLogEntriesReport, api::ApiError>>);
    let busy = use_signal(|| false);

    rsx! {
        match &*settings.read_unchecked() {
            None => rsx! {},
            // Quiet, like RuleLoad: this page is about the timings, and a
            // database it cannot reach should not read as the measurements
            // having failed.
            Some(Err(_)) => rsx! {},
            Some(Ok(r)) if !r.configured => rsx! {},
            Some(Ok(r)) => {
                let st = r.settings.clone().unwrap_or(api::SlowLogSettings {
                    enabled: false,
                    threshold_seconds: 0.0,
                    log_output: String::new(),
                    to_table: false,
                    to_file: false,
                    file: String::new(),
                });
                rsx! { SlowLogPanel { settings: st, run, busy } }
            }
        }
    }
}

/// The tile, its button, and what the button found.
#[component]
pub(super) fn SlowLogPanel(
    settings: api::SlowLogSettings,
    run: Signal<Option<Result<api::SlowLogEntriesReport, api::ApiError>>>,
    busy: Signal<bool>,
) -> Element {
    let st = settings.clone();

    let subtitle = if !st.enabled {
        "off - the server is recording nothing".to_string()
    } else {
        format!(
            "on, over {}s \u{2192} {}",
            trim_seconds(st.threshold_seconds),
            st.log_output
        )
    };

    rsx! {
        Panel {
            title: "What the server logged as slow".to_string(),
            subtitle,
            info: "Every other figure on this page is taken now, by an instrument that had                    to create the load it measured. This one is a record: whatever actually                    ran and took longer than long_query_time, caught at the moment it was                    slow. READ rows examined AGAINST rows sent. The duration says a query                    was slow; that ratio says why - fifty thousand rows read to return                    three is a missing index, and no amount of server tuning fixes it.                    WHERE IT COMES FROM. log_output is a SET, so the server can write both                    a file and a table. This reads mysql.slow_log, the table, because the                    file lives in a datadir no ordinary account can enter. With log_output                    at FILE alone the table is empty BY DESIGN, and the button says that                    rather than reporting nothing slow. WHAT IT IS NOT is a digest. It                    shows the slowest twenty, not the costliest pattern - a query running                    200ms ten thousand times outranks one 3s outlier and will not appear                    here at all. Past a few thousand rows the answer is pt-query-digest                    over the file copy. The table is also a CSV one, which cannot be                    indexed and is never rotated, so every run below is a full scan and                    TRUNCATE is the way to shorten it."
                .to_string(),

            if !st.enabled {
                div { class: "text-sm text-base-content/70",
                    "The server is logging nothing, so there is nothing to read.                      slow_query_log is OFF - it is a dynamic variable, so the variables                      page can turn it on without a restart."
                }
            } else {
                div { class: "flex flex-wrap items-center gap-3",
                    button {
                        class: "btn btn-sm btn-primary",
                        disabled: busy(),
                        onclick: move |_| {
                            let mut run = run;
                            let mut busy = busy;
                            busy.set(true);
                            run.set(None);
                            spawn(async move {
                                let r = api::fetch_slow_log_entries().await;
                                run.set(Some(r));
                                busy.set(false);
                            });
                        },
                        if busy() {
                            span { class: "loading loading-spinner loading-xs mr-2" }
                            "Scanning\u{2026}"
                        } else {
                            "Show the slowest queries"
                        }
                    }
                    // Said on the button's own line rather than only in the
                    // modal: the cost is the reason this is a button.
                    span { class: "text-xs text-base-content/60",
                        "Reads mysql.slow_log, worst first. A full scan - the table has no index."
                    }
                }

                if st.to_file {
                    p { class: "mt-2 text-xs text-base-content/60",
                        "A file copy is also being written, to {st.file} - relative names are                          relative to the datadir, which is mode 0700. That copy is what                          pt-query-digest would read."
                    }
                }

                match &*run.read() {
                    None => rsx! {},
                    Some(Err(e)) => rsx! {
                        div { class: "mt-3", FetchError { error: e.clone() } }
                    },
                    Some(Ok(r)) if !r.to_table => rsx! {
                        div { class: "mt-3 alert alert-info text-sm",
                            "log_output does not include TABLE, so mysql.slow_log is empty                              whatever the server is logging. That is not an absence of slow                              queries - the record is going to the file only."
                        }
                    },
                    Some(Ok(r)) => rsx! {
                        SlowLogRows {
                            entries: r.entries.clone().unwrap_or(api::SlowLogEntries {
                                total: 0,
                                entries: Vec::new(),
                            }),
                            limit: r.limit,
                            threshold: st.threshold_seconds,
                        }
                    },
                }
            }
        }
    }
}

/// What the scan found.
#[component]
pub(super) fn SlowLogRows(entries: api::SlowLogEntries, limit: u32, threshold: f64) -> Element {
    if entries.entries.is_empty() {
        return rsx! {
            div { class: "mt-3 text-sm text-base-content/70",
                "The log is empty: nothing has taken longer than {trim_seconds(threshold)}s since                  logging was turned on. On a quiet install that is the expected answer, and it                  says the threshold is catching nothing rather than that the server is fast -                  lower it to see anything at all."
            }
        };
    }

    rsx! {
        div { class: "mt-3 overflow-x-auto",
            table { class: "table table-xs",
                thead {
                    tr {
                        th { "when" }
                        th { class: "text-right", "seconds" }
                        th { class: "text-right", "lock" }
                        th { class: "text-right", "sent" }
                        th { class: "text-right", "examined" }
                        th { "db" }
                        th { "query" }
                    }
                }
                tbody {
                    for (i , e) in entries.entries.iter().enumerate() {
                        tr { key: "{i}-{e.start_time}",
                            td { class: "whitespace-nowrap text-xs text-base-content/60", "{e.start_time}" }
                            td { class: "text-right font-mono text-xs", "{e.seconds:.3}" }
                            td {
                                class: if e.lock_seconds > 0.0 { "text-right font-mono text-xs text-warning" } else { "text-right font-mono text-xs text-base-content/40" },
                                "{e.lock_seconds:.3}"
                            }
                            td { class: "text-right font-mono text-xs", "{e.rows_sent}" }
                            // The one number worth colouring. A query reading
                            // far more than it returns is a missing index,
                            // and that is a different fix from a slow server.
                            td {
                                class: if e.rows_examined > 1000 && e.rows_examined > e.rows_sent.saturating_mul(100) { "text-right font-mono text-xs text-warning font-semibold" } else { "text-right font-mono text-xs" },
                                "{e.rows_examined}"
                            }
                            td { class: "text-xs", "{e.db}" }
                            td { class: "font-mono text-xs", "{e.sql_text}" }
                        }
                    }
                }
            }
        }
        p { class: "mt-2 text-xs text-base-content/60",
            if entries.total > limit as u64 {
                "The slowest {limit} of {entries.total} logged. Past a few thousand the                  question stops being which single query was worst and becomes which                  pattern costs the most, which is a digest tool rather than a list."
            } else {
                "All {entries.total} logged. Queries are truncated at 400 characters."
            }
        }
    }
}

/// 0.5 rather than 0.500000, and 10 rather than 10.000000.
///
/// The server reports long_query_time as a double with six decimals, which
/// reads as a precision the setting does not have.
pub(super) fn trim_seconds(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// What a rule chain will cost, counted rather than timed.
///
/// The one thing on this page that is not a stopwatch reading, and it is here
/// because no stopwatch can reach it: GLPI's own profiler is instrumented in
/// 174 places and none of them is in RuleCollection, Rule or RuleTicket, so
/// rule processing has no timing anywhere - not in a log, not in a counter,
/// not in the debug panel. It is undifferentiated PHP inside whichever request
/// created the ticket. What CAN be read is how much work a ticket will ask
/// for, which is the leading indicator the timing would have been.
#[component]
pub(super) fn RuleLoad() -> Element {
    let report = use_resource(|| async move { api::fetch_rules().await });

    rsx! {
        match &*report.read_unchecked() {
            None => rsx! {
                div { class: "flex items-center gap-2 text-sm text-base-content/60",
                    span { class: "loading loading-spinner loading-sm" }
                    "Counting GLPI\u{2019}s rules\u{2026}"
                }
            },
            // Quietly absent rather than an error block: this page's subject
            // is the timings, and a profile that cannot read rules should not
            // make it look as though the measurements failed.
            Some(Err(_)) => rsx! {},
            Some(Ok(r)) if !r.available => rsx! {},
            Some(Ok(r)) => rsx! { RuleLoadPanel { report: r.clone() } },
        }
    }
}

/// GLPI's own right name for a rule type, for naming what a 403 is missing.
///
/// Read off each rule class's `$rightname` - RuleAsset.php:39 for the one this
/// install refuses - rather than derived from the type, because they do not
/// follow from it: RuleRight's right is `rule_ldap`, not `rule_right`. Unknown
/// types fall back to the type itself, which is still better than a page that
/// says a permission is missing without saying which.
pub(super) fn right_for(rule_type: &str) -> &str {
    match rule_type {
        "Asset" => "rule_asset",
        "Ticket" => "rule_ticket",
        "Change" => "rule_change",
        "Problem" => "rule_problem",
        "Right" => "rule_ldap",
        other => other,
    }
}

/// The two figures, and what makes a count the signal here.
#[component]
pub(super) fn RuleLoadPanel(report: api::RulesReport) -> Element {
    // Every collection GLPI evaluates in full, not only the ITIL three. The
    // set is the backend's and comes off the collection classes: these are
    // the ones that do not stop at the first match, so their size is a linear
    // cost. Import rules are deliberately absent - they stop, so adding them
    // here would inflate a figure that is about work actually done.
    let full: Vec<&api::RuleCollection> = ["Ticket", "Change", "Problem", "Right"]
        .iter()
        .filter_map(|t| report.collection(t))
        .collect();
    // Active only. An inactive rule is a row that fires on nothing, and
    // counting it would overstate the work this figure exists to state.
    let active: Vec<&api::RuleSummary> = full
        .iter()
        .flat_map(|c| c.rules.iter())
        .filter(|r| r.is_active)
        .collect();
    let criteria: usize = active.iter().map(|r| r.criteria).sum();
    // Named, so the figure cannot be read as being about tickets alone. Only
    // the ones that actually have an active rule - a collection contributing
    // nothing is not part of the cost.
    let carrying = full
        .iter()
        .filter(|c| c.active > 0)
        .map(|c| c.name.clone())
        .collect::<Vec<_>>()
        .join(", ");

    let import = report.collection("ImportAsset");

    rsx! {
        Panel {
            title: "What a rule chain will cost".to_string(),
            subtitle: "Counted, because nothing times it".to_string(),
            info: "Some of GLPI's rule collections are evaluated in full and the rest \
                   stop at the first match, and only the first kind has a cost that \
                   grows with the list. RuleCollection leaves stop_on_first_match false, \
                   and five collections do not override it: tickets, changes, problems, \
                   assets and authorizations. In those, every active rule is tested on \
                   every write the collection watches - a ticket create or update, an \
                   asset add or update, a login - and every match applies its actions. \
                   Each collection has its own trigger, so the figures are a per-event \
                   worst case rather than one number paid by everything. The work is \
                   spent inside the request doing the write, on top of the PHP floor the \
                   readings above measure. WHAT AT MOST MEANS. The criteria figure is a \
                   ceiling rather than a count of what runs. Rule::checkCriterias \
                   short-circuits in both directions - with AND matching it stops at the \
                   first criterion that fails, with OR matching at the first that \
                   succeeds - so a rule carrying six criteria usually tests one or two. \
                   The number is the worst case, which is the right thing to watch and \
                   the wrong thing to multiply. WHAT IT CANNOT TELL YOU is what a \
                   criterion costs. Some compare a field already in memory and are \
                   measured in microseconds; others reach for related data - both ticket \
                   rules this install ships test _locations_id_of_item, the location of \
                   the affected item, which is a lookup. Twenty criteria might be noise \
                   or might be a handful of queries, and a count cannot distinguish \
                   them. Turning this figure into milliseconds would mean inventing a \
                   cost per criterion that does not exist. WHAT IT IS FOR, then, is \
                   excluding rules as a suspect. At zero, rule processing cannot be \
                   contributing anything to the latency of a write - no measurement \
                   needed and nothing to tune. Against a floor of some twenty \
                   milliseconds of PHP before GLPI does anything at all, a small figure \
                   says look elsewhere; a figure climbing into the hundreds says look \
                   here first, and only then is it worth timing an actual create. Where \
                   a collection is refused, as the asset rules are for this account, the \
                   figure is short by whatever is active in it and says so rather than \
                   reading as a zero. WHY A COUNT AND NOT A TIMING. GLPI attributes no \
                   time to rule processing anywhere: its profiler is instrumented in 174 \
                   places and none of them is in RuleCollection, Rule or RuleTicket. The \
                   database cannot see it either, because the cost is many fast queries \
                   plus PHP rather than one slow statement. The input is the only honest \
                   instrument available. The escape hatch for a chain that does get long \
                   is a rule action rather than a setting - GLPI offers Skip remaining \
                   rules on exactly the collections that do not stop at the first match, \
                   which is the same five."
                .to_string(),

            div { class: "flex flex-wrap items-baseline gap-x-8 gap-y-2",
                div {
                    div { class: "text-2xl font-semibold", "{active.len()}" }
                    div { class: "text-xs text-base-content/60",
                        "active rules evaluated in full"
                    }
                }
                div {
                    div { class: "text-2xl font-semibold", "{criteria}" }
                    div { class: "text-xs text-base-content/60",
                        "criteria per matching event, at most"
                    }
                }
            }

            p { class: "mt-3 max-w-prose text-sm",
                if active.is_empty() {
                    "Nothing is active in any of them, so no write pays for this mechanism \
                     today. The figure is worth watching rather than reading once: it is \
                     the only warning available before the cost is felt."
                } else {
                    "Each of those rules is tested on every write its collection watches, \
                     with no stopping at the first match, so this is work the write pays \
                     before anything it asked for. Not one event either - a ticket create \
                     or update, an asset add or update, a login - each collection has its \
                     own trigger and only its own rules run."
                }
            }

            if !carrying.is_empty() {
                p { class: "mt-2 max-w-prose text-xs text-base-content/60",
                    "Carried by: {carrying}."
                }
            }

            if let Some(c) = import {
                p { class: "mt-2 max-w-prose text-sm text-base-content/70",
                    "For contrast, the {c.total} import rules do not scale this way: that \
                     collection stops at the first match, so GLPI walks it in rank order \
                     and quits as soon as one claims the submission. A long import list \
                     costs what it takes to reach the match, not the whole list."
                }
            }

            for t in report.refused.iter() {
                div { key: "{t}", class: "mt-3 alert alert-warning py-2 text-sm",
                    div {
                        span { class: "font-medium", "{t} rules are not counted above. " }
                        "GLPI answers this collection with 403 for the account this app \
                         uses: the route is there and the profile lacks READ on "
                        span { class: "font-mono text-xs", "{right_for(t)}" }
                        ". The rules exist and run on the install - "
                        if t == "Asset" {
                            "these fire on every asset add and update, which includes the \
                             inventory writes this app watches - "
                        }
                        "so this reading is short by however many of them are active. \
                         Granting that right to the API profile is what would close it; \
                         nothing here guesses the count from elsewhere."
                    }
                }
            }

            p { class: "mt-3 text-xs text-base-content/60",
                "The rules themselves, per collection and in rank order, are on "
                Link {
                    class: "link link-primary",
                    to: Route::Rules {},
                    "Rules"
                }
                "."
            }
        }
    }
}

/// The figures beside the nginx link.
///
/// The two timings rather than the version: what a reader wants to know
/// before clicking is whether the web server is costing anything, and the
/// static reading against the PHP one answers that in two numbers.
#[component]
pub(super) fn NginxLinkSummary() -> Element {
    let report = use_resource(|| async move { api::fetch_nginx().await });

    rsx! {
        match &*report.read_unchecked() {
            Some(Ok(r)) if r.running => {
                let fig = r
                    .probes
                    .iter()
                    .filter_map(|p| p.median_ms.map(|ms| format!("{} {:.1}ms", p.what, ms)))
                    .collect::<Vec<_>>()
                    .join(" \u{b7} ");
                let version = r.version.clone().unwrap_or_else(|| "running".to_string());
                rsx! {
                    span { class: "text-sm text-base-content/60", "{version} \u{b7} {fig}" }
                }
            }
            Some(Ok(_)) => rsx! {
                span { class: "text-sm text-base-content/60", "no nginx process" }
            },
            _ => rsx! {},
        }
    }
}
