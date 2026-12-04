//! The DB page: the variable tiers, and the variable editing the Maria tab shares. Split out of pages/db.rs on 2026-12-04.
use super::*;

/// What each tier is called, what it costs, and why.
///
/// Shared by the index tile and the four pages, so the sentence a reader
/// clicks and the sentence they land on cannot drift apart.
pub(super) const TIERS: [(&str, &str, &str); 4] = [
    (
        "live",
        "A statement.",
        "SET GLOBAL takes effect at once and is gone at the next restart, unless Keep \
         writes it into the file MariaDB replays with --init-file. There is no SET \
         PERSIST in MariaDB - that is MySQL 8.",
    ),
    (
        "restart",
        "A config edit and a restart.",
        "The server refuses SET GLOBAL on these and reads them at startup. On this host \
         that means a nixos-rebuild: /etc/my.cnf is a read-only store path, and mysqld runs \
         with --defaults-file, which replaces the whole config search path with that one \
         file - so a drop-in under /etc/my.cnf.d would be well-formed and never read.",
    ),
    (
        "install",
        "A dump, a re-initialised datadir, a restore.",
        "Valid values that leave the server unable to start against the data it already \
         has. Written into a file that persists, they keep it down across every restart \
         after, which is why scripts/db-restart.sh refuses them by name rather than by \
         validation - the value is not what is wrong, so nothing validates against it.",
    ),
    (
        "reports",
        "Nothing that can be paid.",
        "These report the build, the host, or the last statement. Read-only is not the \
         same as constant - warning_count moves with every statement - but no edit reaches \
         one. You change what it reports on instead.",
    ),
];

/// Subsystems whose variables are inert when their own switch is off.
///
/// (switch variable, what to call it, name prefixes). The switch is READ FROM
/// THE SAME PAYLOAD as the rows, never assumed: a server running Galera must
/// not have its 43 wsrep rows folded away because a list in here said they
/// were dormant. On this server wsrep_on, performance_schema, log_bin and
/// query_cache_type are all OFF, which is 104 of live's 497 and 60 of
/// restart's 167.
///
/// Aria and MyISAM are deliberately absent though they are just as unused
/// here. That rests on all 447 GLPI tables being InnoDB, which is a fact
/// about the schema and not about any variable on this page - nothing in
/// this payload can check it, so folding on it would be an assertion wearing
/// a measurement's clothes.
pub(super) const DORMANT: [(&str, &str, &[&str]); 4] = [
    ("wsrep_on", "Galera", &["wsrep"]),
    (
        "performance_schema",
        "performance_schema",
        &["performance_schema"],
    ),
    (
        "log_bin",
        "replication",
        &[
            "slave_",
            "master_",
            "binlog_",
            "relay_",
            "rpl_",
            "gtid_",
            "replicate_",
            "sync_binlog",
        ],
    ),
    ("query_cache_type", "the query cache", &["query_cache"]),
];

/// How the rows inside each group may be ordered.
///
/// (key, label, what it does). Editable is here because it was asked for and
/// because the column is real, but it cannot reorder anything on these four
/// pages and the control says so rather than appearing to work: a tier IS
/// the editability cut. `variable_tier` returns live if and only if the
/// server reports READ_ONLY = NO, so live is 497 rows all editable and the
/// other three are 196 rows none of which are. The page annotates the key
/// with which of the two it is looking at, so a dead control is at least an
/// informative one.
/// Everything a row's controls need from the page around them.
///
/// Grouped rather than passed one at a time: there are six, they travel
/// together to every row, and a function taking eight positional arguments
/// has call sites nobody can read. Copy, because every field already is -
/// a Signal and a Resource are handles, not the data.
#[derive(Clone, Copy)]
pub(super) struct Editing {
    pub(super) writes_enabled: bool,
    pub(super) can_persist: bool,
    pub(super) drafts: Signal<Vec<(String, String)>>,
    pub(super) pending: Signal<Option<(String, String)>>,
    pub(super) notice: Signal<Option<(String, String)>>,
    pub(super) report: Resource<Result<api::VariablesReport, api::ApiError>>,
}

/// One variable's row, with the confirm and result rows that belong under it.
///
/// `dim` is the dormant case - the subsystem this belongs to is switched off,
/// so the row is quieter. It keeps its control regardless: a dormant variable
/// is as settable as any other, and `wsrep_on` is both dormant here and one
/// of the nine that needs confirming, so the confirm row has to reach these
/// too.
pub(super) fn variable_rows(v: &api::Variable, dim: bool, show_tier: bool, ed: Editing) -> Element {
    // The search on the tiers panel reaches every tier at once, so a row
    // there has to say which one it is in - that is the panel's whole
    // subject, and without it a row with no control looks broken rather
    // than read-only. The tier pages already say it in their heading.
    let cols = if show_tier { "5" } else { "4" };
    let Editing {
        drafts,
        mut pending,
        mut notice,
        report,
        ..
    } = ed;
    let name = v.name.clone();
    let current = v.value.clone();
    rsx! {
        tr {
            key: "{v.name}",
            class: if dim { "opacity-60" } else { "" },
            if show_tier {
                td { class: "font-mono text-xs whitespace-nowrap text-base-content/60", "{v.tier}" }
            }
            td { class: "font-mono text-xs whitespace-nowrap", "{v.name}" }
            // Empty rather than absent, and left that way: a variable with no
            // global value has nothing to show, and an em dash would read as
            // the server declining to say.
            td { class: "font-mono text-xs break-all", "{v.value}" }
            td { class: "text-xs whitespace-nowrap text-base-content/60", "{v.origin}" }
            td { class: "text-xs",
                {control_cell(v, ed)}
            }
        }
        // Under the row it is about rather than in a modal: what is being
        // confirmed is this variable at this value, and a dialog would take
        // both off the screen to ask about them.
        if pending().is_some_and(|(n, _)| n == v.name) {
            tr { key: "confirm-{v.name}",
                td { class: "p-0", colspan: "{cols}",
                    div { class: "flex flex-wrap items-baseline gap-2 bg-warning/20 px-2 py-1 text-xs",
                        span { class: "font-semibold", "Setting this breaks something:" }
                        span { "{pending().map(|(_, why)| why).unwrap_or_default()}" }
                        button {
                            class: "btn btn-warning btn-xs",
                            onclick: move |_| {
                                let name = name.clone();
                                let wanted = draft_for(&drafts(), &name, &current);
                                spawn(async move {
                                    write_variable(name, wanted, true, pending, notice, report).await;
                                });
                            },
                            "Set it anyway"
                        }
                        button {
                            class: "btn btn-ghost btn-xs",
                            onclick: move |_| pending.set(None),
                            "Leave it"
                        }
                    }
                }
            }
        }
        if notice().is_some_and(|(n, _)| n == v.name) {
            tr { key: "notice-{v.name}",
                td { class: "p-0", colspan: "{cols}",
                    div { class: "flex flex-wrap items-baseline gap-2 bg-base-300 px-2 py-1 text-xs",
                        span { "{notice().map(|(_, what)| what).unwrap_or_default()}" }
                        button {
                            class: "btn btn-ghost btn-xs",
                            onclick: move |_| notice.set(None),
                            "Dismiss"
                        }
                    }
                }
            }
        }
    }
}

/// The control one row gets, or nothing where a control cannot work.
///
/// A plain function rather than a component: it needs five pieces of the
/// caller's state and gives nothing back, so props would be ceremony around
/// a block of markup. Shared by the grouped rows and the dormant ones, which
/// is the point - a dormant variable is as settable as any other, it just
/// belongs to a subsystem that is switched off, and giving it a control in
/// one place and not the other would be a distinction the server does not
/// make.
pub(super) fn control_cell(v: &api::Variable, ed: Editing) -> Element {
    let Editing {
        writes_enabled,
        can_persist,
        mut drafts,
        pending,
        notice,
        report,
    } = ed;
    if !writes_enabled || !v.settable {
        return rsx! {};
    }
    let name = v.name.clone();
    let current = v.value.clone();
    let keep_name = v.name.clone();
    let keep_current = v.value.clone();
    let kept = v.persisted.clone();
    let disagrees = v.persisted.clone().filter(|k| *k != v.value);
    let shown = draft_for(&drafts(), &v.name, &v.value);

    // One closure for both controls: a select and a text box differ in what
    // they offer, not in what they record.
    let mut remember = {
        let name = v.name.clone();
        move |typed: String| {
            let mut d = drafts.write();
            match d.iter_mut().find(|(n, _)| *n == name) {
                Some((_, slot)) => *slot = typed,
                None => d.push((name.clone(), typed)),
            }
        }
    };

    rsx! {
        div { class: "flex items-center gap-1",
            if v.options.is_empty() {
                input {
                    class: "input input-xs w-32",
                    r#type: if is_numeric(&v.kind) { "number" } else { "text" },
                    value: "{shown}",
                    oninput: move |e: Event<FormData>| remember(e.value()),
                }
            } else {
                // The server's own enum list, so the control cannot propose a
                // value the server would refuse.
                select {
                    class: "select select-xs",
                    onchange: move |e: Event<FormData>| remember(e.value()),
                    for o in v.options.iter() {
                        option { key: "{o}", value: "{o}", selected: shown == *o, "{o}" }
                    }
                }
            }
            button {
                class: "btn btn-xs",
                onclick: move |_| {
                    let name = name.clone();
                    let wanted = draft_for(&drafts(), &name, &current);
                    spawn(async move {
                        write_variable(name, wanted, false, pending, notice, report).await;
                    });
                },
                "Set"
            }
            if can_persist {
                button {
                    class: if kept.is_some() {
                        "btn btn-xs btn-active"
                    } else {
                        "btn btn-ghost btn-xs"
                    },
                    onclick: {
                        let name = keep_name.clone();
                        let current = keep_current.clone();
                        let already = kept.is_some();
                        move |_| {
                            let name = name.clone();
                            // Dropping a line needs no value; adding one
                            // keeps whatever the control is showing, which is
                            // the draft if anything has been typed.
                            let wanted = (!already)
                                .then(|| draft_for(&drafts(), &name, &current));
                            spawn(async move {
                                keep_variable(name, wanted, notice, report).await;
                            });
                        }
                    },
                    if kept.is_some() { "Kept" } else { "Keep" }
                }
            }
            // Only when they disagree, which is the whole reason the kept
            // value is carried beside the running one: this row will become
            // something else at the next start.
            if let Some(k) = disagrees {
                span { class: "text-warning whitespace-nowrap",
                    "restart \u{2192} {k}"
                }
            }
        }
    }
}

/// Keep a variable across restarts, or stop keeping it.
///
/// No confirm step even for the nine, and deliberately: a line in the startup
/// file changes nothing until the next start and can be removed again before
/// then. What needs the second look is the write that takes effect at once.
pub(super) async fn keep_variable(
    name: String,
    value: Option<String>,
    mut notice: Signal<Option<(String, String)>>,
    mut report: Resource<Result<api::VariablesReport, api::ApiError>>,
) {
    match api::persist_variable(&name, value.as_deref()).await {
        Ok(()) => {
            notice.set(Some((
                name,
                match value {
                    Some(v) => format!("Kept as {v}. The next restart will set it again."),
                    None => "No longer kept. The running server is unchanged - what \
                             changed is the next restart."
                        .to_string(),
                },
            )));
            report.restart();
        }
        Err(e) => notice.set(Some((name, e))),
    }
}

/// One write, and what it does to the three signals that report its outcome.
///
/// Out of the tree because Set and "Set it anyway" differ by one bool, and
/// two copies inline would be two places for the success path to drift.
pub(super) async fn write_variable(
    name: String,
    value: String,
    confirm: bool,
    mut pending: Signal<Option<(String, String)>>,
    mut notice: Signal<Option<(String, String)>>,
    mut report: Resource<Result<api::VariablesReport, api::ApiError>>,
) {
    match api::set_variable(&name, &value, confirm).await {
        Ok(api::SetOutcome::Done(change)) => {
            pending.set(None);
            notice.set(Some((
                name,
                if change.kept {
                    format!(
                        "The server now reports {}, and the startup file carries it, so a \
                         restart sets it again.",
                        change.value
                    )
                } else {
                    // The write happened; only the keeping did not. Saying
                    // "failed" here would describe the wrong half.
                    format!(
                        "The server now reports {}. It was NOT kept - there is no startup \
                         file configured - so the next restart undoes it.",
                        change.value
                    )
                },
            )));
            // The row's value, its origin, and the headline counting what was
            // set by someone all come from this one fetch. Re-reading is what
            // makes the page agree with the server rather than with what was
            // asked of it - they differ whenever the server rounds a value to
            // a block size.
            report.restart();
        }
        Ok(api::SetOutcome::NeedsConfirmation(why)) => {
            notice.set(None);
            pending.set(Some((name, why)));
        }
        Err(e) => {
            pending.set(None);
            notice.set(Some((name, e)));
        }
    }
}

/// Where a value came from, ranked most deliberate first.
///
/// The server's own vocabulary, not one invented here: GLOBAL_VALUE_ORIGIN
/// has exactly these five and a variable carries exactly one, whichever won.
/// SQL leads because it is both the most deliberate and the most volatile -
/// it is the only origin that does not survive a restart on its own, which
/// is the thing worth seeing first. COMPILE-TIME sorts last because it is
/// the absence of a decision rather than one.
///
/// The init file does NOT get an origin of its own: it replays SET GLOBAL
/// before any client connects, so its values arrive as SQL, indistinguishable
/// from someone typing the statement. Whether a value survives a restart is
/// answered by `persisted`, never by this.
pub(super) fn origin_rank(origin: &str) -> u8 {
    match origin {
        "SQL" => 0,
        "CONFIG" => 1,
        "COMMAND-LINE" => 2,
        "AUTO" => 3,
        // COMPILE-TIME, and anything a later MariaDB adds.
        _ => 4,
    }
}

/// What a row's control should show: whatever has been typed into it, or the
/// server's current value when nothing has.
pub(super) fn draft_for(drafts: &[(String, String)], name: &str, current: &str) -> String {
    drafts
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| current.to_string())
}

/// Whether to offer a number box or a text box.
///
/// The server's own VARIABLE_TYPE decides, and this is a presentation choice
/// only - what a value is allowed to be is checked by the backend against the
/// same column, so a text box cannot smuggle anything past it.
pub(super) fn is_numeric(kind: &str) -> bool {
    kind.contains("INT") || kind == "DOUBLE"
}

pub(super) const SORTS: [(&str, &str); 4] = [
    ("set", "set by someone"),
    ("method", "method"),
    ("name", "name"),
    ("editable", "editable"),
];

/// One page per tier: what it costs, then every variable in it.
///
/// The rows are filtered on the tier the backend assigned, not re-derived
/// here. Two lists of names in two languages would drift, and the backend's
/// is the one with tests behind it.
#[component]
pub(super) fn Vars(sub: String) -> Element {
    let report = use_resource(|| async move { api::fetch_variables().await });
    // Copy, and passed to write_variable so a successful write can re-read
    // rather than patch the row it changed.
    let mut show_dormant = use_signal(|| false);
    // "set" is the default because it is the only key that puts the few rows
    // worth finding on top. See SORTS for why "editable" is offered at all
    // when it cannot reorder anything on these four pages.
    let mut sort_by = use_signal(|| "set");
    // Which group headers are open. Every group starts closed, so the page
    // opens as an index of the taxonomy rather than as a wall of rows: with
    // 384 shown on live, whichever group sorted first used to fill the
    // screen on its own and the page read as a list of that one subject.
    // Names rather than indices, for the reason TABS gives - a reordered
    // list cannot then change which group is open.
    let mut expanded = use_signal(Vec::<String>::new);
    // Edits in progress, keyed by name. A row with no entry shows the
    // server's current value, so typing in one row cannot disturb another and
    // nothing has to be seeded for 484 rows that will never be touched.
    let drafts = use_signal(Vec::<(String, String)>::new);
    // (name, why) for a hazardous variable that has been asked for once and
    // not yet confirmed. One at a time: this is a question being put to the
    // reader, and two of them at once is two unanswered questions.
    let pending = use_signal(|| None::<(String, String)>);
    // (name, what happened) for the last write, successful or refused.
    let notice = use_signal(|| None::<(String, String)>);

    // live first, so a bare ?tab=vars lands on the cheapest tier rather than
    // on whichever name happens to sort first.
    let at = nav::VARS_SUBS
        .iter()
        .position(|(n, _)| *n == sub)
        .unwrap_or(0);
    let (name, cost, why) = TIERS[at];

    let state = match &*report.read_unchecked() {
        None => rsx! {
            div { class: "flex items-center gap-2 text-base-content/60",
                span { class: "loading loading-spinner loading-sm" }
                "Asking the server\u{2026}"
            }
        },
        Some(Err(e)) => rsx! {
            FetchError { error: e.clone() }
        },
        Some(Ok(r)) if !r.configured => rsx! {
            div { class: "alert alert-info",
                "No database connection is configured, so the server's variables cannot be "
                "read. What this page takes from GLPI's source is unaffected."
            }
        },
        Some(Ok(r)) => {
            let is_off = |switch: &str| {
                r.variables
                    .iter()
                    .find(|v| v.name == switch)
                    .is_some_and(|v| matches!(v.value.as_str(), "OFF" | "0"))
            };
            let dormant_label = |var: &str| -> Option<&'static str> {
                DORMANT
                    .iter()
                    .find(|(switch, _, prefixes)| {
                        is_off(switch) && prefixes.iter().any(|p| var.starts_with(p))
                    })
                    .map(|(_, label, _)| *label)
            };

            let mut shown: Vec<api::Variable> = Vec::new();
            let mut dormant: Vec<api::Variable> = Vec::new();
            let mut folded: Vec<&'static str> = Vec::new();
            for v in r.variables.iter().filter(|v| v.tier == name) {
                match dormant_label(&v.name) {
                    Some(label) => {
                        folded.push(label);
                        dormant.push(v.clone());
                    }
                    None => shown.push(v.clone()),
                }
            }

            let chosen = shown.iter().filter(|v| v.origin != "COMPILE-TIME").count();
            let writes_enabled = r.writes_enabled;
            let can_persist = writes_enabled && r.persist_path.is_some();
            let ed = Editing {
                writes_enabled,
                can_persist,
                drafts,
                pending,
                notice,
                report,
            };
            // Said once, above the table, rather than as 484 identical notes
            // in a column of disabled controls.
            let settable_here = shown.iter().filter(|v| v.settable).count();
            let unsettable_here = shown.len() - settable_here;

            // Grouped by what each variable is FOR - the backend's opinion,
            // carried on the row so the two never drift. The order of the
            // groups is decided below.
            //
            // Sorted WITHIN each group, so whichever key is chosen the rows
            // stay under the subject they belong to - the grouping answers
            // "where does this live", the key answers "which of these first",
            // and they are different questions. Stable in every case, so the
            // backend's order survives underneath.
            match sort_by() {
                "name" => shown.sort_by(|a, b| a.name.cmp(&b.name)),
                "method" => shown.sort_by_key(|v| origin_rank(&v.origin)),
                "editable" => shown.sort_by_key(|v| v.read_only),
                // "set", the default.
                _ => shown.sort_by_key(|v| v.origin == "COMPILE-TIME"),
            }
            // Said out loud when the key cannot reorder anything, for the same
            // reason the editable one is - but computed rather than asserted.
            // Editable is uniform by construction: the tier IS that cut. This
            // is uniform only as a fact about this server today - install and
            // reports happen to be all COMPILE-TIME, and a future MariaDB
            // that ships one of them as AUTO would make the key work without
            // anything here changing.
            let mut origins: Vec<&str> = shown.iter().map(|v| v.origin.as_str()).collect();
            origins.sort_unstable();
            origins.dedup();
            let one_origin = (origins.len() == 1).then(|| origins[0].to_string());

            let mut groups: Vec<(String, Vec<api::Variable>)> = Vec::new();
            for v in shown {
                let key = if v.group.is_empty() {
                    "Others".to_string()
                } else {
                    v.group.clone()
                };
                match groups.iter_mut().find(|(g, _)| *g == key) {
                    Some((_, rows)) => rows.push(v),
                    None => groups.push((key, vec![v])),
                }
            }
            // Two groups are pinned after the rest, for two different
            // reasons, and everything else is largest first because the
            // reader is scanning for a subject.
            //
            // Others last however big it gets: it is the absence of an
            // answer, not an answer. InnoDB second to last despite being the
            // largest group on three of the four tiers - 106 of live's 384,
            // 28 of restart's 106, 3 of install's 3 - because it is the one
            // group with a panel of its own, which cuts the same 137 seven
            // ways. Leading with it made these pages read as a list of InnoDB
            // settings and buried the eighteen groups that have no panel of
            // their own, which is the opposite of what vargroup says this cut
            // is for. The header links there rather than competing with it.
            fn rank(group: &str) -> u8 {
                match group {
                    "InnoDB" => 1,
                    "Others" => 2,
                    _ => 0,
                }
            }
            groups.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then(b.1.len().cmp(&a.1.len())));

            // The headline, so the table is evidence rather than the message.
            // The same move the settings tile makes: a page of rows that all
            // say COMPILE-TIME has told you one thing, once.
            let shown_total: usize = groups.iter().map(|(_, rows)| rows.len()).sum();
            let headline = if chosen == 0 {
                format!(
                    "Nothing in this tier was set by anyone: all {shown_total} are this \
                     build's compiled-in defaults."
                )
            } else {
                format!(
                    "{chosen} of {shown_total} were set by something other than the compiled \
                     default."
                )
            };

            let fold_summary = {
                let mut counts: Vec<(&str, usize)> = Vec::new();
                for label in &folded {
                    match counts.iter_mut().find(|(l, _)| l == label) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((label, 1)),
                    }
                }
                counts
                    .iter()
                    .map(|(l, n)| format!("{n} from {l}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };

            // All editable or none, never a mix - see SORTS. Said out loud
            // beside the key, because a control that cannot change anything
            // is worse than absent unless it explains itself.
            let editable_note = if groups
                .iter()
                .flat_map(|(_, rows)| rows.iter())
                .chain(dormant.iter())
                .all(|v| !v.read_only)
            {
                "all editable"
            } else {
                "none editable"
            };

            // Flattened to owned rows before the tree, because each header's
            // click handler has to own its group name: a handler outlives the
            // render that built it, so it cannot borrow the iteration it came
            // from.
            let open_now = expanded.read().clone();
            let rendered: Vec<(String, Vec<api::Variable>, bool)> = groups
                .into_iter()
                .map(|(group, rows)| {
                    let open = open_now.contains(&group);
                    (group, rows, open)
                })
                .collect();

            rsx! {
                p { class: "mt-3 text-sm", "{headline}" }

                div { class: "mt-2 flex flex-wrap items-baseline gap-x-2 text-sm text-base-content/70",
                    span { "Sort rows within each group by" }
                    for (key , label) in SORTS {
                        button {
                            key: "{key}",
                            class: if sort_by() == key {
                                "btn btn-ghost btn-xs font-semibold text-primary"
                            } else {
                                "btn btn-ghost btn-xs"
                            },
                            onclick: move |_| sort_by.set(key),
                            "{label}"
                        }
                    }
                    if sort_by() == "editable" {
                        span { class: "text-base-content/50",
                            "- every row in this tier is the same here: {editable_note}."
                        }
                    }
                    if sort_by() == "method" {
                        if let Some(only) = one_origin.clone() {
                            span { class: "text-base-content/50",
                                "- every row in this tier came the same way: {only}."
                            }
                        }
                    }
                }

                // Once, above the table. The alternative is 484 rows each
                // carrying the same note beside a control that is not there.
                if settable_here > 0 {
                    div { class: "mt-2 text-sm text-base-content/70",
                        if writes_enabled {
                            "{settable_here} of these can be set on the running server, "
                            "taking effect at once. "
                            if can_persist {
                                "Setting one keeps it: the value goes into the startup file "
                                "as well, so a restart sets it again. Kept drops that line "
                                "again without touching the running server."
                            } else {
                                "Nothing outlives a restart: no startup file is configured, "
                                "so there is nowhere to keep a value."
                            }
                        } else {
                            "{settable_here} of these could be set on the running server, but "
                            "writes are off in this backend. Start it with "
                            span { class: "font-mono text-xs", "GLPI_INV_VARIABLE_WRITES=1" }
                            " to turn the controls on."
                        }
                        if unsettable_here > 0 {
                            " {unsettable_here} exist per connection and have no global value, "
                            "so there is nothing server-wide to set."
                        }
                    }
                }

                if !dormant.is_empty() {
                    div { class: "mt-2 flex flex-wrap items-baseline gap-2 text-sm text-base-content/70",
                        span { "{dormant.len()} are from subsystems this server has switched off - {fold_summary}." }
                        button {
                            class: "btn btn-ghost btn-xs",
                            onclick: move |_| {
                                let was = show_dormant();
                                show_dormant.set(!was);
                            },
                            if show_dormant() { "Hide them" } else { "Show them" }
                        }
                    }
                }

                div { class: "mt-3 overflow-x-auto",
                    table { class: "table table-sm",
                        tbody {
                            for (group , rows , open) in rendered {
                                tr { key: "group-{group}",
                                    td { class: "bg-base-200 p-0", colspan: "4",
                                        div { class: "flex flex-wrap items-baseline gap-x-2 px-2",
                                            button {
                                                class: "btn btn-ghost btn-xs font-semibold",
                                                onclick: {
                                                    let name = group.clone();
                                                    move |_| {
                                                        let mut names = expanded.write();
                                                        match names.iter().position(|g| *g == name) {
                                                            Some(at) => {
                                                                names.remove(at);
                                                            }
                                                            None => names.push(name.clone()),
                                                        }
                                                    }
                                                },
                                                if open {
                                                    "\u{25be} "
                                                } else {
                                                    "\u{25b8} "
                                                }
                                                "{group}"
                                                span { class: "ml-1 font-normal text-base-content/60",
                                                    "{rows.len()}"
                                                }
                                            }
                                            // Only on InnoDB, and a pointer
                                            // rather than a second copy: the
                                            // panel it names cuts these 137
                                            // seven ways and this page is not
                                            // the place to repeat that.
                                            if group == "InnoDB" {
                                                span { class: "text-xs text-base-content/60",
                                                    "its own panel is on "
                                                    Link {
                                                        class: "link link-primary",
                                                        to: Route::Db {
                                                            tab: "maria".to_string(),
                                                            sub: "general".to_string(),
                                                        },
                                                        "Maria \u{00b7} general"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                if open {
                                    for v in rows.iter() {
                                        {variable_rows(v, false, false, ed)}
                                    }
                                }
                            }
                            if show_dormant() {
                                for v in dormant.iter() {
                                    {variable_rows(v, true, false, ed)}
                                }
                            }
                        }
                    }
                }
            }
        }
    };

    rsx! {
        Panel {
            title: name.to_string(),
            subtitle: cost.to_string(),
            info: "One of four tiers cut by what changing a variable costs. The index, with \
                   all four and the reasoning behind the cut, is the panel of the same name \
                   on Maria \u{b7} general. Three columns: the variable, what it is set to, \
                   and the server's own word for where that value came from. COMPILE-TIME \
                   means nobody set it; SQL means someone ran SET GLOBAL, so the running \
                   server and the next restart disagree. Nothing here is compared against \
                   anything - which of it matters depends on the question being asked."
                .to_string(),

            // The only way back, and that is why it is here rather than
            // implied. These four tiers have no sidebar entry on purpose -
            // Maria - general already carries the panel they belong to - so
            // nothing in the menu is lit while this page is open, and a
            // reader who arrived by clicking a tier would otherwise have to
            // guess which tab to return to.
            actions: rsx! {
                Link {
                    class: "link link-primary text-sm",
                    to: Route::Db {
                        tab: "maria".to_string(),
                        sub: "general".to_string(),
                    },
                    "\u{2190} all four tiers"
                }
            },

            p { class: "text-sm text-base-content/70", "{why}" }
            {state}
        }
    }
}
