//! Rule runner panel on the Rules page: rules whose condition is about time.
//! The stale-agent rule mirrors GLPI's own stale-agents setting (see
//! backend glpi::rule_runner) and adds a dry run, apply-now and a log. Apply
//! only when the backend runs with GLPI_INV_RULE_RUNNER_WRITES and a target
//! status is configured.
use crate::api;
use crate::components::{FetchError, InfoButton, InfoLink, InfoSection, Panel};
use dioxus::prelude::*;

fn change_text(a: &api::RuleAction) -> String {
    format!(
        "{}: {} \u{2192} {}",
        a.field,
        a.old_value.as_deref().unwrap_or("(none)"),
        a.new_value.as_deref().unwrap_or("")
    )
}

fn computer_label(name: &Option<String>, id: i64) -> String {
    name.clone().unwrap_or_else(|| format!("computer {id}"))
}

#[component]
pub fn RuleRunner() -> Element {
    let mut plan = use_resource(|| async move { api::fetch_stale_agent_plan().await });
    // Two-step apply: the first click arms, the second sends. No browser
    // dialog - those block the page.
    let mut armed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut results = use_signal(|| None::<Result<Vec<api::RuleApplyResult>, String>>);
    let mut log = use_resource(|| async move { api::fetch_rule_action_log().await });

    rsx! {
        div { class: "mt-5",
            match &*plan.read_unchecked() {
                None => rsx! {
                    div { class: "flex items-center gap-2 text-sm text-base-content/60",
                        span { class: "loading loading-spinner loading-sm" }
                        "Planning the stale-agent rule\u{2026}"
                    }
                },
                Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                Some(Ok(p)) => {
                    let pending = p.matches.iter().filter(|m| !m.already_done).count();
                    let target = match (&p.target_status_name, p.target_status_id) {
                        (Some(n), _) => format!("\u{201c}{n}\u{201d}"),
                        (None, Some(id)) => format!("status {id}"),
                        (None, None) => "a status (not configured)".to_string(),
                    };
                    let can_apply = p.writes_enabled && p.problem.is_none() && pending > 0;
                    rsx! {
                        Panel {
                            title: "Rule runner".to_string(),
                            subtitle: format!(
                                "Stale agent \u{2192} status \u{b7} {} match{}, {pending} to change",
                                p.matches.len(),
                                if p.matches.len() == 1 { "" } else { "es" },
                            ),
                            info: "Rules whose condition is about time, which GLPI's rule engine \
                                   cannot express - it runs rules only when an item is added or \
                                   updated. This one mirrors a GLPI feature that lives outside \
                                   the rule engine: Administration > Inventory > stale agents, \
                                   applied daily by the automatic action Cleanoldagents, can \
                                   change the status of an asset whose agent has been silent \
                                   for a set number of days. That setting is off on this install \
                                   until someone sets its days. What this panel adds beside it: \
                                   a dry run of which computers the rule matches now, an \
                                   apply-now, and an action log - GLPI's task records its \
                                   changes only in each item's history. If both are used, give \
                                   them the same status and the same days; whichever acts first \
                                   sets the status and the other finds the computer already \
                                   done. Every computer whose agent has been silent for the set \
                                   number of days (or never reported) is listed. The list is a \
                                   dry run and changes nothing. Applying goes through GLPI's API as this app's \
                                   GLPI user, so the change shows in each computer's history \
                                   and is subject to that user's rights; it re-checks GLPI at \
                                   that moment rather than trusting this list, and skips \
                                   computers already in the target status, so running it twice \
                                   changes nothing the second time. Applying needs the backend \
                                   started with GLPI_INV_RULE_RUNNER_WRITES=1 and \
                                   GLPI_INV_RULE_STALE_AGENT_STATE set to the id of a status \
                                   that exists in GLPI; GLPI_INV_RULE_STALE_AGENT_DAYS changes \
                                   the threshold (default 7). Neither this nor GLPI's setting \
                                   restores the status when the agent reports again; the swcat \
                                   plugin's restore hook does, when it is switched on."
                                .to_string(),

                            div { class: "mb-3 text-sm",
                                "When an agent has been silent for "
                                span { class: "font-semibold", "{p.days} days" }
                                " or longer, set its computer's Status to "
                                span { class: "font-semibold", "{target}" }
                                "."
                            }

                            if let Some(problem) = &p.problem {
                                div { class: "alert alert-info mb-3 text-sm", "{problem}" }
                            }

                            if p.matches.is_empty() {
                                div { class: "text-sm text-base-content/70",
                                    "No agent has been silent that long. Nothing would change."
                                }
                            } else {
                                div { class: "overflow-x-auto mb-3",
                                    table { class: "table table-sm",
                                        thead {
                                            tr {
                                                th { "Computer" }
                                                th { "Silent" }
                                                th { "Status now" }
                                            }
                                        }
                                        tbody {
                                            for m in p.matches.iter() {
                                                tr { key: "{m.computers_id}",
                                                    class: if m.already_done { "opacity-50" } else { "" },
                                                    td {
                                                        div { class: "font-medium",
                                                            "{computer_label(&m.computer_name, m.computers_id)}"
                                                        }
                                                        div { class: "font-mono text-xs text-base-content/60",
                                                            "{m.agent_name.clone().unwrap_or_default()}"
                                                        }
                                                    }
                                                    td { class: "whitespace-nowrap",
                                                        match m.days_silent {
                                                            Some(d) => format!("{d} days"),
                                                            None => "never reported".to_string(),
                                                        }
                                                    }
                                                    td {
                                                        {m.status_name.clone().unwrap_or_else(|| "(none)".to_string())}
                                                        if m.already_done {
                                                            span { class: "ml-2 text-xs text-base-content/60", "already set" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            div { class: "flex flex-wrap items-center gap-3",
                                if can_apply {
                                    button {
                                        class: if armed() { "btn btn-sm btn-warning" } else { "btn btn-sm" },
                                        disabled: busy(),
                                        onclick: move |_| {
                                            if !armed() {
                                                armed.set(true);
                                                return;
                                            }
                                            armed.set(false);
                                            busy.set(true);
                                            spawn(async move {
                                                let r = api::apply_stale_agent().await;
                                                results.set(Some(r));
                                                busy.set(false);
                                                plan.restart();
                                                log.restart();
                                            });
                                        },
                                        if busy() {
                                            "Applying\u{2026}"
                                        } else if armed() {
                                            "Confirm: change {pending} computer(s)"
                                        } else {
                                            "Apply to {pending} computer(s)"
                                        }
                                    }
                                    if armed() {
                                        button { class: "btn btn-sm btn-ghost", onclick: move |_| armed.set(false), "Cancel" }
                                    }
                                } else if !p.writes_enabled {
                                    span { class: "text-xs text-base-content/60",
                                        "Dry run only: this backend runs without GLPI_INV_RULE_RUNNER_WRITES."
                                    }
                                }
                                button { class: "btn btn-sm btn-ghost", onclick: move |_| plan.restart(), "Re-check" }
                            }

                            match &*results.read() {
                                None => rsx! {},
                                Some(Err(e)) => rsx! {
                                    div { class: "alert alert-error mt-3 text-sm", "Not applied: {e}" }
                                },
                                Some(Ok(rs)) => rsx! {
                                    div { class: "mt-3 text-sm",
                                        if rs.is_empty() {
                                            "Nothing to change."
                                        }
                                        for r in rs.iter() {
                                            div { key: "{r.computers_id}",
                                                class: if r.ok { "text-success" } else { "text-error" },
                                                "{computer_label(&r.computer_name, r.computers_id)}: "
                                                if r.ok { "status set" } else { "{r.error.clone().unwrap_or_default()}" }
                                                if !r.logged {
                                                    span { class: "ml-2 text-warning", "(not logged)" }
                                                }
                                            }
                                        }
                                    }
                                },
                            }

                            RestoreHookSwitch {}

                            ActionLog { log: log.read_unchecked().clone() }
                        }
                    }
                }
            }
        }
    }
}

/// What the runner has changed, newest first, from glpi_inv.rule_actions.
///
/// The record GLPI does not keep: its history shows this app's user changed
/// a status, never which rule did it or from what.
#[component]
fn ActionLog(log: Option<Result<api::RuleActionLog, api::ApiError>>) -> Element {
    rsx! {
        div { class: "mt-5 border-t border-base-300 pt-3",
            div { class: "mb-2 text-xs font-semibold uppercase tracking-wide text-base-content/60",
                "Action log"
            }
            match log {
                None => rsx! {
                    span { class: "loading loading-spinner loading-sm" }
                },
                Some(Err(e)) => rsx! { FetchError { error: e } },
                Some(Ok(l)) if !l.configured => rsx! {
                    div { class: "text-sm text-base-content/60",
                        "No log: this backend has no database configured (GLPI_DB_URL), so \
                         applied changes are recorded only in GLPI's own history."
                    }
                },
                Some(Ok(l)) if l.actions.is_empty() => rsx! {
                    div { class: "text-sm text-base-content/60", "Nothing applied yet." }
                },
                Some(Ok(l)) => rsx! {
                    div { class: "overflow-x-auto",
                        table { class: "table table-xs",
                            thead {
                                tr {
                                    th { "When" }
                                    th { "Item" }
                                    th { "Change" }
                                }
                            }
                            tbody {
                                for a in l.actions.iter() {
                                    tr { key: "{a.id}",
                                        td { class: "whitespace-nowrap align-top",
                                            div { "{a.at}" }
                                            div { class: "text-base-content/60", "{a.rule}" }
                                        }
                                        td { class: "align-top",
                                            "{computer_label(&a.item_name, a.items_id)}"
                                        }
                                        td { class: "align-top",
                                            "{change_text(a)}"
                                            if !a.ok {
                                                div { class: "text-error", "failed: {a.error.clone().unwrap_or_default()}" }
                                            }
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

/// The swcat plugin's restore hook: shown on, off or not installed, and
/// switchable when the backend runs with GLPI_INV_SWCAT_SETTINGS_WRITES.
///
/// The hook itself runs inside GLPI (glpi-plugins/swcat/inc/status_restore.php):
/// on a computer's fresh inventory it puts back the status a stale-agent
/// action replaced, read from GLPI's own history.
#[component]
fn RestoreHookSwitch() -> Element {
    let mut hook = use_resource(|| async move { api::fetch_restore_hook().await });
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    rsx! {
        div { class: "mt-5 border-t border-base-300 pt-3",
            div { class: "mb-2 flex items-center gap-2",
                span { class: "text-xs font-semibold uppercase tracking-wide text-base-content/60",
                    "Restore on return"
                }
                InfoButton {
                    title: "Restore on return".to_string(),
                    body: "Puts a computer's status back when its agent reports again. GLPI's \
                           stale-agents setting and this runner both set a stale status such as \
                           Not reporting; neither ever undoes it, so a machine that comes back \
                           keeps the label until someone changes it. This hook undoes it."
                        .to_string(),
                    sections: restore_hook_sections(),
                    links: vec![
                        InfoLink::new("Inventory settings", "Inventory/Configuration"),
                        InfoLink::new("Statuses", "front/state.php"),
                    ],
                }
            }
            div { class: "mb-2 text-sm",
                "When a computer marked stale gets a fresh inventory, put back the status it had \
                 before - read from GLPI's own history, so nothing is guessed. Runs inside GLPI, \
                 in the swcat plugin, for GLPI's stale-agents action and this runner alike."
            }
            match &*hook.read_unchecked() {
                None => rsx! { span { class: "loading loading-spinner loading-sm" } },
                Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                Some(Ok(h)) if !h.settings.installed => rsx! {
                    div { class: "alert alert-info text-sm",
                        "Not available yet: the swcat plugin's settings table does not exist. \
                         The plugin creates it on the first GLPI page load after its code is \
                         installed (a NixOS rebuild) - open any GLPI page, then re-check here."
                    }
                },
                Some(Ok(h)) => {
                    let on = h.settings.restore_status_on_inventory;
                    let states = h.settings.restore_from_states.clone();
                    let from = if states.is_empty() {
                        "the status GLPI's stale-agents setting applies".to_string()
                    } else {
                        format!(
                            "status id {}",
                            states.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")
                        )
                    };
                    let writes = h.writes_enabled;
                    rsx! {
                        div { class: "flex flex-wrap items-center gap-3 text-sm",
                            span {
                                class: if on { "badge badge-success" } else { "badge badge-ghost" },
                                if on { "on" } else { "off" }
                            }
                            span { class: "text-base-content/70", "Restores from: {from}" }
                            if writes {
                                button {
                                    class: "btn btn-sm",
                                    disabled: busy(),
                                    onclick: move |_| {
                                        let states = states.clone();
                                        busy.set(true);
                                        error.set(None);
                                        spawn(async move {
                                            if let Err(e) = api::set_restore_hook(!on, states).await {
                                                error.set(Some(e));
                                            }
                                            busy.set(false);
                                            hook.restart();
                                        });
                                    },
                                    if on { "Switch off" } else { "Switch on" }
                                }
                            } else {
                                span { class: "text-xs text-base-content/60",
                                    "Read-only: this backend runs without GLPI_INV_SWCAT_SETTINGS_WRITES."
                                }
                            }
                        }
                        if let Some(e) = error() {
                            div { class: "alert alert-error mt-2 text-sm", "{e}" }
                        }
                    }
                }
            }
        }
    }
}

fn restore_hook_sections() -> Vec<InfoSection> {
    vec![
        InfoSection::new(
            "When it acts",
            "Only on a fresh inventory - the update that stamps last_inventory_update - of \
             a computer whose status is a stale one: the status GLPI's stale-agents setting \
             applies, or the ids set here. A person editing the computer never triggers it.",
        ),
        InfoSection::new(
            "What it restores",
            "The status the computer had before, read from GLPI's own history \
             (glpi_logs.old_id). If the history has no such change, it changes nothing - it \
             never guesses. A status someone set by hand is locked by GLPI and left alone.",
        ),
        InfoSection::new(
            "Where it runs",
            "Inside GLPI, in the swcat plugin, through GLPI's own Computer::update(), so the \
             change shows in the computer's history. An error is logged to \
             files/_log/swcat.log and never interrupts the inventory. The plugin code ships \
             with a NixOS rebuild; until its settings table exists this says Not available yet.",
        ),
        InfoSection::new(
            "The switch",
            "Off by default. It is one row in the plugin's own glpi_plugin_swcat_settings \
             table, never GLPI's. The button needs the backend started with \
             GLPI_INV_SWCAT_SETTINGS_WRITES=1; without it the state is shown read-only.",
        ),
    ]
}
