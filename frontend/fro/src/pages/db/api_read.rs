//! The DB page: the api-read tab (fields, schema, rsql). Split out of pages/db.rs on 2026-12-04.
use super::*;

/// Why a withheld field is still a rights question, said on screen.
///
/// The table moved off the Rights page; the reason it was there has not gone
/// anywhere. Without this line a reader who finds a suppressed field here has
/// no idea the remedy is a profile right two pages away.
pub(super) const RIGHTS_NOTE: &str =
    "A withheld field is a permissions fact, not a schema one: GLPI \
declares the field and this account may not read it. Which right it wants, and which profile \
would grant it, is on the Rights page - this tab only establishes that something promised did \
not arrive.";

/// What this app reads out of GLPI's API - the other half of `DbRead`.
///
/// Two things, because the tab answers two questions. What the API declares
/// is the catalogue: hundreds of schemas, which is the figure that makes the
/// audited slice legible as a slice. What actually arrives is the audit, over
/// the five paths this app really reads.
///
/// It moved here from the Rights page, and the comment it arrived with made
/// the opposite case - that it belonged beside rights because a withheld
/// field is a permissions phenomenon and not a schema one. That reading is
/// still true and is why `RIGHTS_NOTE` below says so on screen. What changed
/// is the question this page now asks: everything this app reads out of GLPI,
/// sorted by where it comes from. A field the API declares and withholds is
/// an answer to that, and the pairing with `db-read` is what makes the two
/// kinds of "schema" distinguishable at all.
///
/// GLPI's HL schemas carry `x-rights-conditions`, and a field the account may
/// not read is simply absent from an otherwise successful 200. Every field in
/// this app is `Option` by design, so that lands on screen as a blank cell -
/// which looks like missing data in GLPI rather than missing permission here.
/// 12.0.1 adds ten more such conditions than 11.0.12 has, so this stops being
/// theoretical at the upgrade. See backend/src/glpi/schema_check.rs.
#[component]
pub(super) fn ApiRead(sub: String) -> Element {
    let report = use_resource(|| async move { api::fetch_field_gaps().await });

    // Only when there is a document to list. An empty catalogue and an absent
    // one are different answers, and the panel below says nothing rather than
    // rendering an empty table that reads as "GLPI declares no schemas".
    let catalogue = match &*report.read_unchecked() {
        Some(Ok(r)) if r.doc_available && !r.catalogue.is_empty() => Some(r.catalogue.clone()),
        _ => None,
    };

    // Zeroed while the fetch is in flight or if it failed. The RSQL reference
    // renders either way and simply withholds the two counts - the grammar is
    // not contingent on this install answering.
    let reach = match &*report.read_unchecked() {
        Some(Ok(r)) => r.filter_reach,
        _ => api::FilterReach::default(),
    };

    // The strip is drawn by the page, in SubTabs, so it shares the page tabs'
    // line instead of owning one.
    let at = nav::API_SUBS
        .iter()
        .position(|(n, _)| *n == sub)
        .unwrap_or(0);

    rsx! {

        if at == 1 {
            match catalogue {
                Some(rows) => rsx! { Catalogue { rows } },
                // The fetch states live on the fields tab, which is the
                // default; saying it twice would be two places to keep honest.
                None => rsx! {
                    div { class: "text-sm text-base-content/60",
                        "The schema list is read from GLPI's own API document and is not "
                        "available right now. The fields tab says why."
                    }
                },
            }
        } else if at == 2 {
            Rsql { reach }
        } else {
        Panel {
            title: "Fields the API withholds".to_string(),
            subtitle: "Declared against received".to_string(),
            info: "A call can succeed and still be short a field. GLPI drops fields the \
                  account may not read instead of refusing the request, so this compares \
                  what GLPI's own schema promises against what actually arrived. Why this is \
                  not visible anywhere else: A withheld field is absent, not null, and this \
                  app makes every field optional on purpose so that a drifting GLPI degrades \
                  to a blank cell instead of a failed page. That is the right trade and it \
                  is exactly what hides this: the cell looks like data GLPI does not have, \
                  rather than data this account may not see. Where the comparison comes \
                  from: GLPI publishes its own OpenAPI document, and it is generated from \
                  the schema declarations rather than from the caller's rights - so it lists \
                  every field, while the response carries only the permitted ones. The \
                  difference between the two is the answer, and no second source is needed. \
                  Write-only fields are not counted: A password field is declared and is \
                  never returned to anybody. Counting those would report a permanent problem \
                  on every call, so they are excluded and listed separately where present. \
                  What it cannot tell you: Only top-level fields: a withheld key inside a \
                  nested object is invisible to it. And it reports that a promised field did \
                  not arrive, never why - a field held back by rights and a field GLPI \
                  stopped sending are both simply missing. Nothing arriving to compare \
                  against is reported as unknown rather than as clean."
                .to_string(),
            match &*report.read_unchecked() {
                None => rsx! {
                    div { class: "flex items-center gap-2 text-base-content/60",
                        span { class: "loading loading-spinner loading-sm" }
                        "Comparing against GLPI's schema…"
                    }
                },
                Some(Err(e)) => rsx! {
                    div { class: "alert alert-error",
                        div {
                            div { class: "font-semibold", "The comparison could not be made." }
                            div { class: "text-sm",
                                "This says nothing about the fields themselves - only that the "
                                "check failed. Every other tab is unaffected."
                            }
                            pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{e}" }
                        }
                    }
                },
                Some(Ok(r)) if !r.doc_available => rsx! {
                    // Not an error: an install that does not publish a schema
                    // cannot be checked this way, and saying so beats implying
                    // every endpoint came back complete.
                    div { class: "alert alert-info",
                        div {
                            div { class: "font-semibold", "GLPI served no usable schema document." }
                            div { class: "text-sm",
                                "Nothing could be compared, so nothing is claimed. This is not "
                                "the same as finding no withheld fields."
                            }
                        }
                    }
                },
                Some(Ok(r)) => {
                    let withheld: usize = r.reports.iter().map(|s| s.gaps.len()).sum();
                    rsx! {
                        div { class: "mb-4 flex flex-wrap items-center gap-2 text-sm",
                            if withheld == 0 {
                                span { class: "badge badge-success badge-sm", "complete" }
                                span { class: "text-base-content/70",
                                    "Every field {r.reports.len()} endpoint(s) promise arrived."
                                }
                            } else {
                                span { class: "badge badge-warning badge-sm", "{withheld} withheld" }
                                span { class: "text-base-content/70",
                                    "Named below, with the endpoint each belongs to."
                                }
                            }
                        }

                        div { class: "overflow-x-auto",
                            table { class: "table table-sm",
                                thead {
                                    tr {
                                        th { "Schema" }
                                        th { "State" }
                                        th { class: "text-right", "Readable" }
                                        th { class: "text-right", "Received" }
                                        th { "Fields" }
                                    }
                                }
                                tbody {
                                    for s in r.reports.iter() {
                                        FieldGapRow { report: s.clone() }
                                    }
                                }
                            }
                        }
                    }
                },
            }
        }

        div { class: "mt-2 max-w-prose text-xs text-base-content/60", "{RIGHTS_NOTE}" }
        }
    }
}

/// One audited endpoint.
#[component]
pub(super) fn FieldGapRow(report: api::SchemaReport) -> Element {
    // Unknown is deliberately not styled as a success. "Could not tell" and
    // "nothing wrong" are different answers and must not share a colour.
    let (badge, label) = match report.state.as_str() {
        "ok" => ("badge-success", "ok"),
        "attention" => ("badge-warning", "withholding"),
        _ => ("badge-ghost", "unknown"),
    };

    rsx! {
        tr {
            td { class: "font-mono text-xs", "{report.schema}" }
            td { span { class: "badge {badge} badge-sm", "{label}" } }
            td { class: "text-right tabular-nums", "{report.readable}" }
            td { class: "text-right tabular-nums", "{report.received}" }
            td { class: "text-xs",
                if report.gaps.is_empty() {
                    span { class: "text-base-content/50", "\u{2014}" }
                } else {
                    div { class: "flex flex-wrap gap-1",
                        for g in report.gaps.iter() {
                            span {
                                class: if g.kind == "suppressed" {
                                    "badge badge-warning badge-outline badge-sm font-mono"
                                } else {
                                    "badge badge-info badge-outline badge-sm font-mono"
                                },
                                title: if g.kind == "suppressed" {
                                    "Declared and readable, but absent - this account is missing the right it wants"
                                } else {
                                    "Arrived without being declared - this app's view of the endpoint is behind GLPI's"
                                },
                                "{g.field}"
                            }
                        }
                    }
                }
                if !report.write_only.is_empty() {
                    div { class: "mt-1 text-base-content/50",
                        "write-only, excluded: {report.write_only.join(\", \")}"
                    }
                }
            }
        }
    }
}

/// Every schema GLPI's document declares, counted but never compared.
///
/// The denominator, and the only reason it is on screen: five schemas are
/// audited above, and "five endpoints came back complete" reads as "the API is
/// complete" unless the size of the list they were drawn from is visible.
#[component]
pub(super) fn Catalogue(rows: Vec<api::SchemaSummary>) -> Element {
    let total = rows.len();
    let audited = rows.iter().filter(|r| r.audited).count();

    rsx! {
        Panel {
            title: "Every schema the API declares".to_string(),
            subtitle: format!("{total} declared, {audited} of them audited"),
            info: "GLPI's API publishes a description of itself, and this is the whole of \
                  what it describes. Every name here is the shape of an API response - not a \
                  database table, and not one of the tables under db-read. Why the whole \
                  list is here: Because it is the denominator. The audit above covers five \
                  schemas, and five clean endpoints read as a clean API unless you can see \
                  how many there are. The count is taken from the document on every load \
                  rather than written down here, because a number nobody re-checks rots into \
                  a lie. Why there is no Received column: Because it would cost one request \
                  per schema - hundreds against one install - where the audited five cost \
                  five. A figure that cannot be had cheaply is left out rather than \
                  estimated from whatever the first page of a collection happened to carry. \
                  Declared, readable, write-only: Declared is every property the schema \
                  names. Write-only ones are never returned to anybody - a password field is \
                  the clear case - so readable is what a caller could actually expect back, \
                  and it is the number the audit compares against. They are split rather \
                  than summed so a schema that is mostly write-only cannot look like one \
                  that withholds. Not the same thing as db-read: db-read lists the two \
                  tables of GLPI's database this app reads, by column. This lists response \
                  shapes from GLPI's API. Nothing here is a table, nothing there is an \
                  endpoint, and both are called a schema by somebody - which is why they are \
                  two tabs on one page rather than one list."
                .to_string(),
            // Capped and scrolled rather than laid out full: at this length the
            // list is something you look a name up in, and a page that scrolls
            // for hundreds of rows buries everything under it.
            div { class: "max-h-96 overflow-y-auto overflow-x-auto",
                table { class: "table table-sm table-pin-rows",
                    thead {
                        tr {
                            th { "Schema" }
                            th { class: "text-right", "Declared" }
                            th { class: "text-right", "Readable" }
                            th { class: "text-right", "Write-only" }
                            th { "Audited" }
                        }
                    }
                    tbody {
                        for r in rows.iter() {
                            CatalogueRow { key: "{r.schema}", row: r.clone() }
                        }
                    }
                }
            }
        }
    }
}

/// One declared schema.
#[component]
pub(super) fn CatalogueRow(row: api::SchemaSummary) -> Element {
    rsx! {
        tr {
            td { class: "font-mono text-xs whitespace-nowrap", "{row.schema}" }
            td { class: "text-right text-xs tabular-nums", "{row.declared}" }
            td { class: "text-right text-xs tabular-nums", "{row.readable}" }
            td {
                class: if row.write_only > 0 { "text-right text-xs tabular-nums" } else { "text-right text-xs tabular-nums text-base-content/40" },
                "{row.write_only}"
            }
            td {
                if row.audited {
                    span { class: "badge badge-success badge-sm", "audited" }
                } else {
                    // Not a failing: five paths are what this app reads. An
                    // unaudited schema is one nothing here asks GLPI for.
                    span { class: "text-xs text-base-content/40", "not read" }
                }
            }
        }
    }
}

/// Every operator GLPI's RSQL parser defines - not only the ones this app
/// reaches for.
///
/// Token, GLPI's own description, whether a value follows, and whether it
/// needs 12.0.1. Read out of `src/Glpi/Api/HL/RSQL/Parser.php` in both
/// releases and diffed: 16 operators in 11.0.12, 18 in 12.0.1, the truthy
/// pair being the whole of the difference. Order is the parser's own, because
/// that is what a reader diffing this against a GLPI release will see.
pub(super) const OPERATORS: &[(&str, &str, bool, bool)] = &[
    ("==", "equivalent to", true, false),
    ("!=", "not equivalent to", true, false),
    ("=in=", "in", true, false),
    ("=out=", "not in", true, false),
    ("=lt=", "less than", true, false),
    ("=le=", "less than or equal to", true, false),
    ("=gt=", "greater than", true, false),
    ("=ge=", "greater than or equal to", true, false),
    ("=like=", "like", true, false),
    ("=ilike=", "case insensitive like", true, false),
    ("=isnull=", "is null", false, false),
    ("=notnull=", "is not null", false, false),
    ("=empty=", "is empty", false, false),
    ("=notempty=", "is not empty", false, false),
    ("=notlike=", "not like", true, false),
    ("=notilike=", "case insensitive not like", true, false),
    ("=istruthy=", "is truthy", false, true),
    ("=isnottruthy=", "is not truthy", false, true),
];

/// The grammar around the operators: what joins terms, what groups them, and
/// what has to be escaped.
///
/// From `RSQL/Lexer.php` - its own constants, not inferred from examples.
pub(super) const GRAMMAR: &[(&str, &str, &str)] = &[
    (";", "and", "name==\"web01\";is_deleted=istruthy="),
    (",", "or", "name==\"web01\",name==\"web02\""),
    (
        "( )",
        "group, and the value list =in= takes",
        "states_id=in=(1,2,3)",
    ),
    ("\\", "escape, in an unquoted value", "name==foo\\;bar"),
    (
        "\" or \u{27}",
        "quote a value, either kind",
        "name==\u{27}web 01\u{27}",
    ),
    (
        "a-z 0-9 _ .",
        "what a property name may contain",
        "user.name==\"pde\"",
    ),
];

/// The whole RSQL surface GLPI offers, against the sliver of it in use.
///
/// Reference rather than telemetry, like db-read - except the two reach
/// figures, which are read live off the same API document the other tabs use.
/// A filter is the difference between asking GLPI a question and fetching a
/// collection to answer it here, so what the language can express is worth
/// writing down in full rather than discovering one operator at a time.
#[component]
pub(super) fn Rsql(reach: api::FilterReach) -> Element {
    let mut t = use_signal(|| 0usize);

    rsx! {
        // Above the strip and named rather than an icon, by the same rule as
        // the Overview tab's own link: what it heads off is a misreading of
        // the page's title, which a reader has made before there is anything
        // on the page to hover. The R has been read as Rust more than once,
        // and this app's own builder being a .rs file is what makes that easy.
        div { class: "mb-3",
            InfoButton {
                label: "What RSQL is".to_string(),
                title: "RESTful Service Query Language, not Rust SQL".to_string(),
                body: "The R is RESTful: RSQL is the RESTful Service Query Language, and it \
                       is an extension of FIQL, the Feed Item Query Language. GLPI's own \
                       lexer says so in its header - src/Glpi/Api/HL/RSQL/Lexer.php:41 \
                       describes itself as parsing an RSQL query, \u{201c}extension of \
                       FIQL\u{201d}, into tokens. Nothing about it is Rust, and it predates \
                       this app and its language entirely. Where each half runs: an RSQL \
                       string is a value in an HTTP query parameter, and the thing that \
                       executes it is PHP - GLPI's RSQL/Parser.php, on GLPI's side of the \
                       wire, turning the filter into SQL against GLPI's own schema. This \
                       app never parses one. The Rust in the picture is incidental: \
                       backend/src/glpi/rsql.rs builds the filter string this app sends, \
                       and it is Rust only because the whole backend is - it would be the \
                       same language in any other client. Nor is RSQL anything the database \
                       knows: MariaDB speaks SQL and has no notion of RSQL, so a filter \
                       means something only to the API in front of it, which is the \
                       distinction the whole of this tab rests on."
                    .to_string(),
            }
        }

        // The only tab strip left on this page, and the one level the sidebar
        // deliberately does not take: these four are local view state, not
        // part of the URL, so there is nothing for a menu entry to link to.
        // Lifted rather than bordered or boxed, which is what it has always
        // been - it used to be the third of three rows and the styling was
        // what told a reader which level a click had moved.
        div { role: "tablist", class: "tabs tabs-sm tabs-lift mb-2 w-fit",
            button {
                role: "tab",
                class: if t() == 0 { "tab tab-active" } else { "tab" },
                onclick: move |_| t.set(0),
                "operator"
            }
            button {
                role: "tab",
                class: if t() == 1 { "tab tab-active" } else { "tab" },
                onclick: move |_| t.set(1),
                "grammar"
            }
            button {
                role: "tab",
                class: if t() == 2 { "tab tab-active" } else { "tab" },
                onclick: move |_| t.set(2),
                "use"
            }
        }

        if t() == 1 {
            Grammar {}
        } else if t() == 2 {
            Usage { reach }
        } else {
            Operators {}
        }
    }
}

/// Every operator the parser defines - the operator tab.
#[component]
pub(super) fn Operators() -> Element {
    rsx! {
        Panel {
            title: "Operators".to_string(),
            subtitle: format!("All {} GLPI defines, whether or not this app uses them", OPERATORS.len()),
            info: "RSQL is the filter language GLPI's API takes in its filter parameter. \
                  These are every operator its parser defines - the full surface, not the \
                  part this app currently builds. Where this list comes from: GLPI's own \
                  parser, read in the source of both releases and diffed - 16 operators in \
                  11.0.12 and 18 in 12.0.1. It is not read from the API document, because \
                  the document does not contain it: the filter parameter is described there \
                  in full as \u{201c}RSQL query string\u{201d} and names no operator at all. \
                  Two of them need 12.0.1: =istruthy= and =isnottruthy= are the only \
                  operators 12.0.1 adds. An install still on 11.0.12 answers them with an \
                  RSQL error rather than ignoring them, so the failure is loud either way - \
                  which is the useful kind. Case, and what empty means: =like= is matched \
                  against a BINARY cast and is therefore case sensitive, where =ilike= is \
                  not; that is the only difference between them. =empty= covers both the \
                  empty string and NULL, where =isnull= covers only NULL - so a column \
                  holding \u{27}\u{27} answers =empty= and not =isnull=. All eighteen are \
                  reachable from this app: The filter builder in this app covers every \
                  operator listed here, including the two that need 12.0.1, and flags those \
                  so a caller can avoid them on an older install. What it does not do is \
                  guess: values are always quoted and escaped, because an unquoted value \
                  containing a semicolon or a comma silently changes the shape of the query \
                  rather than failing."
                .to_string(),
            div { class: "overflow-x-auto",
                table { class: "table table-sm",
                    thead {
                        tr {
                            th { "Operator" }
                            th { "Means" }
                            th { "Value" }
                            th { "Since" }
                        }
                    }
                    tbody {
                        for (token, means, takes_value, only_12) in OPERATORS.iter() {
                            tr { key: "{token}",
                                td { class: "font-mono text-xs whitespace-nowrap", "{token}" }
                                td { class: "text-xs", "{means}" }
                                td { class: "text-xs",
                                    if *takes_value {
                                        span { class: "text-base-content/70", "a value follows" }
                                    } else {
                                        // Not a missing value - the operator is
                                        // complete on its own, and appending one
                                        // makes GLPI reject the term.
                                        span { class: "text-base-content/50", "none" }
                                    }
                                }
                                td {
                                    if *only_12 {
                                        span { class: "badge badge-warning badge-sm", "12.0.1" }
                                    } else {
                                        span { class: "text-xs text-base-content/50", "11.0.12" }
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

/// What joins, groups and quotes a term - the grammar tab.
#[component]
pub(super) fn Grammar() -> Element {
    rsx! {
        Panel {
            title: "Grammar".to_string(),
            subtitle: "What joins terms, and what must be escaped".to_string(),
            info: "An operator on its own is not a query. These are the characters that \
                  combine terms, group them, and quote a value - every one of them from \
                  GLPI's lexer rather than from an example that happened to work. Why \
                  escaping is the whole hazard: An unquoted value runs until the next \
                  unescaped comma, semicolon or closing parenthesis. So a computer named \
                  foo;bar, interpolated straight into a filter, does not fail - it becomes \
                  two terms joined by AND, and the answer comes back wrong and plausible. \
                  Quoting and escaping is why this app builds filters rather than formatting \
                  them. Dots reach into joined records: A property name may contain dots, \
                  and GLPI resolves the path across the joins its schema declares - so \
                  user.name filters computers by the name of the user they are assigned to, \
                  in one request. That is the part worth knowing: the filter is not \
                  restricted to the columns of one table."
                .to_string(),
            div { class: "overflow-x-auto",
                table { class: "table table-sm",
                    thead {
                        tr {
                            th { "Token" }
                            th { "Means" }
                            th { "Example" }
                        }
                    }
                    tbody {
                        for (token, means, example) in GRAMMAR.iter() {
                            tr { key: "{means}",
                                td { class: "font-mono text-xs whitespace-nowrap", "{token}" }
                                td { class: "text-xs", "{means}" }
                                td { class: "font-mono text-xs break-all text-base-content/70", "{example}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Where a filter may be used, and the three ways it is refused - the use tab.
///
/// The only one of the three that depends on the fetch: its counts come off
/// the live document, where the operators and the grammar are read from GLPI's
/// source and hold whether or not this install answers.
#[component]
pub(super) fn Usage(reach: api::FilterReach) -> Element {
    rsx! {
        Panel {
            title: "Reach, and what it refuses".to_string(),
            subtitle: if reach.operations_total > 0 {
                format!(
                    "{} of {} operations take a filter, across {} paths",
                    reach.operations, reach.operations_total, reach.paths
                )
            } else {
                "Counts unavailable - the reference below is unaffected".to_string()
            },
            info: "Which calls can be filtered at all, and the three ways GLPI rejects a \
                  filter it will not run. The counts are live: Read off GLPI's own API \
                  document on this install each time the tab opens, not written down here - \
                  the same rule the rest of this page follows. Zero means the document could \
                  not be read, which the fields tab explains; it does not mean filtering is \
                  unavailable. Mapped properties are refused: A property GLPI computes from \
                  another one - declared x-mapped-from in its schema - cannot be filtered, \
                  and the request fails with \u{201c}Mapped properties cannot be used in \
                  RSQL\u{201d}. There are 43 such declarations in 12.0.1 against 31 in \
                  11.0.12, so the surface grows at the upgrade. None of them are \
                  discoverable from the document: it strips the extension, so the only way \
                  to know a property is unfilterable is to filter on it and read the error. \
                  The three refusals: Unknown property, unknown operator, and mapped \
                  property. All three name the offending term rather than failing the whole \
                  call silently, which is the one respect in which this is friendlier than \
                  the database: a filter that cannot run says so."
                .to_string(),
            div { class: "max-w-prose space-y-2 text-sm text-base-content/70",
                p {
                    "Filtering is a GET-only affair, and the "
                    // The document is GLPI's own, and it is worth opening: the
                    // claim being made about it is that it says almost nothing,
                    // which a reader should be able to check in one click
                    // rather than take on trust. Points at the Swagger UI
                    // rather than doc.json, which is 4.6 MB of it.
                    match crate::glpi_link::link("api.php/v2.3/doc") {
                        Some(h) => rsx! {
                            a {
                                class: "link link-primary",
                                href: "{h}",
                                target: "_blank",
                                rel: "noopener noreferrer",
                                title: "GLPI High-Level REST API 2.3.0 - GLPI's own OpenAPI document",
                                "document ↗"
                            }
                        },
                        // GLPI's address is not known yet, so the sentence
                        // still reads - it just does not link anywhere.
                        None => rsx! { "document" },
                    }
                    " describes the "
                    span { class: "font-mono text-xs", "filter" }
                    " parameter in its entirety as "
                    span { class: "italic", "\u{201c}RSQL query string\u{201d}" }
                    " - no operator, no grammar, no mention of what cannot be filtered. "
                    "Everything above this line is why that sentence is not enough to use it."
                }
                p {
                    "What it buys: a question GLPI answers in one request instead of a "
                    "collection walked here and mostly discarded. The software list on "
                    "this install is 1330 rows in three requests to answer things a "
                    "filter would answer in one."
                }
            }
        }
    }
}
