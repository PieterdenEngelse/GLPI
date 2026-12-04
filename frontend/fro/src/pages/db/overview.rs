//! The DB page: the Overview tab. Split out of pages/db.rs on 2026-12-04.
use super::*;

/// What the live rights report tells us about the database behind it.
#[derive(Clone, PartialEq)]
pub(super) struct DbCounts {
    profiles: usize,
    right_names: usize,

    /// Rows that actually exist in `glpi_profilerights`.
    ///
    /// Counted as the entries GLPI records a value for, which is exactly what
    /// a row is. Verified against the raw collection: 899 either way on this
    /// install. The product of the other two figures would be 909 and wrong -
    /// GLPI stores only the rows that exist, and five of the nine profiles
    /// have no row for `rule_change` or `rule_problem`.
    stored_rows: usize,
}

pub(super) fn derive(r: &RightsReport) -> DbCounts {
    use std::collections::BTreeSet;
    let names: BTreeSet<&str> = r
        .profiles
        .iter()
        .flat_map(|p| p.entries.iter().map(|e| e.name.as_str()))
        .collect();
    DbCounts {
        profiles: r.profiles.len(),
        right_names: names.len(),
        stored_rows: r
            .profiles
            .iter()
            .flat_map(|p| p.entries.iter())
            .filter(|e| e.recorded)
            .count(),
    }
}

/// The schema map: GLPI's main menu with the tables behind each entry,
/// served by the backend at /api/schema-map/view. Regenerate rebuilds it
/// from the current database and GLPI source - after a GLPI upgrade, or once
/// a plugin has added tables.
#[component]
pub(super) fn SchemaTile() -> Element {
    let mut summary = use_resource(|| async move { api::fetch_schema_summary().await });
    let mut busy = use_signal(|| false);
    let mut failed = use_signal(|| None::<String>);

    let (value, desc) = match &*summary.read_unchecked() {
        Some(Ok(s)) => (
            s.tables
                .map(|n| n.to_string())
                .unwrap_or_else(|| "?".into()),
            format!(
                "tables, built {}",
                s.generated_at
                    .clone()
                    .unwrap_or_else(|| "at an unknown time".into())
            ),
        ),
        Some(Err(e)) => ("\u{2013}".to_string(), format!("unavailable: {e}")),
        None => ("\u{2026}".to_string(), "building the map".to_string()),
    };

    let regenerate = move |_| {
        busy.set(true);
        failed.set(None);
        spawn(async move {
            match api::regenerate_schema_map().await {
                Ok(_) => summary.restart(),
                Err(e) => failed.set(Some(e)),
            }
            busy.set(false);
        });
    };

    rsx! {
        StatTile {
            title: "Schema map".to_string(),
            value,
            desc,
            body: "GLPI's main menu - Assets, Tickets, Problems, Changes and the rest - with \
                   the database tables behind each entry: the main table, the tables that are \
                   part of it, the ones attached by itemtype, and the ones it refers to. Built \
                   from this database's catalogue (information_schema, no GLPI data) and from \
                   GLPI's own source, which is where its menu, its naming rules and its \
                   itemtype lists live; GLPI declares no foreign keys. Regenerate after a GLPI \
                   upgrade or once a plugin has added tables. It only rebuilds the copy this \
                   app holds in memory and writes nothing."
                .to_string(),
            action: rsx! {
                span { class: "flex flex-wrap items-center gap-x-3 gap-y-1",
                    a {
                        class: "link link-primary",
                        href: "/api/schema-map/view",
                        target: "_blank",
                        rel: "noopener",
                        "Open \u{2197}"
                    }
                    button {
                        class: "link link-primary",
                        disabled: busy(),
                        onclick: regenerate,
                        if busy() { "Regenerating\u{2026}" } else { "Regenerate" }
                    }
                    if let Some(e) = failed() {
                        span { class: "text-error", "{e}" }
                    }
                }
            },
        }
    }
}

#[component]
pub(super) fn Counts(counts: DbCounts) -> Element {
    rsx! {
        div { class: "stats stats-vertical sm:stats-horizontal mb-5 w-full border border-base-300 bg-base-100 shadow-sm",

            SchemaTile {}

            StatTile {
                title: "Profiles".to_string(),
                value: counts.profiles.to_string(),
                desc: "in this GLPI".to_string(),
                body: "Every permission set GLPI holds. Each one is a row in its profiles \
                       table, and each gets its own set of rights."
                    .to_string(),
                links: vec![InfoLink::new("Profiles", "front/profile.php")],
            }

            StatTile {
                title: "Right names".to_string(),
                value: counts.right_names.to_string(),
                desc: "distinct permissions".to_string(),
                body: "The areas of GLPI that permission can be granted over - computers, \
                       tickets, agents, and so on. One name each, and not a fixed number: it \
                       grows. A custom asset type defined in GLPI creates a new right named \
                       after it, and a plugin can add its own, which is why this figure is \
                       counted from what GLPI reports rather than written into this page."
                    .to_string(),
            }

            StatTile {
                title: "Stored rows".to_string(),
                value: counts.stored_rows.to_string(),
                desc: "profile × right pairs".to_string(),
                body: "The actual size of the one table that holds any of this. Counted, not \
                       multiplied: GLPI stores only the pairs that exist, and profiles times \
                       rights would overstate it, because a few rights have no entry on some \
                       profiles at all. An entry that does not exist denies just as one set \
                       to zero does, but it is a different statement - nobody chose it. The \
                       Rights page marks those as “no entry”."
                    .to_string(),
            }
        }
    }
}

#[component]
pub(super) fn WhereItLives() -> Element {
    rsx! {
        Panel {
            title: "Where GLPI keeps this".to_string(),
            subtitle: "What is data, and what is program".to_string(),
            info: "Which parts of GLPI's behaviour live in its database, and which are fixed \
                  in its code. Why it is worth knowing: It decides what can be changed, by \
                  whom, and what a database account would be good for. Anything in the \
                  database can be edited by an administrator and differs between \
                  installations. Anything in the code is the same everywhere and changes \
                  only when GLPI is upgraded. This app does not read the database: \
                  Everything it shows comes through GLPI's API, as the account on the Status \
                  page. That is deliberate: the API applies the account's own permissions \
                  and its entity scope on every request, and reading the database directly \
                  would bypass both - as well as tying this app to GLPI's internal table \
                  layout across upgrades."
                .to_string(),
            div { class: "overflow-x-auto",
                table { class: "table table-sm",
                    thead {
                        tr {
                            th { "What" }
                            th { "Where it lives" }
                        }
                    }
                    tbody {
                        Row {
                            what: "The value of every right, per profile".to_string(),
                            where_: "Database".to_string(),
                            detail: "glpi_profilerights".to_string(),
                            in_db: true,
                        }
                        Row {
                            what: "Whether the API is switched on at all".to_string(),
                            where_: "Database".to_string(),
                            detail: "glpi_configs".to_string(),
                            in_db: true,
                        }
                        Row {
                            what: "Who may sign in to the current API".to_string(),
                            where_: "Database".to_string(),
                            detail: "glpi_oauthclients and its token tables".to_string(),
                            in_db: true,
                        }
                        Row {
                            what: "Who may sign in to the older API".to_string(),
                            where_: "Database".to_string(),
                            detail: "glpi_apiclients - token, address range, entity".to_string(),
                            in_db: true,
                        }
                        Row {
                            what: "Which addresses the API offers".to_string(),
                            where_: "Code".to_string(),
                            detail: "declared on each handler in PHP".to_string(),
                            in_db: false,
                        }
                        Row {
                            what: "Which fields each address returns".to_string(),
                            where_: "Code".to_string(),
                            detail: "written out in PHP beside the handler".to_string(),
                            in_db: false,
                        }
                        Row {
                            what: "Which right an address requires".to_string(),
                            where_: "Code".to_string(),
                            detail: "a fixed property on the item's class".to_string(),
                            in_db: false,
                        }
                        Row {
                            what: "Which tab and block a right appears under".to_string(),
                            where_: "Code".to_string(),
                            detail: "the profile form's own definition".to_string(),
                            in_db: false,
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn Row(what: String, where_: String, detail: String, in_db: bool) -> Element {
    rsx! {
        tr {
            td { class: "text-sm", "{what}" }
            td {
                div { class: "flex flex-wrap items-center gap-2",
                    span {
                        class: if in_db {
                            "badge badge-success badge-sm"
                        } else {
                            "badge badge-ghost badge-sm"
                        },
                        "{where_}"
                    }
                    span { class: "font-mono text-xs text-base-content/60", "{detail}" }
                }
            }
        }
    }
}

#[component]
pub(super) fn NotInTheDatabase() -> Element {
    rsx! {
        Panel {
            title: "What a database account would not give you".to_string(),
            subtitle: "The question this page exists to settle".to_string(),
            info: "Four things that are commonly assumed to be in the database and are not. \
                   Each was looked for in both of GLPI's APIs, in the machine-readable \
                   description the API publishes of itself, and in GLPI's own command-line \
                   tool: none of the four is available by any of those routes, and none is in \
                   the database either - they are all fixed in the program. So a database \
                   account is the wrong tool for discovering or changing what the API does. \
                   It would help only for reading data the API declines to expose - a \
                   different question, with its own cost, since it steps around the \
                   permission and entity checks every API request applies."
                .to_string(),

            ul { class: "ml-5 list-disc space-y-2 text-sm",
                li {
                    span { class: "font-medium", "The list of addresses the API serves. " }
                    "Each one is declared on its handler in GLPI's code. Nothing in the "
                    "database decides that an address exists."
                }
                li {
                    span { class: "font-medium", "The fields each address returns. " }
                    "Written out by hand beside the handler, which is why two addresses over "
                    "the same kind of record can return different fields."
                }
                li {
                    span { class: "font-medium", "Which right an address requires. " }
                    "A fixed property on the class behind it. Worth knowing because the name "
                    "is often not the one you would guess from the address, and because a "
                    "refusal never tells you which right was missing - that is what the "
                    "Rights page is for."
                }
                li {
                    span { class: "font-medium", "Which tab a right appears under. " }
                    "This one exists only inside the function that draws the profile form. "
                    "The Rights page groups by it anyway, using a copy taken from GLPI "
                    "itself - and says so when that copy and GLPI disagree, rather than "
                    "filing a right under the wrong heading."
                }
            }
        }
    }
}

#[component]
pub(super) fn CustomObjects() -> Element {
    rsx! {
        Panel {
            title: "The one exception".to_string(),
            subtitle: "Custom asset and dropdown types".to_string(),
            info: "Custom types are the one case where defining something in GLPI's database \
                  creates both a new API address and a new right. How it works: A custom \
                  type is a row describing it. GLPI builds the class for that type when it \
                  starts, taking the right's name from the row - so a type whose internal \
                  name is kiosk gets a right called asset_kiosk - and keeps the rights table \
                  in step as the definition's profiles are edited. No code changes. Why it \
                  is worth flagging: It means the API's address list is not fixed, and \
                  neither is the set of rights. Anything that treats either as a constant - \
                  including a page like this one - is wrong in principle. It is also why the \
                  figures above are counted from GLPI rather than written down here. Not \
                  observed here: This installation defines no custom types, so the addresses \
                  exist as templates with nothing behind them. The behaviour described above \
                  was read in GLPI's source and confirmed only as far as the empty result; \
                  it has never been watched happen on this box."
                .to_string(),
            p { class: "max-w-prose text-sm text-base-content/80",
                "Define a custom asset type called Kiosk in GLPI and three things appear "
                "together, with no change to this app or to GLPI's code: an API address for "
                "it, a right called "
                span { class: "font-mono", "asset_kiosk" }
                ", and that right's entries for every profile. It would show up on the "
                "Rights page by itself, under "
                "\u{201c}Not on the profile form\u{201d} until the grouping copy is "
                "refreshed. Two kinds never move from there: an inactive custom asset type, "
                "and any custom dropdown type. GLPI builds the profile form from its active "
                "asset definitions only and never adds dropdown definitions to it, while "
                "creating the rights for both - so those are granted and enforced but appear "
                "on no form, and no refresh will place them."
            }
        }
    }
}
