//! The DB page, Maria tab: the heidi sub-tab. Split out of pages/db.rs on 2026-12-04.
use super::*;

/// The fourth sub-tab, named for HeidiSQL - the client this server is reached
/// with from the desktop, as distinct from the three sub-tabs beside it, which
/// are all about the server itself.
///
/// Three links, and all three answer a question HeidiSQL's own grids provoke
/// and then answer worst - every one of them a count that is easy to read off
/// the screen wrong:
///
/// - **plugins**: 71 rows in one flat table with the type column visible a few
///   rows at a time, which is how a stock server reads as three kinds of
///   plugin when it has six.
/// - **attributes**: what the table designer lists down the side - five, for
///   `glpi_alerts`, and a fact about GLPI's schema.
/// - **properties**: what it lists across the top - fourteen, and a fact about
///   HeidiSQL. Headings that look like data are what makes a five-attribute
///   table read as a fourteen-attribute one.
///
/// The second and third are one fetch, because the page's answer is the pair
/// and half of it would be misleading on its own.
#[component]
pub(super) fn Heidi() -> Element {
    // Fetched inside the tab, never with the page: the three sub-tabs beside
    // this one must not pay for a query nobody asked for.
    let report = use_resource(|| async move { api::fetch_plugins().await });
    let schema = use_resource(|| async move { api::fetch_attributes().await });

    // Shut until asked, and one at a time. The reader arrived here for one
    // link, and 71 rows unfolded under it would be the thing HeidiSQL already
    // does. By name rather than index for the same reason the plugin strip
    // uses names: an index is a position, and positions move. Not mut - each
    // link's handler takes its own copy to write through.
    let open = use_signal(|| None::<&'static str>);
    // Which group is unfolded, by name rather than index: the backend orders
    // the groups and an index would silently point at a different type the
    // first time that order changed. Not mut here - the strip owns the
    // writing, and it takes its own copy of the signal to do it.
    let at = use_signal(|| None::<String>);
    // The answer to the last "connect to testdb" click: HeidiSQL opening, or
    // why it could not.
    let mut launched = use_signal(|| None::<Result<String, String>>);
    // Which click the shown answer belongs to. The success line clears itself
    // after a few seconds - it reports a moment, not a state, and left up it
    // read as though HeidiSQL were still opening - but only if no newer click
    // has replaced it in the meantime. Errors stay until the next click.
    let mut clicks = use_signal(|| 0u32);

    rsx! {
        Panel {
            title: "heidi".to_string(),
            subtitle: "What HeidiSQL is looking at".to_string(),
            info: "Three readings of what this client puts on screen, each read live from the \
                   server rather than quoted: its plugin grid, and the two halves of its table \
                   designer. The designer lists a table's attributes down the side and their \
                   properties across the top, so the headings sit where data sits and get \
                   counted as though they were some."
                .to_string(),

            div { class: "flex flex-wrap items-center gap-x-5 gap-y-1 text-sm",

                span {
                    button {
                        class: if open() == Some("plugins") { "link link-primary font-semibold" } else { "link link-primary" },
                        onclick: move |_| {
                            let mut slot = open;
                            if slot() == Some("plugins") { slot.set(None) } else { slot.set(Some("plugins")) }
                        },
                        "plugins"
                    }
                    if let Some(Ok(r)) = &*report.read_unchecked() {
                        if r.configured {
                            span { class: "text-base-content/60",
                                " - {r.types.len()} kinds, {r.types.iter().map(|t| t.plugins.len()).sum::<usize>()} in total"
                            }
                        }
                    }
                }

                span {
                    button {
                        class: if open() == Some("attributes") { "link link-primary font-semibold" } else { "link link-primary" },
                        onclick: move |_| {
                            let mut slot = open;
                            if slot() == Some("attributes") { slot.set(None) } else { slot.set(Some("attributes")) }
                        },
                        "attributes"
                    }
                    if let Some(Ok(r)) = &*schema.read_unchecked() {
                        if r.configured {
                            span { class: "text-base-content/60", " - {r.attributes.len()} on {r.table}" }
                        }
                    }
                }

                span {
                    button {
                        class: if open() == Some("properties") { "link link-primary font-semibold" } else { "link link-primary" },
                        onclick: move |_| {
                            let mut slot = open;
                            if slot() == Some("properties") { slot.set(None) } else { slot.set(Some("properties")) }
                        },
                        "properties"
                    }
                    if let Some(Ok(r)) = &*schema.read_unchecked() {
                        // No "on glpi_alerts" here, and that is the point: the
                        // same fourteen are shown for every table on every
                        // server this client connects to.
                        span { class: "text-base-content/60", " - {r.properties.len()}, the same on every table" }
                    }
                }

                // Not one of the three readings: it opens the client itself,
                // on the test server (port 3307), through the saved HeidiSQL
                // session "testdb". The session holds the login, so no
                // password passes through this page or the backend.
                span { class: "inline-flex items-center gap-1",
                    button {
                        class: "link link-primary",
                        onclick: move |_| {
                            launched.set(None);
                            let this = clicks() + 1;
                            clicks.set(this);
                            spawn(async move {
                                let r = api::heidi_testdb().await;
                                let ok = r.is_ok();
                                launched.set(Some(r));
                                if ok {
                                    gloo_timers::future::TimeoutFuture::new(6_000).await;
                                    if clicks() == this {
                                        launched.set(None);
                                    }
                                }
                            });
                        },
                        "connect to testdb"
                    }
                    InfoButton {
                        title: "connect to testdb".to_string(),
                        body: "Opens HeidiSQL on the TEST database - the writable copy on port \
                               3307 that the Maria tab\u{2019}s Test database tile refreshes - \
                               using a saved HeidiSQL session named testdb: the everyday \
                               session with only the port changed. The session holds the login, \
                               so no password passes through this page or the backend. If \
                               HeidiSQL says the session does not exist, create it once in its \
                               session manager: clone the usual session, name it testdb, set \
                               the port to 3307. The same heidi login works on both servers, \
                               because the test copy carries the main server\u{2019}s accounts."
                            .to_string(),
                    }
                }
            }

            match &*launched.read() {
                None => rsx! {},
                Some(Ok(m)) => rsx! { div { class: "mt-2 text-sm text-success", "{m}" } },
                Some(Err(e)) => rsx! {
                    div { class: "mt-2 alert alert-error text-sm",
                        "HeidiSQL could not be opened: {e}"
                    }
                },
            }

            if open() == Some("plugins") {
                div { class: "mt-3",
                    match &*report.read_unchecked() {
                        None => rsx! {
                            div { class: "text-sm text-base-content/60", "Reading the server\u{2019}s plugin list\u{2026}" }
                        },
                        Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                        Some(Ok(r)) if !r.configured => rsx! {
                            div { class: "text-sm text-base-content/60",
                                "This backend has no database URL, so it cannot ask. That is not \
                                 an empty plugin list - it is no answer at all."
                            }
                        },
                        Some(Ok(r)) => rsx! { PluginKinds { types: r.types.clone(), at } },
                    }
                }
            }

            if matches!(open(), Some("attributes") | Some("properties")) {
                div { class: "mt-3",
                    match &*schema.read_unchecked() {
                        None => rsx! {
                            div { class: "text-sm text-base-content/60", "Reading the table\u{2019}s attributes\u{2026}" }
                        },
                        Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                        Some(Ok(r)) => {
                            // Properties render with no database at all - they
                            // are this app's list, not the server's - so the
                            // unconfigured case is checked inside the
                            // attributes arm only.
                            if open() == Some("attributes") {
                                rsx! { TableAttributes { report: r.clone() } }
                            } else {
                                rsx! { AttributeProperties { report: r.clone() } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One link per plugin type, each unfolding that type's own plugins.
///
/// Largest group first, as the backend sent them. The count rides in the link
/// because it is the whole reason the breakdown is worth having: 41 of the 71
/// are information_schema tables, so a flat list reads as a server carrying far
/// more choices than it does.
#[component]
pub(super) fn PluginKinds(types: Vec<api::PluginType>, at: Signal<Option<String>>) -> Element {
    rsx! {
        div { class: "flex flex-wrap items-center gap-x-3 gap-y-1 text-sm",
            for t in types.iter() {
                {
                    let name = t.name.clone();
                    let here = at().as_deref() == Some(t.name.as_str());
                    rsx! {
                        button {
                            key: "{t.name}",
                            class: if here { "link link-primary font-semibold" } else { "link" },
                            onclick: move |_| {
                                let name = name.clone();
                                let mut slot = at;
                                // Clicking the open one closes it, so the strip
                                // is a toggle rather than a thing that can only
                                // ever be more open.
                                if slot().as_deref() == Some(name.as_str()) {
                                    slot.set(None);
                                } else {
                                    slot.set(Some(name));
                                }
                            },
                            "{t.name.to_lowercase()} ({t.plugins.len()})"
                        }
                    }
                }
            }
        }

        if let Some(name) = at() {
            if let Some(t) = types.iter().find(|t| t.name == name) {
                div { class: "mt-3", PluginRows { kind: t.clone() } }
            }
        }
    }
}

/// One type's plugins, with the note on what that type is.
///
/// The note is this app's and the table is the server's, which is the split
/// every panel on this page keeps: MariaDB publishes no explanation of what a
/// PLUGIN_TYPE means, so the info button is a judgement and is written as one,
/// while every row below it is read.
#[component]
pub(super) fn PluginRows(kind: api::PluginType) -> Element {
    let note = PLUGIN_TYPE_NOTES
        .iter()
        .find(|(n, _)| *n == kind.name)
        .map(|(_, body)| (*body).to_string())
        // Not an empty string: a type this app has never seen is a finding
        // about the server, and saying nothing would read as saying it does
        // not matter.
        .unwrap_or_else(|| {
            "This app has no note on this plugin type. It came from the server, so the \
             rows below are real - what is missing is only the explanation, which means \
             this build of MariaDB carries a type that was not here when the page was \
             written."
                .to_string()
        });

    rsx! {
        Panel {
            title: kind.name.to_lowercase(),
            subtitle: format!("{} on this server", kind.plugins.len()),
            info: note,
            div { class: "overflow-x-auto",
                table { class: "table table-xs",
                    thead {
                        tr {
                            th { "name" }
                            th { "status" }
                            th { "load" }
                            th { "maturity" }
                            th { "what the server calls it" }
                        }
                    }
                    tbody {
                        for p in kind.plugins.iter() {
                            tr { key: "{p.name}",
                                td { class: "font-mono text-xs whitespace-nowrap", "{p.name}" }
                                // Anything but ACTIVE is the row worth seeing,
                                // and on this server exactly one is.
                                td {
                                    class: if p.status == "ACTIVE" { "" } else { "text-warning" },
                                    "{p.status}"
                                }
                                td { "{p.load_option}" }
                                td { "{p.maturity}" }
                                td { class: "text-base-content/70", "{p.description}" }
                            }
                        }
                    }
                }
            }
            p { class: "mt-2 text-xs text-base-content/60",
                // The column HeidiSQL shows and nobody reads. Said once under
                // the table rather than as an empty column in it.
                "Every one of these is compiled into the server binary - PLUGIN_LIBRARY is \
                 null for all 71 rows, so nothing on this install was installed as a plugin."
            }
        }
    }
}

/// What each PLUGIN_TYPE is, as against what the server says each plugin is.
///
/// Keyed by the server's own word so a build carrying a seventh type falls
/// through to the honest default rather than being quietly labelled as one of
/// these six. Read on mariadb-server-11.4.12; every claim about this install
/// was checked against it rather than recalled.
pub(super) const PLUGIN_TYPE_NOTES: [(&str, &str); 6] = [
    (
        "INFORMATION SCHEMA",
        "Each one adds a table to the information_schema database, generated per query \
         rather than stored. The largest group by a long way and the one nobody chose: \
         most of the 41 arrive with InnoDB, which brings its own buffer-pool, lock, \
         compression and tablespace views. One is switched off - FEEDBACK, which would \
         report usage statistics to mariadb.org if it were on - and it is the only row in \
         all six groups whose status is not ACTIVE.",
    ),
    (
        "STORAGE ENGINE",
        "What a table can be created with: each decides how rows are stored and indexed, \
         what locking they take, and whether a transaction can be rolled back. Not all \
         twelve are engines a CREATE TABLE would name - binlog, online_alter_log and \
         PERFORMANCE_SCHEMA are pseudo-engines the server uses to present its own \
         internals, and partition is a helper wrapped around another engine. All 447 of \
         GLPI\u{2019}s tables are InnoDB, which is the only one here that gives GLPI the \
         transaction its inventory import depends on.",
    ),
    (
        "FUNCTION",
        "SQL functions the server loads rather than compiles into its grammar. All ten \
         here are the address and identifier helpers that come with the data types in the \
         group below - inet_aton, inet6_ntoa, is_ipv4, is_ipv6, uuid, sys_guid and the \
         rest - so FUNCTION and DATA TYPE on this server are two halves of the same \
         thing rather than two separate capabilities.",
    ),
    (
        "AUTHENTICATION",
        "How an account proves who it is. Each account in mysql.global_priv names one of \
         these, and which one it names decides whether a password exists at all: \
         unix_socket authenticates from the peer credential the kernel attaches to a \
         local socket, which is what this app\u{2019}s own account uses - no password is \
         stored anywhere and it cannot authenticate over TCP. The other two are password \
         schemes, mysql_old_password being the pre-4.1 one kept for compatibility.",
    ),
    (
        "DATA TYPE",
        "Column types the server\u{2019}s parser does not have built in: INET4, INET6 and UUID \
         arrive as plugins. Available rather than in use - no column in GLPI\u{2019}s 447 tables \
         has any of the three, because GLPI stores an address as a varchar and its own \
         schema has to install on MySQL too, where these do not exist.",
    ),
    (
        "REPLICATION",
        "Plugins that take part in a replication stream. Both are Galera\u{2019}s - wsrep and \
         wsrep_provider - and they are present because this build was compiled with \
         cluster support, which is not the same as replication being configured. This \
         server is a single node with wsrep_on off, so neither does anything today.",
    ),
];

/// One attribute's value for one property, by the property's heading.
///
/// The single place that knows which field answers which heading, so the two
/// panels below cannot disagree about it. None means the property is blank on
/// that attribute - which is a real answer and renders as one, distinct from
/// a property this app cannot read at all.
pub(super) fn property_value(a: &api::Attribute, heading: &str) -> Option<String> {
    // "yes" rather than a tick for the booleans: these are read as text in the
    // properties table, where a tick in a column of sentences reads as noise.
    let flag = |b: bool| b.then(|| "yes".to_string());
    match heading {
        "Name" => Some(a.name.clone()),
        "Datatype" => Some(a.datatype.clone()),
        "Length/Set" => a.length_set.clone(),
        "Unsigned" => flag(a.unsigned),
        "Allow NULL" => flag(a.allow_null),
        "Zerofill" => flag(a.zerofill),
        "Default" => a.default.clone(),
        "Comment" => (!a.comment.is_empty()).then(|| a.comment.clone()),
        "Collation" => a.collation.clone(),
        "Expression" => a.expression.clone(),
        "Virtuality" => a.virtuality.clone(),
        // Not a lookup that failed. The server publishes no per-column SRID,
        // so there is nothing for any attribute to have one in.
        "SRID" => None,
        "Invisible" => flag(a.invisible),
        "Compressed" => flag(a.compressed),
        // A heading this app has no field for is a backend that grew one,
        // which the properties table reports rather than hides.
        _ => None,
    }
}

/// One table's attributes - the rows of HeidiSQL's designer, which are the
/// only things on that screen that are the table's.
///
/// Five, for `glpi_alerts`, and the count is read rather than written: it is
/// a fact about GLPI's schema and changes with GLPI, unlike the fourteen
/// beside it.
#[component]
pub(super) fn TableAttributes(report: api::AttributesReport) -> Element {
    if !report.configured {
        return rsx! {
            div { class: "text-sm text-base-content/60",
                "This backend has no database URL, so it cannot ask. That is not a table \
                 with no attributes - it is no answer at all. The properties link beside \
                 this one still works: those are this app\u{2019}s list and need no server."
            }
        };
    }

    let n = report.attributes.len();
    let of_total = match report.tables_total {
        Some(t) => format!("{n} on {}, one of {t} tables", report.table),
        None => format!("{n} on {}", report.table),
    };

    rsx! {
        Panel {
            title: "attributes".to_string(),
            subtitle: of_total,
            info: format!(
                "What the table itself has, and the only part of HeidiSQL\u{2019}s designer that \
                 is about {}. Read from information_schema.COLUMNS now rather than quoted, \
                 because a GLPI upgrade can add one. The grid\u{2019}s headings are not among \
                 these - they describe each row below rather than joining it, and they are \
                 the properties link beside this one.",
                report.table,
            ),

            div { class: "overflow-x-auto",
                table { class: "table table-xs",
                    thead {
                        tr {
                            th { "#" }
                            th { "name" }
                            th { "datatype" }
                            th { "length/set" }
                            th { "unsigned" }
                            th { "allow null" }
                            th { "default" }
                            th { "collation" }
                            th { "key" }
                        }
                    }
                    tbody {
                        for a in report.attributes.iter() {
                            tr { key: "{a.name}",
                                td { class: "text-base-content/50", "{a.position}" }
                                td { class: "font-mono text-xs whitespace-nowrap", "{a.name}" }
                                td { "{a.datatype}" }
                                td { class: "font-mono text-xs", {a.length_set.clone().unwrap_or_default()} }
                                td { {if a.unsigned { "\u{2713}" } else { "" }} }
                                td { {if a.allow_null { "\u{2713}" } else { "" }} }
                                // "No default" rather than an empty cell: the
                                // attribute must then be given a value on
                                // every INSERT, which an empty cell reads as
                                // the opposite of.
                                td {
                                    class: if a.default.is_none() { "text-base-content/50 italic" } else { "font-mono text-xs" },
                                    {a.default.clone().unwrap_or_else(|| "no default".to_string())}
                                }
                                td { class: "text-base-content/70 text-xs", {a.collation.clone().unwrap_or_default()} }
                                // What the designer draws as key icons, which
                                // is the one thing on its grid that is neither
                                // an attribute nor one of the fourteen.
                                td { class: "text-xs", "{a.key}" }
                            }
                        }
                    }
                }
            }
            p { class: "mt-2 text-xs text-base-content/60",
                "The key column is HeidiSQL\u{2019}s row of key icons, not a property: it says which \
                 indexes an attribute is in, and an attribute can be in more than one."
            }
        }
    }
}

/// The fourteen properties the designer shows for each attribute - the
/// headings across the top, which are HeidiSQL's and not the table's.
///
/// Each row carries where the value is read from and how many of this table's
/// attributes actually have one, because the second is what settles the
/// confusion: a property that is blank on all five is still a property, and a
/// grid full of empty columns is what makes the headings look like a list of
/// things the table has.
#[component]
pub(super) fn AttributeProperties(report: api::AttributesReport) -> Element {
    let attrs = &report.attributes;
    let n = attrs.len();

    // Counted, not quoted - and worth not hard-coding: glpi_alerts was read as
    // seven from the designer screenshot and is eight, because every attribute
    // is NOT NULL and so leaves Allow NULL unticked as well. Blank here means
    // the grid cell is empty, which for a boolean property is a real answer
    // ("none of them") rather than a missing one.
    let blank = report
        .properties
        .iter()
        .filter(|(h, _, _)| !attrs.iter().any(|a| property_value(a, h).is_some()))
        .count();

    rsx! {
        Panel {
            title: "properties".to_string(),
            subtitle: format!("{} per attribute, on every table", report.properties.len()),
            info: "HeidiSQL\u{2019}s designer shows these fourteen across the top, one column each, \
                   for every table on every server. They describe an attribute rather than \
                   being one, so counting them as the table\u{2019}s is how a five-attribute \
                   table reads as a fourteen-attribute one. This list is written into this \
                   app, unlike everything else on this sub-tab: MariaDB publishes columns, \
                   and which of them a client lays out as a heading is the client\u{2019}s choice.\n\n\
                   Compressed is the one worth spelling out, because what decides it is not \
                   size. Set it by putting the word after the type - ALTER TABLE t MODIFY c \
                   VARCHAR(255) COMPRESSED - and the server stores it as the version-gated \
                   comment /*M!100301 COMPRESSED*/, which is what the Compressed column here \
                   is reading.\n\n\
                   It takes only the variable-length string types: VARCHAR, VARBINARY, TEXT \
                   and BLOB. CHAR(255) COMPRESSED is a syntax error rather than a warning, a \
                   fixed-width type having nothing to shorten. And a compressed column cannot \
                   be indexed at all - ADD INDEX answers 4097, a prefix index included - so \
                   any attribute you search or sort on is ruled out before its size is even \
                   asked about. Measured on this server, not quoted.\n\n\
                   Two things that make it look like it did nothing. Values shorter than \
                   column_compression_threshold are stored uncompressed - 100 bytes here - so \
                   a compressed attribute full of short strings is byte-for-byte what it was. \
                   And on a glpi_ table it does not last: GLPI\u{2019}s upgrade migrations issue \
                   their own ALTER TABLE, and one that redefines the attribute drops the \
                   COMPRESSED with it, silently, because nothing in GLPI knows it was there."
                .to_string(),

            div { class: "overflow-x-auto",
                table { class: "table table-xs",
                    thead {
                        tr {
                            th { "property" }
                            th { "read from" }
                            if report.configured {
                                th { class: "whitespace-nowrap", "on {report.table}" }
                            }
                            th { "what it is" }
                        }
                    }
                    tbody {
                        for (heading , source , note) in report.properties.iter() {
                            tr { key: "{heading}",
                                td { class: "font-semibold whitespace-nowrap", "{heading}" }
                                // Empty source is not a gap in this app. The
                                // server publishes nothing for it, so the
                                // client's column is empty on every table it
                                // ever opens.
                                td {
                                    class: if source.is_empty() { "text-warning text-xs whitespace-nowrap" } else { "font-mono text-xs whitespace-nowrap" },
                                    {if source.is_empty() { "nothing".to_string() } else { source.clone() }}
                                }
                                if report.configured {
                                    {
                                        let set = attrs.iter().filter(|a| property_value(a, heading).is_some()).count();
                                        rsx! {
                                            td {
                                                class: if set == 0 { "text-base-content/40 whitespace-nowrap" } else { "whitespace-nowrap" },
                                                {if set == 0 { "blank".to_string() } else { format!("{set} of {n}") }}
                                            }
                                        }
                                    }
                                }
                                td { class: "text-base-content/70", "{note}" }
                            }
                        }
                    }
                }
            }
            if report.configured {
                p { class: "mt-2 text-xs text-base-content/60",
                    "{blank} of the {report.properties.len()} are blank on every attribute of \
                     {report.table}, so the grid devotes that many columns to nothing. They \
                     are still properties, and a property with nothing in it is still not an \
                     attribute."
                }
            }
        }
    }
}
