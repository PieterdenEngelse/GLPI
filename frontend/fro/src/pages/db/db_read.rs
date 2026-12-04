//! The DB page: the db-read tab. Split out of pages/db.rs on 2026-12-04.
use super::*;

/// Every database column this app reads, and every one it does not.
///
/// Worth a tab of its own because it is the whole cost of reading the database
/// rather than the API. The API names a field it no longer has; SQL does not -
/// a renamed column returns nothing and the page shows a blank. So the columns
/// depended on are written down where someone can compare them against a GLPI
/// release, rather than left to be discovered from an empty table.
///
/// Read from GLPI's own install SQL, not queried from the live database. That
/// was forced when the account reached two tables; since the grant was widened
/// it is a choice, and the better one - a release's schema file is the same
/// for every install and can be diffed across versions.
#[component]
pub(super) fn DbRead() -> Element {
    rsx! {
        Panel {
            title: "glpi_refusedequipments".to_string(),
            subtitle: "Granted, and read - 12 of its 14 columns".to_string(),
            info: "The submissions GLPI threw away. This is the table the refused view reads, \
                  and the only source for it anywhere. Why the columns are listed at all: \
                  Because this is the cost of reading a database instead of an API. An API \
                  that drops a field says which field; a query for a column that no longer \
                  exists just fails, and a column quietly renamed returns nothing. Every \
                  column here is treated as optional and renders blank rather than failing \
                  the page, so the failure mode is a gap on screen - which is only \
                  diagnosable if the expected columns are written down somewhere. The name \
                  is plural, and that cost a GRANT: The table is glpi_refusedequipments. \
                  GLPI pluralises its table names, so searching the source for the singular \
                  matches every occurrence of the plural as a prefix and reads back as \
                  confirmation that the singular is right. That mistake reached a real GRANT \
                  statement, which failed with \u{201c}Table glpi.glpi_refusedequipment \
                  doesn't exist\u{201d}. Where this comes from: GLPI's own install SQL for \
                  12.0.1, not the live database - which the account could now be asked, \
                  since the grant was widened, and is deliberately not. A release's file is \
                  identical on every install and diffable between versions, where a live \
                  query describes this one server only. The limit is the honest one: this \
                  list is as current as the GLPI release it was read from."
                .to_string(),
            div { class: "overflow-x-auto",
                table { class: "table table-sm",
                    thead {
                        tr {
                            th { "Column" }
                            th { "Type" }
                            th { "Used" }
                        }
                    }
                    tbody {
                        Col { name: "id".to_string(), ty: "int unsigned".to_string(), used: Some("row identity".to_string()) }
                        Col { name: "name".to_string(), ty: "varchar(255)".to_string(), used: Some("what was refused".to_string()) }
                        Col { name: "itemtype".to_string(), ty: "varchar(255)".to_string(), used: Some("what kind of thing".to_string()) }
                        Col { name: "entities_id".to_string(), ty: "int unsigned".to_string(), used: Some("the entity restriction".to_string()) }
                        Col { name: "ip".to_string(), ty: "text".to_string(), used: Some("where it came from".to_string()) }
                        Col { name: "mac".to_string(), ty: "text".to_string(), used: Some("where it came from".to_string()) }
                        Col { name: "rules_id".to_string(), ty: "int unsigned".to_string(), used: Some("which rule refused it".to_string()) }
                        Col { name: "method".to_string(), ty: "varchar(255)".to_string(), used: Some("how it was submitted".to_string()) }
                        Col { name: "serial".to_string(), ty: "varchar(255)".to_string(), used: Some("identifying the machine".to_string()) }
                        Col { name: "uuid".to_string(), ty: "varchar(255)".to_string(), used: Some("identifying the machine".to_string()) }
                        Col { name: "agents_id".to_string(), ty: "int unsigned".to_string(), used: Some("which agent sent it".to_string()) }
                        Col { name: "autoupdatesystems_id".to_string(), ty: "int unsigned".to_string(), used: None }
                        Col { name: "date_creation".to_string(), ty: "timestamp".to_string(), used: Some("when, and the sort order".to_string()) }
                        Col { name: "date_mod".to_string(), ty: "timestamp".to_string(), used: None }
                    }
                }
            }
        }

        div { class: "mt-5",
            Panel {
                title: "glpi_logs".to_string(),
                subtitle: "Granted, and not read yet - held for what is coming".to_string(),
                info: "GLPI's own change history. The grant covers it; no query in this app \
                      touches it. Why grant a table nothing reads: It was granted alongside \
                      the refused table because widening a grant later means another round \
                      of deciding. It is listed here rather than left implicit, so that an \
                      unused grant is visible rather than forgotten. Not a loose end to tidy \
                      away: The obvious audit - nothing reads it, so it should come out - is \
                      the wrong test while an app is still being built, and this page said \
                      otherwise until recently. The question is whether the capability is on \
                      its way, and this one is: a serial or a MAC that changed quietly \
                      between two inventories is the natural fourth failure beside stopped \
                      reporting, never landed and no agent. What the grant buys is the whole \
                      estate in one query, which is the part no API offers. What it would \
                      answer: What changed on an asset between two inventory runs - \
                      \u{201c}this machine's memory halved last Tuesday\u{201d}. Not \
                      strictly unanswerable without it, and this page claimed otherwise \
                      until recently: the older API returns an asset's history when asked \
                      for it by id, one machine per request. That is the same per-machine \
                      cost that sent the inventory pages to collections instead, and it is \
                      the whole difference - a question asked of the fleet, rather than of \
                      one machine at a time."
                    .to_string(),
                div { class: "overflow-x-auto",
                    table { class: "table table-sm",
                        thead {
                            tr {
                                th { "Column" }
                                th { "Type" }
                                th { "Used" }
                            }
                        }
                        tbody {
                            Col { name: "id".to_string(), ty: "int unsigned".to_string(), used: None }
                            Col { name: "itemtype".to_string(), ty: "varchar(255)".to_string(), used: None }
                            Col { name: "items_id".to_string(), ty: "int unsigned".to_string(), used: None }
                            Col { name: "itemtype_link".to_string(), ty: "varchar(255)".to_string(), used: None }
                            Col { name: "linked_action".to_string(), ty: "int".to_string(), used: None }
                            Col { name: "user_name".to_string(), ty: "varchar(255)".to_string(), used: None }
                            Col { name: "date_mod".to_string(), ty: "timestamp".to_string(), used: None }
                            Col { name: "id_search_option".to_string(), ty: "int".to_string(), used: None }
                            Col { name: "old_value".to_string(), ty: "varchar(255)".to_string(), used: None }
                            Col { name: "new_value".to_string(), ty: "varchar(255)".to_string(), used: None }
                            Col { name: "old_id".to_string(), ty: "int unsigned".to_string(), used: None }
                            Col { name: "new_id".to_string(), ty: "int unsigned".to_string(), used: None }
                        }
                    }
                }
            }
        }

        div { class: "mt-5 max-w-prose text-sm text-base-content/70",
            "No other table is granted, so no other table has a schema this app can be broken              by. The rights values on the Rights page come from GLPI's API, not from "
            span { class: "font-mono", "glpi_profilerights" }
            " - reading them over SQL would have skipped the entity filtering every other page              passes through."
        }
    }
}

/// One column, and whether this app depends on it.
#[component]
pub(super) fn Col(name: String, ty: String, used: Option<String>) -> Element {
    // Read before the match consumes it, so the row class and the cell cannot
    // disagree about whether this column is used.
    let is_read = used.is_some();
    rsx! {
        tr { class: if is_read { "" } else { "opacity-50" },
            td { class: "font-mono text-xs whitespace-nowrap", "{name}" }
            td { class: "font-mono text-xs text-base-content/60", "{ty}" }
            td {
                match used {
                    Some(why) => rsx! {
                        div { class: "flex flex-wrap items-center gap-2",
                            span { class: "badge badge-success badge-sm", "read" }
                            span { class: "text-xs text-base-content/70", "{why}" }
                        }
                    },
                    // Present in GLPI, not depended on - so a change to it
                    // cannot break this app, which is worth knowing too.
                    None => rsx! {
                        span { class: "text-xs text-base-content/50", "not read" }
                    },
                }
            }
        }
    }
}
