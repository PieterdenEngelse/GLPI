//! The DB page, Maria tab: the storage sub-tab. Split out of pages/db.rs on 2026-12-04.
use super::*;

/// MariaDB's storage choices, as GLPI's installer makes them.
///
/// Both panels are read out of install/mysql/glpi-12.0.0-empty.sql rather than
/// the live server. That was once a necessity - the account reached two tables
/// - and since 2026-11-13 it is a preference: the file is version-pinned and
/// re-checkable by anyone without a database at all.
#[component]
pub(super) fn MariaStorage() -> Element {
    rsx! {
        // A named link rather than the icon, for the same reason the page-level
        // one above is: this answers what the whole tab is for, and a reader who
        // does not know that has nothing to hover yet. Body only, no sections -
        // two short tabs here would be a click that reveals less than a
        // paragraph.
        div { class: "mb-2",
            InfoButton {
                label: "What is this".to_string(),
                title: "What the storage tab is".to_string(),
                body: "How MariaDB actually keeps GLPI's data, as opposed to which databases \
                       exist beside it - that is the other tab. Two things decide it, and \
                       both are settled by the installer rather than by anything \
                       configurable later: the type each column really has, and the four \
                       table-level choices repeated identically across all 447 tables \
                       (InnoDB, utf8mb4, utf8mb4_unicode_ci, ROW_FORMAT=DYNAMIC). It matters \
                       in two places a reader meets by accident. A column GLPI calls json is \
                       longtext with a CHECK constraint, because MariaDB has no JSON type, so \
                       a schema diff against another server reports a difference that is not \
                       one - GLPI's own checker rewrites it before comparing. And \
                       utf8mb4_unicode_ci folds case, so two values differing only in \
                       capitalisation collide on a UNIQUE key, which is how a custom asset \
                       definition can refuse a system name that looks unused. Everything here \
                       was read in install/mysql/glpi-12.0.0-empty.sql and in GLPI's source, \
                       so it can be re-checked without a database account at all, by \
                       anyone, on any install - which is why it stays the source even now \
                       that this app's account could query the live server instead."
                    .to_string(),
            }
        }

        div { class: "grid gap-4 items-start lg:grid-cols-2",
            Panel {
                title: "json is longtext with a constraint".to_string(),
                subtitle: "MariaDB has no JSON storage type".to_string(),
                info: "Read in the install schema and in GLPI's own schema checker. \
                       DatabaseSchemaIntegrityChecker.php line 470 carries a regex that \
                       rewrites longtext ... CHECK (json_valid(col)) back to json before \
                       comparing a live table against the expected schema - which is GLPI \
                       stating the same thing from the other direction. The two undeclared \
                       columns are glpi_forms_questions.default_value and .extra_data, both \
                       text with a comment beginning JSON."
                    .to_string(),

                p { class: "mb-3 text-sm",
                    "A "
                    code { class: "text-xs", "json" }
                    " column is a "
                    code { class: "text-xs", "longtext" }
                    " plus a "
                    code { class: "text-xs", "CHECK (json_valid(col))" }
                    ". That matters here because it decides what a direct read can and \
                     cannot do."
                }

                ul { class: "ml-5 list-disc space-y-2 text-sm",
                    li {
                        span { class: "font-medium", "SHOW CREATE TABLE will not say json. " }
                        "It reports the longtext and the constraint, so a schema diff that \
                         expects the word json reports drift that is not there. GLPI undoes \
                         this with a regex rather than trusting the type name."
                    }
                    li {
                        span { class: "font-medium", "No key, no constraint, no cascade. " }
                        "Nothing inside the document can be indexed or referenced, so a value \
                         held there is invisible to a query that does not know to look inside \
                         it, and nothing in the database protects it."
                    }
                    li {
                        span { class: "font-medium", "Declared and actual differ. " }
                        "21 columns are declared json in the 12.0.0 schema; 23 hold JSON. The \
                         other two are text with a comment saying so, which means counting by \
                         type undercounts, and those two get no json_valid check at all."
                    }
                }
            }

            Panel {
                title: "447 tables, one set of choices".to_string(),
                subtitle: "InnoDB, utf8mb4, utf8mb4_unicode_ci, ROW_FORMAT=DYNAMIC".to_string(),
                info: "Counted in install/mysql/glpi-12.0.0-empty.sql: 447 CREATE TABLE \
                       statements, all four settings identical in every one. Worth stating \
                       because a grep for the literal ENGINE=InnoDB returns 445 - \
                       glpi_validationsteps and glpi_itils_validationsteps write the clause \
                       with spaces around the equals signs, so a pattern count invites the \
                       conclusion that two tables are unpinned. They are not."
                    .to_string(),

                p { class: "mb-3 text-sm",
                    "There is no per-table variation to account for. Every table declares the \
                     same engine, charset, collation and row format."
                }

                ul { class: "ml-5 list-disc space-y-2 text-sm",
                    li {
                        span { class: "font-medium", "Nothing inherits a server default. " }
                        "Each CREATE TABLE pins all four, so the schema does not change meaning \
                         with the server's own defaults - which is what makes reading the file \
                         a substitute for querying the database."
                    }
                    li {
                        span { class: "font-medium", "utf8mb4_unicode_ci is case-insensitive. " }
                        "Comparisons and unique keys on text fold case, so two rows differing \
                         only in capitalisation collide on a UNIQUE key. The system_name \
                         uniqueness on asset definitions is one such key."
                    }
                    li {
                        span { class: "font-medium", "Count by pattern and you get 445. " }
                        "The two outliers are a whitespace style in the DDL, not a different \
                         engine. Named here because the wrong number is the easy one to reach."
                    }
                }
            }
        }
    }
}
