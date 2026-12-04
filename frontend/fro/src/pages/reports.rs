//! Compose a GLPI report from dropdowns.
//!
//! GLPI has no UI for authoring a report: `Report::getReports()` builds that
//! menu from PHP plus a plugin hook, with no table behind it. The `swcat`
//! plugin adds one — definitions are rows, one parameterised renderer serves
//! them all, and the plugin rebuilds its Tools > Reports menu from the table on
//! every request. So a definition saved here is a GLPI report immediately: no
//! plugin file, and on this host no `nixos-rebuild`, because nothing new has to
//! land in /nix/store.
//!
//! What is NOT here, deliberately: a preview of the figures. Previewing means
//! reimplementing the plugin's aggregation in Rust, and two engines that
//! disagree are worse than one engine and a link. The saved report links out to
//! GLPI instead, where the numbers come from the renderer that produces them.
use crate::api::{self, ReportDef, ReportList};
use crate::components::{FetchError, InfoButton, Panel};
use dioxus::prelude::*;

/// Fields offered in the group-by list.
///
/// A short curated list rather than every foreign key GLPI has: these are the
/// ones that carry across most item types and mean something when counted.
/// They are suggestions on a free-text input, not a ceiling: the backend
/// accepts any `*_id`, and the plugin reports an unknown one clearly when the
/// report is opened.
const GROUP_FIELDS: &[(&str, &str)] = &[
    ("locations_id", "Location (tree)"),
    ("states_id", "Status (tree)"),
    ("manufacturers_id", "Manufacturer"),
    ("entities_id", "Entity (tree)"),
    ("groups_id", "Group (tree)"),
    ("users_id", "User"),
    ("softwarecategories_id", "Software category (tree)"),
    ("computertypes_id", "Computer type"),
];

/// Item types offered for the "limit to" list.
///
/// Exactly the plugin's `SWCAT_CI_TYPES` (glpi-plugins/swcat/inc/group_data.php),
/// in its order: a type it does not know is ignored there, and a type it knows
/// but this list leaves out could not be picked on its own. Change the two
/// together. Leaving the selection empty means every type that carries the
/// chosen field, which is the useful default.
/// Owner types that can be counted through a link table.
///
/// These carry no grouped field of their own — a contract is not "in" a
/// location — so each is counted under the value of the items it links to,
/// in a second table. The list is exactly what the plugin knows how to join;
/// unlike the group-by field there is no free-text escape, because each one
/// needs its link table and foreign key named in the plugin.
const RELATION_TYPES: &[&str] = &["Contract", "Certificate", "SoftwareLicense"];

const ITEM_TYPES: &[&str] = &[
    "Computer",
    "NetworkEquipment",
    "Printer",
    "Monitor",
    "Phone",
    "Peripheral",
    "Rack",
    "Enclosure",
    "PDU",
    "PassiveDCEquipment",
    "Certificate",
    "Contract",
    "SoftwareLicense",
    "Software",
    "Appliance",
    "DatabaseInstance",
    "Line",
    "Unmanaged",
];

#[component]
pub fn Reports() -> Element {
    let mut list = use_resource(|| async move { api::fetch_reports().await });
    // The definition being edited, if any. Owned here because the list sets
    // it and the form reads it.
    let editing = use_signal(|| Option::<ReportDef>::None);

    rsx! {
        match &*list.read_unchecked() {
            Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
            Some(Ok(r)) => rsx! {
                Saved { list: r.clone(), editing, on_change: move |_| list.restart() }
                if r.writes_enabled {
                    Builder { editing, on_saved: move |_| list.restart() }
                } else {
                    div { class: "mt-4 rounded-box border border-base-300 bg-base-200 p-4",
                        p { class: "text-sm font-medium", "Read-only backend." }
                        p { class: "mt-2 text-sm text-base-content/70",
                            "Definitions can be listed but not saved or deleted. Start the "
                            "backend with "
                            code { class: "text-xs", "GLPI_INV_REPORT_WRITES=1" }
                            " to enable the form. It is a separate flag from the other write "
                            "permissions on purpose - it admits rows in the plugin's own "
                            "table and nothing else."
                        }
                    }
                }
            },
            None => rsx! { div { class: "text-base-content/60", "Loading…" } },
        }
        div { class: "mt-6", SqlReports {} }
    }
}

/// Saved SQL reports: write a SELECT, preview it, save it as a GLPI report.
///
/// The query runs in GLPI through the swcat plugin's `report/sql.php`, as
/// GLPI's database account, and is held there to one read-only SELECT; the
/// backend applies the same rules to the preview and refuses to save what
/// the plugin would refuse to run (backend/src/glpi/sql_reports.rs).
#[component]
fn SqlReports() -> Element {
    let mut list = use_resource(|| async move { api::fetch_sql_reports().await });
    let mut editing = use_signal(|| Option::<i64>::None);
    let mut name = use_signal(String::new);
    let mut comment = use_signal(String::new);
    let mut query = use_signal(String::new);
    let mut active = use_signal(|| true);
    let mut preview = use_signal(|| Option::<Result<api::SqlPreview, String>>::None);
    let mut message = use_signal(|| Option::<Result<String, String>>::None);
    let mut busy = use_signal(|| false);

    let mut clear = move || {
        editing.set(None);
        name.set(String::new());
        comment.set(String::new());
        query.set(String::new());
        active.set(true);
        preview.set(None);
        message.set(None);
    };

    let run_preview = move |_| {
        busy.set(true);
        message.set(None);
        spawn(async move {
            preview.set(Some(api::preview_sql(&query()).await));
            busy.set(false);
        });
    };

    let save = move |_| {
        busy.set(true);
        message.set(None);
        spawn(async move {
            let r = api::save_sql_report(editing(), &name(), &query(), &comment(), active()).await;
            match r {
                Ok(()) => {
                    message.set(Some(Ok(if editing().is_some() {
                        "Saved.".into()
                    } else {
                        "Saved: it is now under Tools > Reports in GLPI.".into()
                    })));
                    list.restart();
                }
                Err(e) => message.set(Some(Err(e))),
            }
            busy.set(false);
        });
    };

    let data = list.read_unchecked().clone();
    let (writes, present, cap) = match &data {
        Some(Ok(l)) => (
            l.writes_enabled,
            l.table_present,
            l.preview_rows.unwrap_or(200),
        ),
        _ => (false, false, 200),
    };

    rsx! {
        Panel {
            title: "SQL reports".to_string(),
            subtitle: "A read-only SELECT, published in GLPI under Tools > Reports".to_string(),
            info: "Each saved query becomes its own entry under Tools > Reports in GLPI, rendered \
                   by the swcat plugin as a table. It runs as GLPI's database account, so it is \
                   held to one read-only statement on both sides: it must start with SELECT or \
                   WITH, may not contain a second statement, INTO, FOR UPDATE, LOCK IN SHARE \
                   MODE, LOAD_FILE or an executable comment, and runs inside a READ ONLY \
                   transaction, then is rolled back. There is no time limit: a slow query runs to the end. Both checks are needed: \
                   DDL commits implicitly and would get past the transaction alone. The rows are \
                   NOT filtered by entity or profile the way GLPI's own lists are - anyone who can \
                   open Tools > Reports sees all of them, and the report page says so."
                .to_string(),

            match &data {
                None => rsx! { div { class: "text-base-content/60", "Loading…" } },
                Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                Some(Ok(l)) => rsx! {
                    if !l.table_present {
                        div { class: "mb-3 rounded border border-warning/40 bg-warning/10 p-3 text-sm",
                            "The swcat plugin has not created its SQL reports table yet. Deploy the "
                            "updated plugin and open any GLPI page once; until then you can preview "
                            "queries here but not save them."
                        }
                    } else if l.reports.is_empty() {
                        div { class: "mb-3 text-sm text-base-content/60", "No SQL reports saved yet." }
                    } else {
                        div { class: "mb-4 overflow-x-auto",
                            table { class: "table table-sm",
                                thead { tr { th { "Name" } th { "State" } th { "Changed" } th { "Last run in GLPI" } if writes { th {} } } }
                                tbody {
                                    for r in l.reports.iter().cloned() {
                                        tr { key: "{r.id}",
                                            td { class: "font-medium",
                                                if let Some(href) = crate::glpi_link::link(&format!("plugins/swcat/report/sql.php?id={}", r.id)) {
                                                    a { class: "link link-primary", href: "{href}", target: "_blank", rel: "noopener", title: "Open this report in GLPI", "{r.name}" }
                                                } else {
                                                    "{r.name}"
                                                }
                                                if let Some(c) = r.comment.clone() {
                                                    div { class: "text-xs font-normal text-base-content/60", "{c}" }
                                                }
                                            }
                                            td {
                                                if r.is_active {
                                                    span { class: "badge badge-sm badge-success", "in GLPI" }
                                                } else {
                                                    span { class: "badge badge-sm", "inactive" }
                                                }
                                            }
                                            td { class: "text-xs text-base-content/60", {r.date_mod.clone().unwrap_or_default()} }
                                            td { class: "text-xs",
                                                match (r.last_run.clone(), r.last_error.clone()) {
                                                    (None, _) => rsx! { span { class: "text-base-content/50", "never" } },
                                                    (Some(when), Some(err)) => rsx! {
                                                        span { class: "text-base-content/70", "{when} " }
                                                        span { class: "badge badge-error badge-sm", title: "{err}", "failed" }
                                                    },
                                                    (Some(when), None) => rsx! {
                                                        span { class: "text-base-content/70", "{when}" }
                                                        div { class: "text-base-content/60",
                                                            {format!("{} rows · {} ms", r.last_rows.unwrap_or(0), r.last_ms.unwrap_or(0))}
                                                        }
                                                    },
                                                }
                                            }
                                            if writes {
                                                td { class: "whitespace-nowrap text-right",
                                                    button {
                                                        class: "btn btn-ghost btn-xs",
                                                        onclick: {
                                                            let r = r.clone();
                                                            move |_| {
                                                                editing.set(Some(r.id));
                                                                name.set(r.name.clone());
                                                                comment.set(r.comment.clone().unwrap_or_default());
                                                                query.set(r.query.clone());
                                                                active.set(r.is_active);
                                                                preview.set(None);
                                                                message.set(None);
                                                            }
                                                        },
                                                        "Edit"
                                                    }
                                                    button {
                                                        class: "btn btn-ghost btn-xs text-error",
                                                        onclick: move |_| {
                                                            let id = r.id;
                                                            spawn(async move {
                                                                match api::delete_sql_report(id).await {
                                                                    Ok(()) => {
                                                                        if editing() == Some(id) { clear(); }
                                                                        list.restart();
                                                                    }
                                                                    Err(e) => message.set(Some(Err(e))),
                                                                }
                                                            });
                                                        },
                                                        "Delete"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
            }

            // The graphical builder writes into the SQL box and previews it.
            QueryBuilder {
                on_sql: move |sql: String| {
                    query.set(sql);
                    busy.set(true);
                    message.set(None);
                    spawn(async move {
                        preview.set(Some(api::preview_sql(&query()).await));
                        busy.set(false);
                    });
                },
            }
            // The editor. Preview works without the write flag: it writes nothing.
            div { class: "grid gap-3 md:grid-cols-2",
                label { class: "form-control",
                    span { class: "label-text text-sm", "Name" }
                    input {
                        class: "input input-bordered input-sm",
                        r#type: "text",
                        maxlength: "255",
                        placeholder: "e.g. Computers per location",
                        value: "{name}",
                        oninput: move |e| name.set(e.value()),
                    }
                }
                label { class: "form-control",
                    span { class: "label-text text-sm", "Description (optional, shown above the table in GLPI)" }
                    input {
                        class: "input input-bordered input-sm",
                        r#type: "text",
                        value: "{comment}",
                        oninput: move |e| comment.set(e.value()),
                    }
                }
            }
            label { class: "form-control mt-3",
                span { class: "label-text text-sm", "Query" }
                textarea {
                    class: "textarea textarea-bordered font-mono text-sm leading-relaxed",
                    rows: "10",
                    spellcheck: "false",
                    placeholder: "SELECT l.completename AS location, COUNT(*) AS computers\nFROM glpi_computers c\nLEFT JOIN glpi_locations l ON l.id = c.locations_id\nWHERE c.is_deleted = 0 AND c.is_template = 0\nGROUP BY l.completename\nORDER BY computers DESC",
                    value: "{query}",
                    oninput: move |e| query.set(e.value()),
                }
                span { class: "label-text-alt mt-1 text-base-content/60",
                    "One SELECT (or WITH … SELECT). Runs read-only, with no time limit; the preview shows up to {cap} rows, GLPI up to 5000."
                }
            }
            div { class: "mt-3 flex flex-wrap items-center gap-2",
                button {
                    class: "btn btn-sm",
                    disabled: busy() || query().trim().is_empty(),
                    onclick: run_preview,
                    "Preview"
                }
                if writes {
                    label { class: "label cursor-pointer gap-2",
                        input { r#type: "checkbox", class: "checkbox checkbox-sm", checked: active(), onchange: move |e| active.set(e.checked()) }
                        span { class: "label-text text-sm", "Show in GLPI" }
                    }
                    button {
                        class: "btn btn-primary btn-sm",
                        disabled: busy() || !present || name().trim().is_empty() || query().trim().is_empty(),
                        onclick: save,
                        if editing().is_some() { "Save changes" } else { "Save as report" }
                    }
                    if editing().is_some() || !query().is_empty() {
                        button { class: "btn btn-ghost btn-sm", onclick: move |_| clear(), "New" }
                    }
                } else {
                    span { class: "text-xs text-base-content/60",
                        "Saving is off: start the backend with "
                        code { "GLPI_INV_SQL_REPORT_WRITES=1" }
                        "."
                    }
                }
                if busy() { span { class: "loading loading-spinner loading-sm" } }
            }
            match message() {
                Some(Ok(m)) => rsx! { div { class: "mt-3 text-sm text-success", "{m}" } },
                Some(Err(e)) => rsx! { div { class: "mt-3 rounded border border-error/40 bg-error/10 p-3 text-sm text-error", "{e}" } },
                None => rsx! {},
            }
            match preview() {
                Some(Err(e)) => rsx! { div { class: "mt-3 rounded border border-error/40 bg-error/10 p-3 font-mono text-xs text-error", "{e}" } },
                Some(Ok(p)) => rsx! {
                    div { class: "mt-4",
                        div { class: "mb-2 text-sm text-base-content/70",
                            "{p.rows.len()} row(s)"
                            if let Some(ms) = p.ms { " · {ms} ms" }
                            if p.truncated { " · preview stops at {cap} rows" }
                        }
                        if p.rows.is_empty() {
                            div { class: "text-sm text-base-content/60", "The query ran and returned no rows." }
                        } else {
                            div { class: "max-h-96 overflow-auto rounded border border-base-300",
                                table { class: "table table-xs table-pin-rows",
                                    thead { tr { for c in p.columns.iter() { th { "{c}" } } } }
                                    tbody {
                                        for row in p.rows.iter() {
                                            tr {
                                                for v in row.iter() {
                                                    match v {
                                                        Some(v) => rsx! { td { class: "font-mono", "{v}" } },
                                                        None => rsx! { td { class: "font-mono text-base-content/40", "NULL" } },
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                None => rsx! {},
            }
        }
    }
}

#[component]
fn Saved(
    list: ReportList,
    mut editing: Signal<Option<ReportDef>>,
    on_change: EventHandler<()>,
) -> Element {
    let mut error = use_signal(|| Option::<String>::None);

    rsx! {
        Panel {
            title: "Saved reports".to_string(),
            subtitle: "Each one is an entry in GLPI under Tools > Reports".to_string(),
            beside_title: rsx! {
                a {
                    class: "link link-primary text-sm",
                    href: "https://glpi-developer-documentation.readthedocs.io/en/master/devapi/database/dbmodel.html",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    "DevDocu"
                }
            },
            info: "A GLPI report is normally a PHP file. These are rows instead: the swcat \
                   plugin reads this table on every request and rebuilds its part of the \
                   Tools > Reports menu from it, so saving one here publishes it to GLPI \
                   with no deployment at all. Deleting one removes the menu entry the same \
                   way."
                .to_string(),

            if let Some(e) = error() {
                div { class: "mb-3 rounded border border-error/40 bg-error/10 p-3 text-sm text-error",
                    "{e}"
                }
            }

            if list.definitions.is_empty() {
                div { class: "text-base-content/60",
                    "No definitions yet. Nothing is wrong - the table is empty, or the swcat "
                    "plugin has not been installed in GLPI. The two look the same from here."
                }
            } else {
                div { class: "overflow-x-auto",
                    table { class: "table table-sm",
                        thead {
                            tr {
                                th { "Name" }
                                th { "Grouped by" }
                                th {
                                    div { class: "flex items-center gap-1",
                                        "Rollup"
                                        InfoButton {
                                            title: "Rollup".to_string(),
                                            body: "Whether this report aggregates a tree field to \
                                                   the top of its tree.\n\n\
                                                   \"to root\" means an item several levels down - \
                                                   say \"Local > EMEA > Amsterdam > Rack 3\" - is \
                                                   counted under \"Local\", so the report has a \
                                                   handful of columns whatever the tree looks \
                                                   like. A dash means each node is counted on its \
                                                   own, so there are as many columns as there are \
                                                   nodes in use.\n\n\
                                                   A dash also appears when the definition asked \
                                                   for rollup on a field that is not a tree. \
                                                   Manufacturer has no root to aggregate to, so \
                                                   the setting is stored, ignored, and reported as \
                                                   ignored on the report itself - it is not \
                                                   silently flattened."
                                                .to_string(),
                                        }
                                    }
                                }
                                th { "Limited to" }
                                th { "Linked" }
                                th { "Filters" }
                                th { "" }
                            }
                        }
                        tbody {
                            for d in list.definitions.iter().cloned() {
                                tr { key: "{d.id}",
                                    td { class: "font-medium",
                                        // The name opens the report in GLPI. None
                                        // until the health response carries GLPI's
                                        // address, and the rule everywhere here is
                                        // to render no link rather than a broken one.
                                        if let Some(href) = crate::glpi_link::link(
                                            &format!("plugins/swcat/report/builder.php?id={}", d.id)
                                        ) {
                                            a {
                                                class: "link link-primary",
                                                href: "{href}",
                                                target: "_blank",
                                                rel: "noopener",
                                                title: "Open this report in GLPI",
                                                "{d.name}"
                                            }
                                        } else {
                                            "{d.name}"
                                        }
                                    }
                                    td { class: "font-mono text-xs", "{d.group_by}" }
                                    td {
                                        if d.rollup {
                                            span { class: "badge badge-sm", "to root" }
                                        } else {
                                            span { class: "text-base-content/50", "—" }
                                        }
                                    }
                                    td { class: "text-xs text-base-content/70",
                                        match &d.itemtypes {
                                            Some(v) if !v.is_empty() => v.join(", "),
                                            _ => "every type with the field".to_string(),
                                        }
                                    }
                                    td { class: "text-xs text-base-content/70",
                                        match &d.relations {
                                            Some(v) if !v.is_empty() => v.join(", "),
                                            _ => "—".to_string(),
                                        }
                                    }
                                    td { class: "font-mono text-xs text-base-content/70",
                                        match &d.filters {
                                            Some(m) if !m.is_empty() => m
                                                .iter()
                                                .map(|(k, v)| format!("{k}={v}"))
                                                .collect::<Vec<_>>()
                                                .join(", "),
                                            _ => "—".to_string(),
                                        }
                                    }
                                    td { class: "whitespace-nowrap text-right",
                                        if list.writes_enabled {
                                            button {
                                                class: "btn btn-ghost btn-xs",
                                                onclick: {
                                                    let d = d.clone();
                                                    move |_| editing.set(Some(d.clone()))
                                                },
                                                "Edit"
                                            }
                                            button {
                                                class: "btn btn-ghost btn-xs text-error",
                                                onclick: move |_| {
                                                    let id = d.id;
                                                    async move {
                                                        match api::delete_report(id).await {
                                                            Ok(()) => { error.set(None); on_change.call(()); }
                                                            Err(e) => error.set(Some(e)),
                                                        }
                                                    }
                                                },
                                                "Delete"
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
}

#[component]
fn Builder(mut editing: Signal<Option<ReportDef>>, on_saved: EventHandler<()>) -> Element {
    let mut name = use_signal(String::new);
    let mut group_by = use_signal(|| "locations_id".to_string());
    let mut rollup = use_signal(|| true);
    let mut chosen = use_signal(Vec::<String>::new);
    let mut relations = use_signal(Vec::<String>::new);
    // Rows rather than a map while editing, so a half-typed row with no
    // column yet can exist. Blank rows are dropped on save.
    let mut filters = use_signal(Vec::<(String, String)>::new);
    let mut error = use_signal(|| Option::<String>::None);
    let mut saved = use_signal(|| false);

    // Every field back to a new report's defaults. Leaving Group by and the
    // rollup tick behind meant the next report silently inherited them, and
    // a form that looks blank but is not is worse than one that forgets
    // something useful.
    let mut reset = move || {
        name.set(String::new());
        chosen.set(Vec::new());
        relations.set(Vec::new());
        filters.set(Vec::new());
        group_by.set("locations_id".to_string());
        rollup.set(true);
    };

    // Clicking Edit in the list loads that definition into the form.
    use_effect(move || {
        if let Some(d) = editing() {
            name.set(d.name.clone());
            group_by.set(d.group_by.clone());
            rollup.set(d.rollup);
            chosen.set(d.itemtypes.clone().unwrap_or_default());
            relations.set(d.relations.clone().unwrap_or_default());
            filters.set(d.filters.clone().unwrap_or_default().into_iter().collect());
            error.set(None);
            saved.set(false);
        }
    });

    rsx! {
        Panel {
            title: match editing() {
                Some(d) => format!("Edit report: {}", d.name),
                None => "New report".to_string(),
            },
            subtitle: "A name, a field, and what to count".to_string(),
            info: "Grouping by a tree field with rollup on is the case worth understanding: \
                   an item placed several levels down counts under the top of its tree, which \
                   is something GLPI's own dashboard cards cannot do - they match an exact \
                   node, so filtering a card to a root shows nothing while the items sit on \
                   its descendants. Rollup on a flat field is ignored, and the report says so \
                   rather than pretending."
                .to_string(),

            if let Some(e) = error() {
                div { class: "mb-3 rounded border border-error/40 bg-error/10 p-3 text-sm text-error",
                    "{e}"
                }
            }
            if saved() {
                div { class: "mb-3 rounded border border-success/40 bg-success/10 p-3 text-sm",
                    "Saved. It is in GLPI's Tools > Reports menu, and in the list above - "
                    "its name opens it."
                }
            }

            div { class: "grid gap-4 sm:grid-cols-2",
                label { class: "form-control",
                    div { class: "label", span { class: "label-text", "Name" } }
                    input {
                        class: "input input-sm input-bordered",
                        placeholder: "Assets by location",
                        value: "{name}",
                        oninput: move |e| { name.set(e.value()); saved.set(false); },
                    }
                    div { class: "label",
                        span { class: "label-text-alt text-base-content/60",
                            "What appears in the GLPI menu."
                        }
                    }
                }

                label { class: "form-control",
                    div { class: "label", span { class: "label-text", "Group by" } }
                    // Free text with suggestions: the list is the common
                    // fields, and any other foreign key can be typed.
                    input {
                        class: "input input-sm input-bordered font-mono",
                        list: "report-group-fields",
                        placeholder: "locations_id",
                        value: "{group_by}",
                        oninput: move |e| { group_by.set(e.value()); saved.set(false); },
                    }
                    datalist { id: "report-group-fields",
                        for (field, label) in GROUP_FIELDS.iter() {
                            option { value: "{field}", label: "{label}" }
                        }
                    }
                    div { class: "label",
                        span { class: "label-text-alt text-base-content/60",
                            "Pick one or type any field ending in _id. Item types without it "
                            "are left out of the report, not counted as zero."
                        }
                    }
                }
            }

            // The info button sits OUTSIDE the label on purpose. Inside it, a
            // click would reach the <label> as well and toggle the checkbox
            // while opening the modal - the control would fight the
            // explanation of itself.
            div { class: "mt-2 flex items-center gap-2",
                label { class: "label cursor-pointer justify-start gap-3 py-0",
                    input {
                        r#type: "checkbox",
                        class: "checkbox checkbox-sm",
                        checked: rollup(),
                        onchange: move |e| { rollup.set(e.checked()); saved.set(false); },
                    }
                    span { class: "label-text", "Aggregate to the top of the tree (trees only)" }
                }
                InfoButton {
                    title: "Aggregating to the top of the tree".to_string(),
                    body: "Some GLPI dropdowns are trees - Location, Status, Entity, Group, \
                           Software category. An item sits on one node of that tree, often \
                           several levels down: \"Local > EMEA > Amsterdam > Rack 3\".\n\n\
                           With this on, the report counts that item under the TOP of its \
                           tree - \"Local\" - so a handful of root values summarise the whole \
                           estate. With it off, each node is counted separately, so the same \
                           item appears under \"Rack 3\" and the report has as many columns as \
                           you have nodes.\n\n\
                           It is ignored, with a notice on the report, when the field is not \
                           a tree. Manufacturer has no root to aggregate to, so asking for it \
                           there is meaningless rather than wrong, and the report says which \
                           it did rather than quietly flattening.\n\n\
                           This is the thing GLPI's own dashboard cards cannot do. They match \
                           an exact node, so a card filtered to a root shows nothing at all \
                           while every item sits on its descendants - measured on this \
                           install: 1363 software beneath \"Local\" returned 0 with an exact \
                           match and 1363 when the subtree was included. The drill-down links \
                           in the report use the subtree form, so the number you click and \
                           the list you land on agree."
                        .to_string(),
                }
            }

            div { class: "mt-4",
                div { class: "label",
                    div { class: "flex items-center gap-1",
                        span { class: "label-text", "Limit to item types" }
                        InfoButton {
                            title: "Limiting to item types".to_string(),
                            body: "Which kinds of configuration item the report counts.\n\n\
                                   Selecting none is the useful default, not an empty \
                                   setting: the report then covers every item type that \
                                   carries the chosen field. Pick some only when the report \
                                   is about those types specifically - \"software by \
                                   location\" rather than \"everything by location\".\n\n\
                                   A type that does not have the field at all is left out \
                                   either way, and the report names which ones it dropped. \
                                   Software has no Status field, for one, so a report \
                                   grouped by Status excludes it rather than counting 1363 \
                                   titles as having no status - that would be a claim about \
                                   the data rather than about the schema.\n\n\
                                   The list offered here is the types worth counting \
                                   separately in an inventory, not every type GLPI has."
                                .to_string(),
                        }
                    }
                    span { class: "label-text-alt text-base-content/60",
                        "none selected = every type that has the field"
                    }
                }
                div { class: "flex flex-wrap gap-2",
                    for it in ITEM_TYPES.iter() {
                        {
                            let it = it.to_string();
                            let on = chosen().contains(&it);
                            rsx! {
                                button {
                                    key: "{it}",
                                    class: if on { "btn btn-xs btn-primary" } else { "btn btn-xs btn-outline" },
                                    onclick: move |_| {
                                        let mut v = chosen();
                                        if let Some(i) = v.iter().position(|x| *x == it) {
                                            v.remove(i);
                                        } else {
                                            v.push(it.clone());
                                        }
                                        chosen.set(v);
                                        saved.set(false);
                                    },
                                    "{it}"
                                }
                            }
                        }
                    }
                }
            }

            div { class: "mt-4",
                div { class: "label",
                    div { class: "flex items-center gap-1",
                        span { class: "label-text", "Also count, through what they are linked to" }
                        InfoButton {
                            title: "Counting through a link".to_string(),
                            body: "Contracts, certificates and licences carry no such field of \
                                   their own - a contract is not \"in\" a location - so there is \
                                   nothing to group them by directly. Tick one and the report \
                                   gains a second table counting it under the value of the \
                                   items it is linked to.\n\n\
                                   Counted once per value, however many items it touches \
                                   there: a contract covering forty servers in one location is \
                                   one, not forty. One spanning two values appears under each, \
                                   which is true of it rather than double counting.\n\n\
                                   Those counts are not clickable, unlike the ones above. \
                                   GLPI's search reaches a linked item type in one hop only, \
                                   and a count like this spans all of them at once - there is \
                                   no single search that means the same thing, so a link would \
                                   have to land somewhere narrower than the number it came \
                                   from.\n\n\
                                   That gap is the reason the option exists. SoftwareLicense \
                                   is the sharpest case: GLPI will not let you search licences \
                                   by the computers they are installed on - Computer is absent \
                                   from its linked-type list - even though the table joining \
                                   them is right there.\n\n\
                                   The three offered are the three the plugin knows how to \
                                   join. Each needs its link table and key named in the plugin, \
                                   so unlike the group-by field there is no free-text escape."
                                .to_string(),
                        }
                    }
                    span { class: "label-text-alt text-base-content/60", "optional" }
                }
                p { class: "mb-2 text-xs text-base-content/60",
                    "Each is counted under the value of the items it links to, in a second table."
                }
                div { class: "flex flex-wrap gap-2",
                    for rt in RELATION_TYPES.iter() {
                        {
                            let rt = rt.to_string();
                            let on = relations().contains(&rt);
                            rsx! {
                                button {
                                    key: "{rt}",
                                    class: if on { "btn btn-xs btn-secondary" } else { "btn btn-xs btn-outline" },
                                    onclick: move |_| {
                                        let mut v = relations();
                                        if let Some(i) = v.iter().position(|x| *x == rt) {
                                            v.remove(i);
                                        } else {
                                            v.push(rt.clone());
                                        }
                                        relations.set(v);
                                        saved.set(false);
                                    },
                                    "{rt}"
                                }
                            }
                        }
                    }
                }
            }

            div { class: "mt-4",
                div { class: "label",
                    span { class: "label-text", "Only count items where" }
                    span { class: "label-text-alt text-base-content/60", "optional" }
                }
                p { class: "mb-2 text-xs text-base-content/60",
                    "Each row is a column and the value it must have, such as states_id = 3. "
                    "An item type without that column is not filtered on it."
                }
                for (i , (col , val)) in filters().into_iter().enumerate() {
                    div { key: "{i}", class: "mb-2 flex flex-wrap items-center gap-2",
                        input {
                            class: "input input-sm input-bordered font-mono",
                            placeholder: "column",
                            value: "{col}",
                            oninput: move |e| {
                                let mut v = filters();
                                v[i].0 = e.value();
                                filters.set(v);
                                saved.set(false);
                            },
                        }
                        span { "=" }
                        input {
                            class: "input input-sm input-bordered",
                            placeholder: "value",
                            value: "{val}",
                            oninput: move |e| {
                                let mut v = filters();
                                v[i].1 = e.value();
                                filters.set(v);
                                saved.set(false);
                            },
                        }
                        button {
                            class: "btn btn-ghost btn-sm",
                            onclick: move |_| {
                                let mut v = filters();
                                v.remove(i);
                                filters.set(v);
                                saved.set(false);
                            },
                            "Remove"
                        }
                    }
                }
                button {
                    class: "btn btn-outline btn-xs",
                    onclick: move |_| {
                        let mut v = filters();
                        v.push((String::new(), String::new()));
                        filters.set(v);
                    },
                    "Add filter"
                }
            }

            div { class: "mt-5 flex flex-wrap gap-2",
                button {
                    class: "btn btn-sm btn-primary",
                    disabled: name().trim().is_empty(),
                    onclick: move |_| async move {
                        let picked = chosen();
                        let rels = relations();
                        let conds: std::collections::BTreeMap<String, String> = filters()
                            .into_iter()
                            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                            .filter(|(k, v)| !k.is_empty() || !v.is_empty())
                            .collect();
                        let def = ReportDef {
                            id: 0,
                            name: name().trim().to_string(),
                            itemtypes: (!picked.is_empty()).then_some(picked),
                            group_by: group_by().trim().to_string(),
                            rollup: rollup(),
                            relations: (!rels.is_empty()).then_some(rels),
                            filters: (!conds.is_empty()).then_some(conds),
                            is_active: true,
                        };
                        let result = match editing() {
                            Some(d) => api::update_report(d.id, &def).await,
                            None => api::create_report(&def).await,
                        };
                        match result {
                            Ok(()) => {
                                error.set(None);
                                saved.set(true);
                                editing.set(None);
                                reset();
                                on_saved.call(());
                            }
                            Err(e) => { error.set(Some(e)); saved.set(false); }
                        }
                    },
                    if editing().is_some() { "Save changes" } else { "Save report" }
                }
                if editing().is_some() {
                    button {
                        class: "btn btn-ghost btn-sm",
                        onclick: move |_| {
                            editing.set(None);
                            reset();
                            error.set(None);
                        },
                        "Cancel editing"
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------ query builder

#[derive(Clone, PartialEq)]
struct JoinSel {
    table: String,
    from: String,
    column: String,
    out: bool,
}

#[derive(Clone, PartialEq)]
struct PickSel {
    alias: String,
    column: String,
    agg: String,
    label: String,
}

#[derive(Clone, PartialEq)]
struct FilterSel {
    alias: String,
    column: String,
    op: String,
    value: String,
}

const AGGS: &[(&str, &str)] = &[
    ("none", "value"),
    ("count", "count"),
    ("count_distinct", "count distinct"),
    ("sum", "sum"),
    ("avg", "average"),
    ("min", "lowest"),
    ("max", "highest"),
];

const OPS: &[(&str, &str)] = &[
    ("eq", "="),
    ("ne", "≠"),
    ("lt", "<"),
    ("gt", ">"),
    ("le", "≤"),
    ("ge", "≥"),
    ("contains", "contains"),
    ("starts", "starts with"),
    ("ends", "ends with"),
    ("in", "is one of (a,b,c)"),
    ("empty", "is empty"),
    ("not_empty", "is not empty"),
];

/// Pick tables, columns, conditions, grouping and sort; the backend turns the
/// choice into one SELECT (glpi::sql_builder), checking every name against
/// the live catalogue, and `on_sql` hands it to the SQL box and the preview.
#[component]
fn QueryBuilder(on_sql: EventHandler<String>) -> Element {
    let schema = use_resource(|| async move { api::fetch_builder_schema().await });
    let mut base = use_signal(String::new);
    let mut search = use_signal(String::new);
    let mut joins = use_signal(Vec::<JoinSel>::new);
    let mut picks = use_signal(Vec::<PickSel>::new);
    let mut filters = use_signal(Vec::<FilterSel>::new);
    let mut match_all = use_signal(|| true);
    let mut no_trash = use_signal(|| true);
    let mut no_templates = use_signal(|| true);
    let mut sorts = use_signal(Vec::<(usize, bool)>::new);
    let mut limit = use_signal(|| "100".to_string());
    let mut error = use_signal(|| Option::<String>::None);
    let mut busy = use_signal(|| false);

    let data = schema.read_unchecked().clone();
    let s = match data {
        None => {
            return rsx! { div { class: "text-sm text-base-content/60", "Loading the schema…" } }
        }
        Some(Err(e)) => return rsx! { FetchError { error: e } },
        Some(Ok(s)) => s,
    };

    // Lookups over the schema, rebuilt per render (480 tables: cheap).
    let by_name: std::collections::HashMap<String, api::MapTable> =
        s.tables.iter().map(|t| (t.t.clone(), t.clone())).collect();
    let nice = |t: &str| -> String {
        match s.info.get(t).and_then(|i| i.name.clone()) {
            Some(n) => format!("{n} ({t})"),
            None => t.to_string(),
        }
    };
    let label_of = |t: &str, c: &str| -> Option<String> {
        s.labels
            .get(t)
            .and_then(|m| m.get(c))
            .map(|l| l.label.clone())
    };
    let aliases: Vec<(String, String)> = if base().is_empty() {
        vec![]
    } else {
        std::iter::once(("t0".to_string(), base()))
            .chain(
                joins()
                    .iter()
                    .enumerate()
                    .map(|(n, j)| (format!("t{}", n + 1), j.table.clone())),
            )
            .collect()
    };

    // Every link out of, or into, a table already in the report.
    let mut candidates: Vec<(String, String)> = vec![];
    for (alias, t) in &aliases {
        if let Some(tb) = by_name.get(t) {
            for (c, x) in &tb.o {
                candidates.push((
                    format!("{alias}|{c}|out|{x}"),
                    format!("→ {} — via {alias}.{c}", nice(x)),
                ));
            }
        }
        for other in &s.tables {
            for (c, x) in &other.o {
                if x == t && other.t != *t {
                    candidates.push((
                        format!("{alias}|{c}|in|{}", other.t),
                        format!("← {} — its {c} points at {alias}", nice(&other.t)),
                    ));
                }
            }
        }
    }

    let q = search().to_lowercase();
    let mut base_options: Vec<(String, String)> = s
        .tables
        .iter()
        .map(|t| (t.t.clone(), nice(&t.t)))
        .filter(|(_, n)| q.is_empty() || n.to_lowercase().contains(&q))
        .collect();
    base_options.sort_by_key(|o| o.1.to_lowercase());

    let all_columns: Vec<(String, String)> = aliases
        .iter()
        .flat_map(|(a, t)| {
            by_name
                .get(t)
                .map(|tb| {
                    tb.c.iter()
                        .map(|c| {
                            let l = label_of(t, &c.0)
                                .map(|l| format!(" — {l}"))
                                .unwrap_or_default();
                            (format!("{a}|{}", c.0), format!("{a}.{}{l}", c.0))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .collect();

    let build = move |_| {
        let spec = serde_json::json!({
            "base": base(),
            "joins": joins().iter().map(|j| serde_json::json!({
                "table": j.table, "from": j.from, "column": j.column,
                "direction": if j.out { "out" } else { "in" },
            })).collect::<Vec<_>>(),
            "columns": picks().iter().map(|p| serde_json::json!({
                "alias": p.alias, "column": p.column, "agg": p.agg, "label": p.label,
            })).collect::<Vec<_>>(),
            "filters": filters().iter().map(|f| serde_json::json!({
                "alias": f.alias, "column": f.column, "op": f.op, "value": f.value,
            })).collect::<Vec<_>>(),
            "match_all": match_all(),
            "exclude_deleted": no_trash(),
            "exclude_templates": no_templates(),
            "sort": sorts().iter().map(|(p, d)| serde_json::json!({ "position": p, "desc": d })).collect::<Vec<_>>(),
            "limit": limit().trim().parse::<u32>().ok(),
        });
        busy.set(true);
        error.set(None);
        spawn(async move {
            match api::build_sql(&spec).await {
                Ok(sql) => on_sql.call(sql),
                Err(e) => error.set(Some(e)),
            }
            busy.set(false);
        });
    };

    let grouping = picks().iter().any(|p| p.agg != "none");
    let group_cols: Vec<String> = picks()
        .iter()
        .filter(|p| p.agg == "none")
        .map(|p| format!("{}.{}", p.alias, p.column))
        .collect();

    rsx! {
        div { class: "mb-4 rounded-box border border-base-300 bg-base-200/40 p-4 space-y-4",
            // 1. Start
            div {
                h4 { class: "mb-1 text-sm font-semibold", "1 · Start from a table" }
                div { class: "flex flex-wrap gap-2",
                    input {
                        class: "input input-bordered input-sm w-48",
                        r#type: "search",
                        placeholder: "filter tables…",
                        value: "{search}",
                        oninput: move |e| search.set(e.value()),
                    }
                    select {
                        class: "select select-bordered select-sm min-w-0 flex-1",
                        onchange: move |e| {
                            base.set(e.value());
                            joins.set(vec![]);
                            picks.set(vec![]);
                            filters.set(vec![]);
                            sorts.set(vec![]);
                            error.set(None);
                        },
                        option { value: "", selected: base().is_empty(), "— choose ({base_options.len()} tables) —" }
                        for (t, n) in base_options.iter() {
                            option { key: "{t}", value: "{t}", selected: *t == base(), "{n}" }
                        }
                    }
                }
            }

            if !base().is_empty() {
                // 2. Related tables
                div {
                    h4 { class: "mb-1 text-sm font-semibold", "2 · Add related tables (optional)" }
                    div { class: "mb-2 flex flex-wrap gap-2",
                        span { class: "badge badge-primary badge-outline", "t0 · {nice(&base())}" }
                        for (n, j) in joins().iter().cloned().enumerate() {
                            span { key: "{n}", class: "badge badge-outline gap-1",
                                {format!("t{} · {} ({}.{} {})", n + 1, nice(&j.table), j.from, j.column, if j.out { "→" } else { "←" })}
                                button {
                                    class: "ml-1",
                                    title: "Remove this table and anything that depends on it",
                                    onclick: move |_| {
                                        // Aliases from t{n+1} on disappear; drop what used them.
                                        let keep = n + 1;
                                        joins.write().truncate(n);
                                        let ok = |a: &str| a.trim_start_matches('t').parse::<usize>().map(|i| i < keep).unwrap_or(false);
                                        picks.write().retain(|p| ok(&p.alias));
                                        filters.write().retain(|f| ok(&f.alias));
                                        let len = picks().len();
                                        sorts.write().retain(|(p, _)| *p <= len);
                                    },
                                    "×"
                                }
                            }
                        }
                    }
                    if joins().len() < 8 {
                        select {
                            class: "select select-bordered select-sm w-full",
                            onchange: move |e| {
                                let v = e.value();
                                let parts: Vec<&str> = v.splitn(4, '|').collect();
                                if parts.len() == 4 {
                                    joins.write().push(JoinSel {
                                        from: parts[0].into(),
                                        column: parts[1].into(),
                                        out: parts[2] == "out",
                                        table: parts[3].into(),
                                    });
                                }
                            },
                            option { value: "", selected: true, "+ add a table linked to these ({candidates.len()} links)" }
                            for (v, l) in candidates.iter() {
                                option { key: "{v}", value: "{v}", "{l}" }
                            }
                        }
                    }
                }

                // 3. Columns
                div {
                    h4 { class: "mb-1 text-sm font-semibold", "3 · Columns" }
                    for (a, t) in aliases.iter().cloned() {
                        details { key: "{a}", class: "mb-1", open: a == "t0" && picks().is_empty(),
                            summary { class: "cursor-pointer text-sm", "{a} · {nice(&t)}" }
                            div { class: "mt-1 flex flex-wrap gap-1",
                                for c in by_name.get(&t).map(|tb| tb.c.clone()).unwrap_or_default() {
                                    button {
                                        key: "{c.0}",
                                        class: "btn btn-xs btn-ghost border border-base-300 font-normal",
                                        title: "{c.1}",
                                        onclick: {
                                            let (a, col, lab) = (a.clone(), c.0.clone(), label_of(&t, &c.0).unwrap_or_default());
                                            move |_| picks.write().push(PickSel { alias: a.clone(), column: col.clone(), agg: "none".into(), label: lab.clone() })
                                        },
                                        span { class: "font-mono", "{c.0}" }
                                        if let Some(l) = label_of(&t, &c.0) { span { class: "text-base-content/60", " {l}" } }
                                    }
                                }
                            }
                        }
                    }
                    if picks().is_empty() {
                        div { class: "text-xs text-base-content/60", "Click columns above to add them to the report." }
                    } else {
                        div { class: "mt-2 space-y-1",
                            for (i, p) in picks().iter().cloned().enumerate() {
                                div { key: "{i}", class: "flex flex-wrap items-center gap-2",
                                    span { class: "w-6 text-right text-xs text-base-content/60", "{i + 1}" }
                                    span { class: "font-mono text-sm", "{p.alias}.{p.column}" }
                                    select {
                                        class: "select select-bordered select-xs",
                                        onchange: move |e| picks.write()[i].agg = e.value(),
                                        for (v, l) in AGGS.iter() {
                                            option { value: "{v}", selected: p.agg == *v, "{l}" }
                                        }
                                    }
                                    input {
                                        class: "input input-bordered input-xs w-40",
                                        placeholder: "heading",
                                        value: "{p.label}",
                                        oninput: move |e| picks.write()[i].label = e.value(),
                                    }
                                    button { class: "btn btn-ghost btn-xs", disabled: i == 0, onclick: move |_| picks.write().swap(i - 1, i), "↑" }
                                    button {
                                        class: "btn btn-ghost btn-xs",
                                        onclick: move |_| {
                                            picks.write().remove(i);
                                            let len = picks().len();
                                            sorts.write().retain(|(p, _)| *p <= len);
                                        },
                                        "×"
                                    }
                                }
                            }
                            if grouping {
                                div { class: "text-xs text-base-content/70",
                                    if group_cols.is_empty() {
                                        "One summary row for everything (no plain columns to group by)."
                                    } else {
                                        {format!("Grouped by: {} — one row per combination.", group_cols.join(", "))}
                                    }
                                }
                            }
                        }
                    }
                }

                // 4. Conditions
                div {
                    h4 { class: "mb-1 text-sm font-semibold", "4 · Conditions" }
                    div { class: "mb-2 flex flex-wrap gap-4 text-sm",
                        label { class: "flex items-center gap-2",
                            input { r#type: "checkbox", class: "checkbox checkbox-xs", checked: no_trash(), onchange: move |e| no_trash.set(e.checked()) }
                            "leave out the trash (is_deleted)"
                        }
                        label { class: "flex items-center gap-2",
                            input { r#type: "checkbox", class: "checkbox checkbox-xs", checked: no_templates(), onchange: move |e| no_templates.set(e.checked()) }
                            "leave out templates (is_template)"
                        }
                        if filters().len() > 1 {
                            select {
                                class: "select select-bordered select-xs",
                                onchange: move |e| match_all.set(e.value() == "all"),
                                option { value: "all", selected: match_all(), "all conditions must hold" }
                                option { value: "any", selected: !match_all(), "any condition may hold" }
                            }
                        }
                    }
                    for (i, f) in filters().iter().cloned().enumerate() {
                        div { key: "{i}", class: "mb-1 flex flex-wrap items-center gap-2",
                            select {
                                class: "select select-bordered select-xs max-w-xs",
                                onchange: move |e| {
                                    let v = e.value();
                                    if let Some((a, c)) = v.split_once('|') {
                                        let mut w = filters.write();
                                        w[i].alias = a.into();
                                        w[i].column = c.into();
                                    }
                                },
                                for (v, l) in all_columns.iter() {
                                    option { key: "{v}", value: "{v}", selected: *v == format!("{}|{}", f.alias, f.column), "{l}" }
                                }
                            }
                            select {
                                class: "select select-bordered select-xs",
                                onchange: move |e| filters.write()[i].op = e.value(),
                                for (v, l) in OPS.iter() {
                                    option { value: "{v}", selected: f.op == *v, "{l}" }
                                }
                            }
                            if f.op != "empty" && f.op != "not_empty" {
                                input {
                                    class: "input input-bordered input-xs w-48",
                                    placeholder: "value",
                                    value: "{f.value}",
                                    oninput: move |e| filters.write()[i].value = e.value(),
                                }
                            }
                            button { class: "btn btn-ghost btn-xs", onclick: move |_| { filters.write().remove(i); }, "×" }
                        }
                    }
                    button {
                        class: "btn btn-ghost btn-xs",
                        onclick: move |_| {
                            let (a, c) = all_columns.first().and_then(|(v, _)| v.split_once('|')).map(|(a, c)| (a.to_string(), c.to_string())).unwrap_or_default();
                            filters.write().push(FilterSel { alias: a, column: c, op: "eq".into(), value: String::new() });
                        },
                        "+ condition"
                    }
                }

                // 5. Sort and limit
                div {
                    h4 { class: "mb-1 text-sm font-semibold", "5 · Sort and limit" }
                    for (i, (pos, desc)) in sorts().iter().cloned().enumerate() {
                        div { key: "{i}", class: "mb-1 flex flex-wrap items-center gap-2",
                            select {
                                class: "select select-bordered select-xs",
                                onchange: move |e| { if let Ok(p) = e.value().parse() { sorts.write()[i].0 = p; } },
                                for (n, p) in picks().iter().enumerate() {
                                    option { value: "{n + 1}", selected: pos == n + 1,
                                        {format!("{}. {}", n + 1, if p.label.is_empty() { format!("{}.{}", p.alias, p.column) } else { p.label.clone() })}
                                    }
                                }
                            }
                            select {
                                class: "select select-bordered select-xs",
                                onchange: move |e| sorts.write()[i].1 = e.value() == "desc",
                                option { value: "asc", selected: !desc, "ascending" }
                                option { value: "desc", selected: desc, "descending" }
                            }
                            button { class: "btn btn-ghost btn-xs", onclick: move |_| { sorts.write().remove(i); }, "×" }
                        }
                    }
                    div { class: "flex flex-wrap items-center gap-3",
                        button {
                            class: "btn btn-ghost btn-xs",
                            disabled: picks().is_empty(),
                            onclick: move |_| sorts.write().push((1, false)),
                            "+ sort"
                        }
                        label { class: "flex items-center gap-2 text-sm",
                            "at most"
                            input {
                                class: "input input-bordered input-xs w-20",
                                r#type: "number",
                                min: "1",
                                max: "5000",
                                value: "{limit}",
                                oninput: move |e| limit.set(e.value()),
                            }
                            "rows (empty: no limit; GLPI shows 5000 at most)"
                        }
                    }
                }

                div { class: "flex flex-wrap items-center gap-2",
                    button {
                        class: "btn btn-sm btn-primary",
                        disabled: busy() || picks().is_empty(),
                        onclick: build,
                        "Build SQL and preview"
                    }
                    if busy() { span { class: "loading loading-spinner loading-sm" } }
                    span { class: "text-xs text-base-content/60", "Writes the query into the SQL box below, where it can still be edited." }
                }
                if let Some(e) = error() {
                    div { class: "rounded border border-error/40 bg-error/10 p-3 text-sm text-error", "{e}" }
                }
            }
        }
    }
}
