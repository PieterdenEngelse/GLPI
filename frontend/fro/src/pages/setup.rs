//! Setup: a page of tiles, one per area of the install's upkeep.
use crate::components::{InfoButton, InfoLink, InfoSection};
use dioxus::prelude::*;

/// The Security tile's tables, grouped. From GLPI 12.0.1's
/// install/mysql/glpi-empty.sql; GLPI has no "security" category of its own,
/// so the grouping is this app's.
const SECURITY_TABLES: &[(&str, &[&str])] = &[
    (
        "OAuth",
        &[
            "glpi_oauthclients",
            "glpi_oauth_access_tokens",
            "glpi_oauth_refresh_tokens",
            "glpi_oauth_auth_codes",
        ],
    ),
    (
        "Sign-in sources",
        &[
            "glpi_authldaps",
            "glpi_authldapreplicates",
            "glpi_authmails",
            "glpi_ssovariables",
            "glpi_apiclients",
        ],
    ),
    (
        "Sessions and tokens",
        &[
            "glpi_users_sessions",
            "glpi_users_sessionhistories",
            "glpi_usertokens",
            "glpi_sharetokens",
        ],
    ),
    ("Rights", &["glpi_profiles", "glpi_profilerights"]),
];

#[component]
pub fn Setup() -> Element {
    rsx! {
        section { class: "grid gap-3 sm:grid-cols-2 lg:grid-cols-3",
            div { class: "rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
                div { class: "flex items-center gap-2",
                    span { class: "text-sm font-semibold", "Maintenance" }
                    // Every claim below is from GLPI 12.0.1:
                    // Glpi/Kernel/Listener/RequestListener/CheckMaintenanceListener.php
                    // (all main requests, no rights check on skipMaintenance),
                    // CronTask::launch and front/cron.php (tasks stop),
                    // Glpi/Console/Maintenance/ (the CLI commands).
                    InfoButton {
                        title: "Maintenance mode".to_string(),
                        body: "GLPI's switch for taking itself offline during an upgrade or \
                               a restore. Nothing is deleted or changed."
                            .to_string(),
                        sections: vec![
                            InfoSection::new(
                                "While it is on",
                                "Every GLPI page shows a \"down for maintenance\" notice, \
                                 with the message typed beside the switch. Automatic \
                                 actions stop running. GLPI's API answers with the same \
                                 notice, so what this app reads through GLPI fails too.",
                            ),
                            InfoSection::new(
                                "Getting back in",
                                "Add ?skipMaintenance=1 to any GLPI address. It is not a \
                                 password: anyone who knows it gets through. From the \
                                 command line: php bin/console glpi:maintenance:disable.",
                            ),
                        ],
                        links: vec![InfoLink::new("GLPI general setup", "front/config.form.php")],
                    }
                }
            }
            div { class: "rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
                div { class: "flex items-center gap-2",
                    span { class: "text-sm font-semibold", "Debug" }
                    // GLPI 12.0.1: the Search tab is
                    // js/src/vue/Debug/Widget/SearchOptions.vue (column
                    // headings, click-to-sort, the manual-input toggle). Its
                    // itemtype list is ajax/debug.php get_itemtypes, which
                    // filters get_declared_classes() - the classes loaded for
                    // that request, not every type.
                    InfoButton {
                        title: "Debug".to_string(),
                        body: String::new(),
                        sections: vec![
                            InfoSection::new(
                                    "Search",
                                    "Pick an item type in the Itemtype dropdown, for example \
                                     Computer, Agent or Ticket. The dropdown lists the item \
                                     types GLPI has loaded, which is usually most but not all \
                                     of them. A button beside it switches to a text field for \
                                     typing any type, including plugin types.\n\n\
                                     The table that comes up has one row per field GLPI can \
                                     search or show for that type:",
                                )
                                .with_table(
                                    &[
                                        (
                                            "Search ID",
                                            "GLPI's number for the field, as used in search URLs and the API",
                                        ),
                                        ("Name", "the label shown in GLPI"),
                                        ("Table", "the database table the value comes from"),
                                        ("Field", "the column in that table"),
                                        (
                                            "Link Field",
                                            "the column that joins it to the item, such as computers_id",
                                        ),
                                        ("Datatype", "text, date, dropdown, and so on"),
                                        (
                                            "Searchable / Massive Action",
                                            "whether it can be searched on, or bulk-edited",
                                        ),
                                    ],
                                    "Click a column heading to sort by it. Sorting by Table \
                                     groups the fields by database table.\n\n\
                                     Its limit is that it only covers fields GLPI offers for \
                                     searching. Columns GLPI never exposes, and tables with no \
                                     item type of their own (such as link tables), won't \
                                     appear. For every table and column, you still need \
                                     glpi-empty.sql or one of the diagram generators.",
                                ),
                        ],
                    }
                }
                // GLPI 12.0.1 templates/layout/parts/user_header.html.twig:
                // the entry is behind has_profile_right('config', UPDATE).
                p { class: "mt-1 text-sm",
                    "Click your name at the top right of GLPI and look for \"Debug mode\", \
                     which only appears for an account allowed to use it."
                }
            }
            div { class: "rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
                div { class: "text-sm font-semibold", "Security" }
                for (group , tables) in SECURITY_TABLES.iter() {
                    div { key: "{group}", class: "mt-2",
                        div { class: "text-xs font-medium text-base-content/60", "{group}" }
                        for t in tables.iter() {
                            div { key: "{t}", class: "font-mono text-xs text-base-content/80", "{t}" }
                        }
                    }
                }
            }
        }
    }
}
