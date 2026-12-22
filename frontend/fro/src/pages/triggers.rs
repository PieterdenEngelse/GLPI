//! Admin > Triggers - the Trigger maker. Pick a GLPI module (menu), an
//! itemtype in it, a field, what happens to it, and what to do; the result is
//! a trigger row the swcat plugin runs inside GLPI from GLPI's own item hooks
//! (glpi-plugins/swcat/inc/triggers.php). No PHP is written per trigger, so
//! it works the same on every OS GLPI runs on. Saving needs
//! GLPI_INV_TRIGGER_WRITES, testing GLPI_INV_TRIGGER_TESTS.
use std::collections::BTreeSet;

use crate::api::{self, Trigger, TriggerCatalog};
use crate::components::FetchError;
use dioxus::prelude::*;

const LABEL: &str = "flex flex-col gap-1 text-sm";
const SELECT: &str = "select select-bordered select-sm w-full";
const INPUT: &str = "input input-bordered input-sm w-full";
/// Choices side by side, as many as fit.
const ROW: &str = "grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-3";

fn event_label(e: &str) -> &str {
    match e {
        "update" => "is changed",
        "add" => "a record is added",
        "purge" => "a record is purged",
        other => other,
    }
}

fn op_label(o: &str) -> &str {
    match o {
        "changes" => "changes (any new value)",
        "equals" => "becomes …",
        "not_equals" => "becomes anything but …",
        "in" => "becomes one of … (comma separated)",
        "contains" => "becomes something containing …",
        "is_empty" => "is cleared",
        "is_not_empty" => "is filled in",
        other => other,
    }
}

fn action_label(a: &str) -> &str {
    match a {
        "log" => "Write a line in the trigger log",
        "set_field" => "Set a field of the same record",
        "followup" => "Add a follow-up (tickets, changes, problems)",
        "webhook" => "Call a URL (POST, JSON)",
        other => other,
    }
}

#[component]
pub fn Triggers() -> Element {
    let catalog = use_resource(api::fetch_trigger_catalog);
    let mut list = use_resource(api::fetch_triggers);
    let mut log = use_resource(api::fetch_trigger_log);

    rsx! {
        div { class: "flex flex-col gap-6",
            div { class: "max-w-4xl space-y-1",
                h1 { class: "text-xl font-semibold", "Trigger maker" }
                p { class: "text-sm",
                    "When a field of a GLPI record changes, do something. Pick the module, the record type, the field, what happens to it and what to do. The trigger is a row the swcat plugin reads inside GLPI, so it works on the next GLPI request - no PHP is written, nothing is rebuilt, and it works the same on Linux and Windows. New triggers start switched off."
                }
            }
            match &*catalog.read() {
                None => rsx! { p { class: "text-sm opacity-70", "Loading…" } },
                Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                Some(Ok(c)) => rsx! {
                    if !c.plugin_ready {
                        div { class: "alert alert-warning",
                            div {
                                div { class: "font-semibold", "The swcat plugin's trigger code is not installed yet." }
                                p { class: "text-sm",
                                    "Its tables are made by the plugin on the first GLPI request after its new code is in place: on NixOS a rebuild, elsewhere copying glpi-plugins/swcat into GLPI's plugins folder. Then open any GLPI page and reload this one."
                                }
                            }
                        }
                    }
                    Maker {
                        catalog: c.clone(),
                        on_saved: move |_| {
                            list.restart();
                        },
                    }
                },
            }
            section { class: "space-y-2",
                h2 { class: "text-lg font-semibold", "Triggers" }
                match (&*list.read(), &*catalog.read()) {
                    (None, _) => rsx! { p { class: "text-sm opacity-70", "Loading…" } },
                    (Some(Err(e)), _) => rsx! { FetchError { error: e.clone() } },
                    (Some(Ok(rows)), cat) => {
                        let (writes, tests) = match cat {
                            Some(Ok(c)) => (c.writes_enabled, c.tests_enabled),
                            _ => (false, false),
                        };
                        rsx! {
                            TriggerList {
                                rows: rows.clone(),
                                writes,
                                tests,
                                on_change: move |_| {
                                    list.restart();
                                    log.restart();
                                },
                            }
                        }
                    }
                }
            }
            section { class: "space-y-2",
                h2 { class: "text-lg font-semibold", "Runs" }
                match &*log.read() {
                    None => rsx! { p { class: "text-sm opacity-70", "Loading…" } },
                    Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                    Some(Ok(rows)) if rows.is_empty() => rsx! {
                        p { class: "text-sm opacity-70", "No trigger has run yet." }
                    },
                    Some(Ok(rows)) => rsx! {
                        div { class: "overflow-x-auto",
                            table { class: "table table-sm",
                                thead {
                                    tr {
                                        th { "When" }
                                        th { "Trigger" }
                                        th { "Record" }
                                        th { "Field" }
                                        th { "Old → new" }
                                        th { "Result" }
                                    }
                                }
                                tbody {
                                    for r in rows.iter() {
                                        tr { key: "{r.id}",
                                            td { class: "whitespace-nowrap", {r.date.clone().unwrap_or_default()} }
                                            td { "{r.triggers_id}" }
                                            td { "{r.itemtype} {r.items_id}" }
                                            td { class: "font-mono", "{r.field}" }
                                            td { "{r.old_value.clone().unwrap_or_default()} → {r.new_value.clone().unwrap_or_default()}" }
                                            td { class: if r.ok { "text-success" } else { "text-error" },
                                                {r.message.clone().unwrap_or_default()}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}

/// The five choices and the save.
#[component]
fn Maker(catalog: TriggerCatalog, on_saved: EventHandler<()>) -> Element {
    let mut menu = use_signal(String::new);
    let mut itemtype = use_signal(String::new);
    let mut event = use_signal(|| "update".to_string());
    let mut field = use_signal(String::new);
    let mut op = use_signal(|| "changes".to_string());
    let mut value = use_signal(String::new);
    let mut action = use_signal(|| "log".to_string());
    let mut arg1 = use_signal(String::new);
    let mut arg2 = use_signal(String::new);
    let mut saved = use_signal(|| None::<Result<i64, String>>);

    let menus: BTreeSet<String> = catalog.itemtypes.iter().map(|i| i.menu.clone()).collect();
    let types: Vec<_> = catalog
        .itemtypes
        .iter()
        .filter(|i| i.menu == menu())
        .cloned()
        .collect();
    let fields = catalog
        .itemtypes
        .iter()
        .find(|i| i.itemtype == itemtype())
        .map(|i| i.fields.clone())
        .unwrap_or_default();
    let needs_value = matches!(op().as_str(), "equals" | "not_equals" | "in" | "contains");
    let args = match action().as_str() {
        "log" => {
            serde_json::json!({ "message": if arg1().is_empty() { "{itemtype} {id} ({name}): {field} {old} -> {new}".to_string() } else { arg1() } })
        }
        "set_field" => serde_json::json!({ "field": arg1(), "value": arg2() }),
        "followup" => serde_json::json!({ "content": arg1(), "private": arg2() == "true" }),
        "webhook" => serde_json::json!({ "url": arg1() }),
        _ => serde_json::json!({}),
    };
    let ready = !itemtype().is_empty()
        && (event() != "update" || !field().is_empty())
        && (!needs_value || !value().trim().is_empty());
    let trigger = Trigger {
        id: None,
        name: format!("{} {} {}", itemtype(), field(), op_label(&op())),
        itemtype: itemtype(),
        field: field(),
        on_event: event(),
        condition_op: op(),
        condition_value: Some(value()).filter(|_| needs_value),
        action_type: action(),
        action_args: Some(args.to_string()),
        is_active: false,
    };

    rsx! {
        section { class: "space-y-3",
            div { class: ROW,
                label { class: LABEL,
                    "1. Module"
                    select {
                        class: SELECT,
                        onchange: move |e| {
                            menu.set(e.value());
                            itemtype.set(String::new());
                            field.set(String::new());
                            saved.set(None);
                        },
                        option { value: "", selected: menu().is_empty(), "Choose…" }
                        for m in menus.iter() {
                            option { value: "{m}", selected: menu() == *m, "{m}" }
                        }
                    }
                }
                label { class: LABEL,
                    "2. Record type"
                    select {
                        class: SELECT,
                        disabled: types.is_empty(),
                        onchange: move |e| {
                            itemtype.set(e.value());
                            field.set(String::new());
                            saved.set(None);
                        },
                        option { value: "", selected: itemtype().is_empty(), "Choose…" }
                        for t in types.iter() {
                            option { value: "{t.itemtype}", selected: itemtype() == t.itemtype, "{t.itemtype}" }
                        }
                    }
                }
                label { class: LABEL,
                    "3. When"
                    select {
                        class: SELECT,
                        onchange: move |e| {
                            event.set(e.value());
                            saved.set(None);
                        },
                        for ev in catalog.events.iter() {
                            option { value: "{ev}", selected: event() == *ev, "{event_label(ev)}" }
                        }
                    }
                }
                label { class: LABEL,
                    if event() == "update" { "4. Field" } else { "4. Field (optional, for a condition)" }
                    select {
                        class: SELECT,
                        disabled: fields.is_empty(),
                        onchange: move |e| {
                            field.set(e.value());
                            saved.set(None);
                        },
                        option { value: "", selected: field().is_empty(), "Choose…" }
                        for f in fields.iter() {
                            option { value: "{f.name}", selected: field() == f.name, "{f.name} ({f.kind})" }
                        }
                    }
                }
                label { class: LABEL,
                    "5. What happens to it"
                    select {
                        class: SELECT,
                        onchange: move |e| {
                            op.set(e.value());
                            saved.set(None);
                        },
                        for o in catalog.ops.iter() {
                            option { value: "{o}", selected: op() == *o, "{op_label(o)}" }
                        }
                    }
                }
                if needs_value {
                    label { class: LABEL,
                        "Value (an id for a *_id field)"
                        input { class: INPUT, value: "{value}", oninput: move |e| value.set(e.value()) }
                    }
                }
                label { class: LABEL,
                    "6. What to do"
                    select {
                        class: SELECT,
                        onchange: move |e| {
                            action.set(e.value());
                            arg1.set(String::new());
                            arg2.set(String::new());
                            saved.set(None);
                        },
                        for a in catalog.actions.iter() {
                            option { value: "{a}", selected: action() == *a, "{action_label(a)}" }
                        }
                    }
                }
                match action().as_str() {
                    "log" => rsx! {
                        label { class: LABEL,
                            "Log line ({{itemtype}} {{id}} {{name}} {{field}} {{old}} {{new}})"
                            input { class: INPUT, value: "{arg1}", placeholder: "{{itemtype}} {{id}}: {{field}} {{old}} -> {{new}}", oninput: move |e| arg1.set(e.value()) }
                        }
                    },
                    "set_field" => rsx! {
                        label { class: LABEL,
                            "Field to set"
                            select {
                                class: SELECT,
                                onchange: move |e| arg1.set(e.value()),
                                option { value: "", selected: arg1().is_empty(), "Choose…" }
                                for f in fields.iter() {
                                    option { value: "{f.name}", selected: arg1() == f.name, "{f.name}" }
                                }
                            }
                        }
                        label { class: LABEL,
                            "To (may use {{new}}, {{old}}, …)"
                            input { class: INPUT, value: "{arg2}", oninput: move |e| arg2.set(e.value()) }
                        }
                    },
                    "followup" => rsx! {
                        label { class: LABEL,
                            "Follow-up text"
                            input { class: INPUT, value: "{arg1}", placeholder: "{{field}} changed from {{old}} to {{new}}", oninput: move |e| arg1.set(e.value()) }
                        }
                        label { class: "flex items-center gap-2 text-sm",
                            input {
                                r#type: "checkbox",
                                class: "checkbox checkbox-sm",
                                checked: arg2() == "true",
                                onchange: move |e| arg2.set(e.checked().to_string()),
                            }
                            "Private"
                        }
                    },
                    "webhook" => rsx! {
                        label { class: LABEL,
                            "URL"
                            input { class: INPUT, value: "{arg1}", placeholder: "https://…", oninput: move |e| arg1.set(e.value()) }
                        }
                    },
                    _ => rsx! {},
                }
            }
            div { class: "flex flex-wrap items-center gap-3",
                button {
                    class: "btn btn-primary btn-sm",
                    disabled: !ready || !catalog.writes_enabled || !catalog.plugin_ready,
                    onclick: move |_| {
                        let t = trigger.clone();
                        async move {
                            let r = api::create_trigger(&t).await;
                            let ok = r.is_ok();
                            saved.set(Some(r));
                            if ok {
                                on_saved.call(());
                            }
                        }
                    },
                    "Save trigger (switched off)"
                }
                if !catalog.writes_enabled {
                    span { class: "text-sm opacity-80",
                        "Saving is off in this backend: start it with GLPI_INV_TRIGGER_WRITES=1."
                    }
                }
                match saved() {
                    None => rsx! {},
                    Some(Ok(id)) => rsx! {
                        span { class: "text-sm text-success", "Saved as trigger {id}. Test it, then switch it on, in the list below." }
                    },
                    Some(Err(e)) => rsx! { span { class: "text-sm text-error", "{e}" } },
                }
            }
        }
    }
}

/// The saved triggers, with test, switch and delete.
#[component]
fn TriggerList(
    rows: Vec<Trigger>,
    writes: bool,
    tests: bool,
    on_change: EventHandler<()>,
) -> Element {
    let mut result = use_signal(|| None::<(i64, Result<api::TriggerTest, String>)>);
    let mut error = use_signal(|| None::<String>);
    if rows.is_empty() {
        return rsx! { p { class: "text-sm opacity-70", "No triggers yet." } };
    }
    rsx! {
        if let Some(e) = error() {
            p { class: "text-sm text-error", "{e}" }
        }
        if !tests {
            p { class: "text-sm opacity-80",
                "Testing is off in this backend: start it with GLPI_INV_TRIGGER_TESTS=1. A test adds, changes and purges one test record in GLPI."
            }
        }
        div { class: "overflow-x-auto",
            table { class: "table table-sm",
                thead {
                    tr {
                        th { "Id" }
                        th { "When" }
                        th { "Do" }
                        th { "On" }
                        th { "" }
                    }
                }
                tbody {
                    for t in rows.iter() {
                        {
                            let id = t.id.unwrap_or(0);
                            let active = t.is_active;
                            let when = format!(
                                "{} {} {}{}",
                                t.itemtype,
                                t.field,
                                op_label(&t.condition_op),
                                t.condition_value.as_deref().map(|v| format!(" {v}")).unwrap_or_default()
                            );
                            rsx! {
                                tr { key: "{id}",
                                    td { "{id}" }
                                    td { "{when} ({event_label(&t.on_event)})" }
                                    td { "{action_label(&t.action_type)}" }
                                    td { class: if active { "text-success" } else { "opacity-70" }, if active { "on" } else { "off" } }
                                    td { class: "flex flex-wrap gap-2",
                                        button {
                                            class: "btn btn-ghost btn-xs",
                                            disabled: !tests,
                                            onclick: move |_| async move {
                                                result.set(Some((id, Err("testing…".into()))));
                                                result.set(Some((id, api::test_trigger(id).await)));
                                                on_change.call(());
                                            },
                                            "Test"
                                        }
                                        button {
                                            class: "btn btn-ghost btn-xs",
                                            disabled: !writes,
                                            onclick: move |_| async move {
                                                match api::switch_trigger(id, !active).await {
                                                    Ok(()) => error.set(None),
                                                    Err(e) => error.set(Some(e)),
                                                }
                                                on_change.call(());
                                            },
                                            if active { "Switch off" } else { "Switch on" }
                                        }
                                        button {
                                            class: "btn btn-ghost btn-xs text-error",
                                            disabled: !writes,
                                            onclick: move |_| async move {
                                                match api::delete_trigger(id).await {
                                                    Ok(()) => error.set(None),
                                                    Err(e) => error.set(Some(e)),
                                                }
                                                on_change.call(());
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
        if let Some((id, r)) = result() {
            div { class: "space-y-1",
                p { class: "text-sm font-semibold", "Test of trigger {id}" }
                match r {
                    Err(e) => rsx! { p { class: "text-sm opacity-80", "{e}" } },
                    Ok(t) => rsx! {
                        ul { class: "text-sm",
                            for (i , s) in t.steps.iter().enumerate() {
                                li { key: "{i}", class: if s.ok { "text-success" } else { "text-error" },
                                    if s.ok { "✓ " } else { "✗ " }
                                    "{s.name}: {s.detail}"
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}
