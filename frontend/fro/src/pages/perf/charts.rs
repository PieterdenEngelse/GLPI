//! Perf: the sparkline and status-history pieces the history and PHP pages share. Split out of pages/perf.rs on 2026-12-04.
use super::*;

#[component]
pub(super) fn StatusHistoryBody(history: api::StatusHistory, numbers: Signal<bool>) -> Element {
    let span = match (history.since.as_ref(), history.until.as_ref()) {
        // What there IS, not what was asked for. A sampler started ten
        // minutes ago has ten minutes of history, and claiming a 24 hour
        // window would be the panel's one chance to mislead.
        (Some(a), Some(b)) => format!("{a} to {b}"),
        _ => "no samples in the window".to_string(),
    };

    rsx! {
        Panel {
            title: "History".to_string(),
            subtitle: format!("{} samples, {span}", history.samples),
            info: "The server's own status counters, sampled once a minute by a MariaDB \
                   EVENT and read back here. This is the only thing on this page that \
                   survives the moment it was taken. RATES, NOT TOTALS. Almost every \
                   counter MariaDB publishes is cumulative since startup, so its raw value \
                   only ever rises and says nothing about any particular minute. What is \
                   drawn is the difference between consecutive samples, per minute. The \
                   two thread counts are gauges - already a reading - and are drawn as \
                   they came. A RESTART RESETS EVERY COUNTER to zero, which makes the \
                   difference across that boundary negative. Those intervals are dropped \
                   rather than drawn as zero: no reading exists for them, and a zero would \
                   claim the server went quiet at the exact moment it was restarting. EACH \
                   PANEL HAS ITS OWN Y SCALE, topped at its own peak, so the shapes are \
                   comparable and the heights are not - a full-height line in a panel \
                   peaking at 2 is not busier than a half-height one peaking at 900. The \
                   peak is printed on each panel for that reason. WHERE IT LIVES: \
                   glpi_inv.status_samples, this app's own schema and not GLPI's, pruned \
                   to 14 days by the same event that writes it. The backend creates the \
                   schema, the table and the event at startup if they are absent and \
                   leaves existing samples alone, so a restored datadir or a new machine \
                   starts sampling on its own rather than needing SQL run by hand."
                .to_string(),
            // In the body rather than as a Panel `action`, which would park
            // it at the far right of the header. Panel's header is
            // justify-between and shared by every page, so centring it there
            // would mean centring every other panel's controls too.
            div { class: "mb-3 flex justify-center",
                button {
                    class: "btn btn-xs",
                    onclick: move |_| {
                        let mut n = numbers;
                        let was = n();
                        n.set(!was);
                    },
                    if numbers() { "Show charts" } else { "Show numbers" }
                }
            }

            if !history.missing.is_empty() {
                div { class: "mb-3 text-xs text-warning",
                    "Expected but never sampled: {history.missing.join(\", \")}. The event\u{2019}s \
                     counter list and this app\u{2019}s have drifted apart."
                }
            }

            if history.series.is_empty() {
                div { class: "text-sm text-base-content/70",
                    "The table exists but holds nothing in the last {history.hours} hours. \
                     If the sampler was only just started, the first points arrive within \
                     a minute."
                }
            } else if numbers() {
                StatusNumbers { series: history.series.clone() }
            } else {
                // Two across rather than four. The plots are twice the size
                // they were on /perf, and at four columns that would leave
                // each one narrower than before rather than larger.
                div { class: "grid gap-x-6 gap-y-5 lg:grid-cols-2",
                    for s in history.series.iter() {
                        Sparkline { key: "{s.name}", series: s.clone() }
                    }
                }
            }
        }
    }
}

/// The table behind the charts.
///
/// Not a dump of every point - that is thousands of rows nobody reads. It is
/// the figures a reader would otherwise try to get by squinting at a 56-pixel
/// panel: what it is now, what its worst was, and how much was measured.
#[component]
pub(super) fn StatusNumbers(series: Vec<api::StatusSeries>) -> Element {
    rsx! {
        div { class: "overflow-x-auto",
            table { class: "table table-xs",
                thead {
                    tr {
                        th { "counter" }
                        th { class: "text-right", "now" }
                        th { class: "text-right", "peak" }
                        th { "unit" }
                        th { "readings" }
                        th { "server name" }
                    }
                }
                tbody {
                    for s in series.iter() {
                        tr { key: "{s.name}",
                            td { "{s.label}" }
                            td { class: "text-right font-mono text-xs", "{fmt_reading(s.latest)}" }
                            td { class: "text-right font-mono text-xs", "{fmt_reading(s.peak)}" }
                            td { class: "text-xs text-base-content/60", "{s.unit}" }
                            td { class: "text-xs text-base-content/60", "{s.readings}" }
                            td { class: "font-mono text-xs text-base-content/50", "{s.name}" }
                        }
                    }
                }
            }
        }
    }
}

/// One counter's panel: a title, its current reading, and the line.
///
/// The y scale is zero to this series' own peak. Zero-based deliberately -
/// a line chart whose baseline is not zero exaggerates every wobble into a
/// cliff, and these are counters where "flat at nearly nothing" is the
/// normal and important case.
#[component]
pub(super) fn Sparkline(series: api::StatusSeries) -> Element {
    // Which point the pointer is nearest, and how wide the plot rendered.
    // The width is measured rather than assumed because the svg scales with
    // the column, and the pointer arrives in element pixels.
    let mut at = use_signal(|| None::<usize>);
    let mut width = use_signal(|| 0.0_f64);

    // Twice the plot these started at. W is only the coordinate space - the
    // svg stretches to its column either way - but H is real pixels, and it
    // is the one that decides whether a change of a few per cent in a
    // counter is a visible wiggle or a flat line.
    const W: f64 = 480.0;
    const H: f64 = 112.0;

    let n = series.points.len();
    // A single point is a reading, not a trend: one point draws no line, so
    // it is drawn as a dot and says so rather than rendering an empty box.
    let top = if series.peak > 0.0 { series.peak } else { 1.0 };

    let x_at = |i: usize| -> f64 {
        if n <= 1 {
            W / 2.0
        } else {
            i as f64 * W / (n - 1) as f64
        }
    };
    let y_at = |v: f64| -> f64 { H - (v / top).clamp(0.0, 1.0) * (H - 2.0) - 1.0 };

    let path = series
        .points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            format!(
                "{}{:.2} {:.2}",
                if i == 0 { "M" } else { "L" },
                x_at(i),
                y_at(p.value)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");

    // The x axis's end ticks, formatted as a PAIR - see axis_ticks for why
    // neither can be formatted without looking at the other.
    let (first_at, last_at) = axis_ticks(
        series.points.first().map(|p| p.at.as_str()).unwrap_or(""),
        series.points.last().map(|p| p.at.as_str()).unwrap_or(""),
    );

    let hovered = at().and_then(|i| series.points.get(i).map(|p| (i, p.clone())));
    // The hovered reading replaces the current one in the header rather than
    // appearing beside it: two numbers in a 240px panel is the thing that
    // makes a sparkline unreadable.
    let (shown_value, shown_when) = match &hovered {
        Some((_, p)) => (p.value, Some(p.at.clone())),
        None => (series.latest, None),
    };

    rsx! {
        div { class: "min-w-0",
            div { class: "flex items-baseline justify-between gap-2",
                div { class: "flex min-w-0 items-center gap-1.5",
                    span { class: "truncate text-[1.17rem] font-medium leading-tight text-base-content/80", "{series.label}" }
                    // Per panel, because the thing a reader needs explained
                    // is this counter - what it counts, and when a rise in
                    // it means anything. One button on the panel above
                    // would have to carry sixteen answers.
                    match &series.note {
                        Some(note) => rsx! {
                            InfoButton {
                                title: series.label.clone(),
                                // One body, no tab strip. The project's rule
                                // (scripts/check-info-tabs.py) is that a
                                // section hides text the reader could
                                // already see; paragraphs split on a blank
                                // line and show unclicked.
                                body: format!(
                                    "{note}\n\nThe server calls this {}, and the line is {}. \
                                     Where it is a counter it is drawn as the difference \
                                     between consecutive samples rather than the raw total, \
                                     which only ever rises. The y axis runs from zero to this \
                                     counter\u{2019}s own peak in the window, so shapes are \
                                     comparable between panels and heights are not.",
                                    series.name,
                                    series.unit,
                                ),
                            }
                        },
                        // Not a silent omission: a counter arriving from a
                        // backend this build has no note for is a drift
                        // between the two lists, and saying nothing would
                        // hide it.
                        None => rsx! {
                            span {
                                class: "text-xs text-warning",
                                title: "This build has no note on this counter.",
                                "?"
                            }
                        },
                    }
                }
                span { class: "font-mono text-[1.17rem] leading-tight text-base-content", "{fmt_reading(shown_value)}" }
            }
            // The hover readout. The peak used to sit here and is now the
            // y axis's top tick, where a reader looking for the scale will
            // actually look for it.
            //
            // THE PANEL'S TYPE SCALE, all four sizes arbitrary values rather
            // than Tailwind steps, because what matters is the ratios
            // between them and the steps do not land on them:
            //
            //   1.17rem  counter name, current value   (was 0.875)
            //   0.87rem  this hover readout            (was 0.65)
            //   0.8rem   y axis name, ticks, x axis    (was 0.6)
            //
            // The smallest were doubled first, which left them larger than
            // the name and the value and inverted the panel - the ticks
            // read as the headline and the counter as the caption. The name
            // and value are scaled by the same factor to put that back, so
            // the three ranks hold the 1.35 : 1.0 : 0.92 relation they had
            // at the original size. Change one and the others have to move -
            // which is why the later pass that took a third off did it to
            // all three at once (x2/3, rounded to 2dp), leaving the ratios
            // intact and the whole panel at 1.33x where it started.
            div { class: "mb-1 truncate text-[0.87rem] text-base-content/50",
                match &shown_when {
                    Some(w) => w.clone(),
                    None => "latest".to_string(),
                }
            }

            div { class: "flex items-stretch gap-1",
                // Y AXIS NAME. Rotated so it reads bottom-to-top, which is
                // the convention for a vertical axis title. In HTML and not
                // in the svg: preserveAspectRatio is none, so the plot
                // scales x and y by different factors and any text inside
                // it would be stretched by whatever the column width
                // happens to be. Strokes survive that via
                // non-scaling-stroke; glyphs have no equivalent.
                div {
                    class: "flex shrink-0 items-center [writing-mode:vertical-rl] rotate-180 text-[0.8rem] leading-none text-base-content/50",
                    "{series.unit}"
                }
                // Y AXIS TICKS. Two, at the ends of the scale, because the
                // scale is zero-based and topped at this series' own peak -
                // so those two numbers describe it completely and anything
                // between them is arithmetic the reader can do.
                div {
                    class: "flex shrink-0 flex-col justify-between text-right text-[0.8rem] leading-none text-base-content/40 tabular-nums",
                    style: "height: {H}px",
                    span { "{fmt_reading(series.peak)}" }
                    span { "0" }
                }

                div { class: "min-w-0 flex-1",
                    svg {
                        class: "w-full",
                        height: "{H}",
                        view_box: "0 0 {W} {H}",
                        preserve_aspect_ratio: "none",
                        onmounted: move |e| async move {
                            if let Ok(r) = e.get_client_rect().await {
                                width.set(r.size.width);
                            }
                        },
                        onmousemove: move |e| {
                            let w = width();
                            if w <= 0.0 || n == 0 {
                                return;
                            }
                            let frac = (e.element_coordinates().x / w).clamp(0.0, 1.0);
                            at.set(Some(((frac * (n.saturating_sub(1)) as f64).round() as usize).min(n - 1)));
                        },
                        onmouseleave: move |_| at.set(None),

                        // Baseline only. One hairline, one step off the surface - a
                        // grid behind a 56px panel is noise, and the peak is printed
                        // above instead.
                        line {
                            x1: "0",
                            y1: "{H - 1.0}",
                            x2: "{W}",
                            y2: "{H - 1.0}",
                            stroke: "var(--viz-grid)",
                            stroke_width: "1",
                            // The svg scales non-uniformly to fill its column, which
                            // would stretch strokes with it. This keeps every stroke
                            // at its stated width in screen pixels.
                            vector_effect: "non-scaling-stroke",
                        }

                        // One point is a reading, not a trend: there is no line to
                        // draw, and the end marker below is the whole chart.
                        if n > 1 {
                            path {
                                d: "{path}",
                                fill: "none",
                                stroke: "var(--viz-line)",
                                stroke_width: "2",
                                stroke_linejoin: "round",
                                stroke_linecap: "round",
                                vector_effect: "non-scaling-stroke",
                            }
                        }

                        // Markers are vertical TICKS, not dots, and that is forced
                        // by the scaling. preserveAspectRatio is none so the plot
                        // fills whatever column it lands in, which scales x and y by
                        // different factors - and under that, a circle renders as an
                        // ellipse whose eccentricity depends on the viewport. A
                        // vertical segment has no horizontal extent to distort, and
                        // non-scaling-stroke holds its width at 2px, so it is the
                        // one marker shape that is the same in every column width.
                        if let Some(p) = series.points.last() {
                            line {
                                x1: "{x_at(n - 1):.2}",
                                y1: "{(y_at(p.value) - 3.0).max(0.0):.2}",
                                x2: "{x_at(n - 1):.2}",
                                y2: "{(y_at(p.value) + 3.0).min(H):.2}",
                                stroke: "var(--viz-line)",
                                stroke_width: "3",
                                stroke_linecap: "round",
                                vector_effect: "non-scaling-stroke",
                            }
                        }

                        if let Some((i, p)) = &hovered {
                            // Crosshair first, so the value tick sits on top of it.
                            line {
                                x1: "{x_at(*i):.2}",
                                y1: "0",
                                x2: "{x_at(*i):.2}",
                                y2: "{H}",
                                stroke: "var(--viz-grid)",
                                stroke_width: "1",
                                vector_effect: "non-scaling-stroke",
                            }
                            line {
                                x1: "{x_at(*i):.2}",
                                y1: "{(y_at(p.value) - 4.0).max(0.0):.2}",
                                x2: "{x_at(*i):.2}",
                                y2: "{(y_at(p.value) + 4.0).min(H):.2}",
                                stroke: "var(--viz-line)",
                                stroke_width: "4",
                                stroke_linecap: "round",
                                vector_effect: "non-scaling-stroke",
                            }
                        }
                    }
                }
            }

            // X AXIS: its two ticks are the ends of the window, and its
            // name sits between them.
            div {
                class: "mt-0.5 flex items-baseline justify-between gap-1 text-[0.8rem] leading-none text-base-content/40 tabular-nums",
                span { "{first_at}" }
                span { class: "text-base-content/50", "time" }
                span { "{last_at}" }
            }
        }
    }
}

/// The two x-axis tick labels, from the first and last stamps.
///
/// A PAIR, because neither can be formatted correctly on its own. These were
/// clock time only, on the reasoning that the date was already in the panel
/// header and repeating it in every column bought nothing. That is wrong for
/// the window this draws: 24 hours rolling crosses midnight nearly always,
/// so a span of 2026-11-21 05:49 to 2026-11-22 05:24 rendered as
/// "05:49 ... 05:24" - twenty-five minutes BACKWARDS, on an axis running a
/// full day forwards. It read as a broken plot and was a broken label.
///
/// So the date appears whenever the two ends fall on different days, and on
/// BOTH ticks when it appears: one labelled "11-21 18:48" beside a bare
/// "05:24" moves the ambiguity rather than removing it.
///
/// Sliced rather than parsed - the backend writes these in a fixed format and
/// the only thing wanted is a substring. Anything not that shape comes back
/// whole, so a changed format shows up as an over-long tick rather than as a
/// blank axis.
pub(super) fn axis_ticks(first: &str, last: &str) -> (String, String) {
    let same_day = match (first.get(..10), last.get(..10)) {
        (Some(a), Some(b)) => a == b,
        // One of them is not a stamp this understands. Show everything
        // rather than guess which part is safe to drop.
        _ => false,
    };
    (tick(first, same_day), tick(last, same_day))
}

/// One tick: `HH:MM`, or `MM-DD HH:MM` when the window spans more than a day.
pub(super) fn tick(at: &str, same_day: bool) -> String {
    let (Some(date), Some(time)) = (at.get(5..10), at.get(11..16)) else {
        return at.to_string();
    };
    if same_day {
        time.to_string()
    } else {
        format!("{date} {time}")
    }
}

/// A reading, at a width a 240px panel can hold.
///
/// Counters here span "0.02 queries a minute" to "thousands of buffer pool
/// reads", and a fixed number of decimals is unreadable at one end or lossy
/// at the other.
pub(super) fn fmt_reading(v: f64) -> String {
    if v >= 1000.0 {
        format!("{:.0}", v)
    } else if v >= 10.0 {
        format!("{:.1}", v)
    } else if v > 0.0 {
        format!("{:.2}", v)
    } else {
        "0".to_string()
    }
}
