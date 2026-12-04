//! The DB page, Maria tab: the general sub-tab. Split out of pages/db.rs on 2026-12-04.
use super::*;

/// Which server is answering, how it is set up, and what GLPI requires of
/// one.
///
/// The readings and the requirements sit side by side, which is the
/// comparison the two are for: the version on the left is what the three
/// checks on the right are checks on. The requirements are quoted from GLPI's
/// source
/// and each is given as a query rather than a value, because a value pasted
/// in here would rot the first time the server was upgraded. This page
/// already learned that lesson for its counts.
#[component]
pub(super) fn MariaGeneral() -> Element {
    rsx! {
        // Passed in rather than placed here: it belongs beside the reading it
        // is a check on, and only the component that owns the fetch knows
        // where that is. It is reference text, so it renders whatever the
        // fetch did.
        MariaFacts { Requirements {} }

        // Between the reading and the InnoDB reference, because it is the
        // index to both: the four tiers cut across every variable the server
        // has, InnoDB's 137 included.
        div { class: "mt-4", Tiers {} }

        // Last and full width: it is the longest thing on the page and it is
        // reference, so it belongs after everything the page reads rather
        // than beside any of it.
        div { class: "mt-4", Innodb {} }
    }
}

/// The three conditions GLPI puts on a server, as opposed to on its schema.
#[component]
pub(super) fn Requirements() -> Element {
    rsx! {
        Panel {
            title: "What GLPI requires of the server".to_string(),
            subtitle: "Three checks, all run at install time".to_string(),
            info: "Read in src/Glpi/System/Requirement/: DbEngine.php line 72 for the \
                   MariaDB minimum and line 76 for MySQL's, DbConfiguration.php lines 63 \
                   to 71 for the page size, DbTimezones.php lines 64 to 68 for the \
                   timezone tables. GLPI runs all three itself and shows them on its own \
                   status page, so this panel is here to say what they are and how to \
                   check them by hand - not to duplicate a verdict GLPI already gives."
                .to_string(),

            p { class: "mb-3 text-sm",
                "These are conditions on the server, not on the schema. GLPI checks each \
                 one during installation and refuses or warns rather than failing later."
            }

            ul { class: "ml-5 list-disc space-y-2 text-sm",
                li {
                    span { class: "font-medium", "MariaDB 10.11, or MySQL 8.0. " }
                    "The engine is told apart by looking for "
                    code { class: "text-xs", "-MariaDB" }
                    " in the version string, then the numeric part is compared. "
                    code { class: "text-xs", "select version()" }
                }
                li {
                    span { class: "font-medium", "innodb_page_size at least 8 KB. " }
                    "Smaller pages cannot hold GLPI's wider indexes. The default is 16 KB, \
                     so this only bites on a server someone tuned down. "
                    code { class: "text-xs", "select @@global.innodb_page_size" }
                }
                li {
                    span { class: "font-medium", "The timezone tables must be loaded. " }
                    "GLPI counts the rows and treats zero as timezone support being \
                     unavailable rather than as an error, so the symptom is a missing \
                     feature, not a failure. "
                    code { class: "text-xs", "select count(*) from mysql.time_zone_name" }
                }
            }

            p { class: "mt-3 text-sm text-base-content/70",
                "Nothing in this panel is read live. The first of the three is answered \
                 anyway, by the version in the panel beside it; the other two are not, so \
                 the queries are the way to answer them."
            }
        }
    }
}

/// What the server actually is, read from the running instance.
///
/// The only fetch on this tab that queries the server rather than quoting
/// GLPI's source, and that is the point of it: everything else here describes
/// what GLPI expects of a database, and this says what is answering. The two
/// disagreeing - a different engine, a different collation, a row format GLPI
/// did not ask for - is a finding no other page would surface.
#[component]
pub(super) fn MariaFacts(
    /// What to put beside the reading, in the other cell of its row. The
    /// requirements panel; nothing else passes anything.
    children: Element,
) -> Element {
    let report = use_resource(|| async move { api::fetch_mariadb().await });

    // One match, one destination. It carried a second until 2026-11-18, when
    // the settings panel under this row was deleted; every arm paired its
    // reading with an empty rsx! for that slot, and none of them needs to now.
    let reading = match &*report.read_unchecked() {
        None => rsx! {
            div { class: "flex items-center gap-2 text-base-content/60",
                span { class: "loading loading-spinner loading-sm" }
                "Asking the server\u{2026}"
            }
        },
        Some(Err(e)) => rsx! {
            FetchError { error: e.clone() }
        },
        // Not an error, and deliberately not an empty table: the app runs
        // without a database URL and only this page and Refused go dark.
        Some(Ok(r)) if !r.configured => rsx! {
            div { class: "alert alert-info",
                "No database connection is configured, so there is no server to ask. "
                "Everything else on this tab is read from GLPI's source and is unaffected."
            }
        },
        Some(Ok(r)) => {
            let facts = r.facts.clone().unwrap_or_else(|| api::ServerFacts {
                version: String::new(),
                flavour: String::new(),
                uptime_seconds: 0,
                variables: Vec::new(),
                engines: Vec::new(),
                glpi_tables: 0,
                glpi_bytes: 0,
                glpi_other_engines: Vec::new(),
            });
            rsx! { ServerAnswering { facts } }
        }
    };

    rsx! {
        // The reading and the check on it, as two cells of one row, so they
        // start at the same line - they are a pair and are read as one.
        // items-start is what keeps that honest: without it the shorter of
        // the two stretches to the row's height and shows a tail of empty
        // card below its last line.
        //
        // The test copy tile sits under the reading, in the same cell, and
        // that cell alone stretches to the row's height (lg:self-stretch) so
        // the tile can grow into whatever the requirements panel leaves
        // below the reading: the bottoms of the two columns then line up.
        // The requirements panel keeps items-start, so it never grows a tail.
        div { class: "grid gap-4 items-start lg:grid-cols-2",
            div { class: "flex flex-col gap-4 lg:self-stretch",
                {reading}
                div { class: "flex flex-1 flex-col [&>section]:flex-1", TestDbCopy {} }
            }
            {children}
        }
    }
}

/// Copy the main database into the test one: "copy db to testdb".
///
/// The test server is a second MariaDB on port 3307 (mysql-test.service),
/// writable and meant to be broken; this refreshes it from GLPI's. The work
/// is scripts/db-copy-test.sh, run by the backend as its own user.
///
/// TWO CLICKS, like the restart links. The first is a preview: the script
/// runs with DRY_RUN and lists what would be replaced. The copy itself is a
/// second, separate button on that preview, because it throws away anything
/// made in the test copy and a single click should not be able to do that.
#[component]
pub(super) fn TestDbCopy() -> Element {
    let mut run = use_signal(|| None::<Result<api::RestartRun, String>>);
    let mut busy = use_signal(|| false);

    let mut start = move |preview: bool| {
        busy.set(true);
        run.set(None);
        spawn(async move {
            let r = api::db_copy_test(preview).await;
            run.set(Some(r));
            busy.set(false);
        });
    };

    rsx! {
        Panel {
            title: "Test database".to_string(),
            subtitle: "port 3307 \u{b7} mysql-test.service".to_string(),
            info: "A second MariaDB on this machine, on port 3307, holding a copy of the \
                   main one that is yours to change and break. It does not stay in sync on \
                   its own: this button refreshes it. The copy replaces every database on \
                   the test server - glpi, glpi_inv, glpi_report and the rest - with what \
                   the main server holds now, including its accounts, so the same logins \
                   work there. Anything made in the test copy since the last refresh is \
                   lost. The main server is only read: one mariadb-dump inside a single \
                   transaction, which does not block GLPI. Measured at 21 to 27 seconds on \
                   this install."
                .to_string(),
            info_sections: vec![
                InfoSection::new(
                    "Two clicks",
                    "The first click only previews: it lists the databases on both servers \
                     and changes nothing. The copy is a second button on that preview. \
                     Running it for real needs GLPI_INV_TEST_DB_COPY=1 in the backend\u{2019}s \
                     environment; previews work without it.",
                ),
                InfoSection::new(
                    "What stops it reaching GLPI",
                    "Before dropping anything, the script checks that the server it is about \
                     to replace reports port 3307 and a different data directory from the main \
                     one, and refuses otherwise - so a wrong socket path fails safely instead \
                     of emptying GLPI\u{2019}s database. It also dumps first, to a file, and \
                     only then touches the test copy: a dump that fails leaves it as it was.",
                ),
                InfoSection::new(
                    "Connecting",
                    "mariadb -S /run/mysqld-test/mysqld.sock, or 127.0.0.1 port 3307 in \
                     HeidiSQL. Scheduled events are off there, so glpi_inv\u{2019}s history \
                     sampler does not keep writing into the copy while you test.",
                ),
            ],

            div { class: "flex flex-wrap items-center gap-3",
                span { class: "text-sm", "copy db to testdb" }
                button {
                    class: "btn btn-primary btn-sm",
                    disabled: busy(),
                    onclick: move |_| start(true),
                    "Copy\u{2026}"
                }
                if busy() {
                    span { class: "loading loading-spinner loading-xs" }
                }
            }

            match &*run.read() {
                None => rsx! {},
                Some(Err(e)) => rsx! {
                    div { class: "mt-3 alert alert-error text-sm",
                        div {
                            div { class: "font-semibold", "The copy did not run." }
                            pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{e}" }
                        }
                    }
                },
                Some(Ok(r)) => {
                    let tone = match (r.code, r.preview) {
                        (0, true) => "alert-info",
                        (0, false) => "alert-success",
                        (3, _) => "alert-info",
                        _ => "alert-warning",
                    };
                    let heading = match (r.code, r.preview) {
                        (0, true) => "This is what would be replaced. Nothing has changed yet.",
                        (0, false) => "Done: the test copy matches the main database.",
                        (2, _) => "Refused before anything changed.",
                        (3, _) => "Not possible right now.",
                        _ => "It failed partway: the test copy may be incomplete. Run it again.",
                    };
                    rsx! {
                        div { class: "mt-3 {tone} alert items-start text-sm",
                            div { class: "w-full",
                                div { class: "font-semibold", "{heading}" }
                                pre { class: "mt-2 max-h-60 overflow-auto text-xs whitespace-pre-wrap",
                                    "{r.output}"
                                }
                                if r.preview && r.code == 0 {
                                    div { class: "mt-2",
                                        button {
                                            class: "btn btn-warning btn-xs",
                                            disabled: busy(),
                                            onclick: move |_| start(false),
                                            "Replace the test copy now"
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

/// What is answering, in three readings: which program, how long it has been
/// up, and how much of GLPI is in it.
///
/// First on the page because it is orientation - the first thing to
/// establish about a database is which one is replying - and directly beside
/// what GLPI *requires* of a server, which is the comparison these three
/// readings are for.
#[component]
pub(super) fn ServerAnswering(facts: api::ServerFacts) -> Element {
    let days = facts.uptime_seconds / 86_400;
    let hours = (facts.uptime_seconds % 86_400) / 3_600;
    let gib = facts.glpi_bytes as f64 / 1_073_741_824.0;

    rsx! {
        Panel {
            title: "The server answering".to_string(),
            subtitle: facts.flavour.clone(),
            info: "Read from the live instance: @@version, @@version_comment and the \
                   Uptime status variable. This panel and the ones below it are read \
                   from the server - what GLPI requires of a server, beside this, is \
                   quoted from its source, and the two disagreeing is the finding."
                .to_string(),
            // Here because the uptime below is what a restart resets, so this
            // is the panel the question arises on.
            actions: rsx! { RestartLinks {} },
            ul { class: "ml-5 list-disc space-y-2 text-sm",
                li {
                    span { class: "font-medium", "Version. " }
                    code { class: "text-xs", "{facts.version}" }
                    " - the server's own version, not GLPI's; the two sit together here \
                     and are unrelated. The schema this app quotes was read from GLPI \
                     12.0.1's installer, which says what a fresh install creates, not what \
                     this server has become since."
                }
                li {
                    span { class: "font-medium", "Up for " }
                    "{days} days, {hours} hours. A restart since the last GLPI upgrade is \
                     worth knowing: migrations run once, and a server that came back \
                     afterwards has not re-run them."
                }
                li {
                    span { class: "font-medium", "GLPI's database holds " }
                    "{facts.glpi_tables} tables, {gib:.2} GiB including indexes. The \
                     installer creates 447; a count below that is an incomplete install, \
                     above it a plugin."
                }
            }
        }
    }
}

/// The two restart links, and whatever the script said.
///
/// Both run the same script - scripts/db-restart.sh - which works out which
/// operating system it is on before it does anything, because the answer
/// differs completely: on this host the plain restart is a polkit prompt away
/// and the settings one is impossible, since /etc/my.cnf is a read-only Nix
/// store path. On Debian or RHEL both work. On Windows the file is writable
/// and the consent is not. None of that is decided here; the script decides
/// it and says what it found.
///
/// NEITHER LINK RESTARTS ANYTHING ON THE FIRST CLICK. The first click is a
/// preview: the script runs with DRY_RUN set, printing the commands it would
/// run. Restarting takes a second, separate click on what the preview
/// produced - and for the settings link on this host there is nothing to
/// confirm, because the preview is the whole answer.
#[component]
pub(super) fn RestartLinks() -> Element {
    let mut run = use_signal(|| None::<Result<api::RestartRun, String>>);
    let mut busy = use_signal(|| false);
    // What the preview was for, so the confirm button repeats the same thing
    // rather than whichever link was clicked last.
    let mut pending = use_signal(|| None::<(String, Vec<String>)>);

    let mut start = move |mode: &str, settings: Vec<String>, preview: bool| {
        let mode = mode.to_string();
        busy.set(true);
        run.set(None);
        if preview {
            pending.set(Some((mode.clone(), settings.clone())));
        } else {
            pending.set(None);
        }
        spawn(async move {
            let r = api::db_restart(&mode, &settings, preview).await;
            run.set(Some(r));
            busy.set(false);
        });
    };

    rsx! {
        div { class: "flex flex-wrap items-center gap-3",
            button {
                class: "link link-primary text-xs",
                disabled: busy(),
                onclick: move |_| start("plain", Vec::new(), true),
                "db restart"
            }
            button {
                class: "link link-primary text-xs",
                disabled: busy(),
                onclick: move |_| start("settings", Vec::new(), true),
                "db restart with non-default InnoDB variables"
            }
            // On this link and not the other one: a plain restart does what
            // its two words say, while this one is named after an operation
            // that, on this host, it cannot perform - and that needs saying
            // before the click rather than only in the output.
            InfoButton {
                title: "db restart with non-default InnoDB variables".to_string(),
                body: "Runs scripts/db-restart.sh, which works out which operating system it \
                       is on before it does anything, because the answer is not the same \
                       twice. The first click only previews: the script runs with DRY_RUN \
                       set and prints what it would do, and a second button appears if there \
                       is anything to confirm. ON THIS HOST THERE IS NOT. NixOS starts the \
                       server with --defaults-file=/etc/my.cnf, a symlink into the Nix store \
                       - mode r--r--r--, owned by root, on a read-only filesystem - so \
                       appending to it fails as root, and the four lines in it are generated \
                       from services.mysql in /etc/nixos/glpi.nix. What comes back is \
                       therefore the instructions: the settings block to paste and the \
                       rebuild to run. That rebuild is also the restart, so do not use the \
                       link beside this one afterwards - mysql.service carries \
                       X-Restart-Triggers naming my.cnf's store path, so a changed variable \
                       means a changed unit and nixos-rebuild switch restarts the server \
                       itself. Before any of it, check whether a restart is needed at all: \
                       106 of this server's 137 InnoDB variables are dynamic and can be \
                       changed over SQL, and only 31 are read at startup. Three of those 31 \
                       are refused by name rather than by validation - innodb_page_size, \
                       innodb_data_file_path and innodb_undo_tablespaces are valid values \
                       that leave the server unable to start against its existing datadir, \
                       which a config file then keeps true across every later restart. With \
                       no variable named the script uses innodb_log_buffer_size=32M as a \
                       stand-in, which is harmless and reversible. On a conventional Linux \
                       host the same click does the work: validate with the server's own \
                       option parser, back up, write one owned drop-in, restart, and put \
                       the backup back if the server does not come up. Running it for real \
                       needs the backend started with GLPI_INV_DB_RESTART=1; previews work \
                       without it."
                    .to_string(),
            }
            if busy() {
                span { class: "loading loading-spinner loading-xs" }
            }
        }

        match &*run.read() {
            None => rsx! {},
            Some(Err(e)) => rsx! {
                div { class: "mt-3 alert alert-error text-sm",
                    div {
                        div { class: "font-semibold", "The script did not run." }
                        pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{e}" }
                    }
                }
            },
            Some(Ok(r)) => {
                // The script's exit code, not the HTTP status: 3 means it
                // looked, decided this OS cannot do it, and said what to do
                // instead. That is an answer, not a failure, and colouring it
                // red would be a lie about the commonest case on this host.
                let tone = match r.code {
                    0 => "alert-success",
                    3 => "alert-info",
                    _ => "alert-warning",
                };
                let heading = match (r.code, r.preview) {
                    (0, true) => "This is what it would run. Nothing has run yet.",
                    (0, false) => "Done.",
                    (3, _) => "Not possible on this operating system.",
                    (2, _) => "Refused before anything ran.",
                    _ => "It tried and failed; anything it changed was put back.",
                };
                rsx! {
                    div { class: "mt-3 {tone} alert items-start text-sm",
                        div { class: "w-full",
                            div { class: "font-semibold", "{heading}" }
                            pre { class: "mt-2 max-h-80 overflow-auto text-xs whitespace-pre-wrap",
                                "{r.output}"
                            }
                            div { class: "mt-2 flex flex-wrap items-center gap-3",
                                code { class: "text-xs opacity-70", "{r.script}" }
                                // Only ever offered on a preview that could
                                // actually proceed. Code 3 has nothing to
                                // confirm, and 2 was refused on purpose.
                                if r.preview && r.code == 0 {
                                    if let Some((mode, settings)) = pending() {
                                        button {
                                            class: "btn btn-warning btn-xs",
                                            disabled: busy(),
                                            onclick: move |_| {
                                                let (m, s) = (mode.clone(), settings.clone());
                                                start(&m, s, false)
                                            },
                                            "Run it for real"
                                        }
                                    }
                                }
                                button {
                                    class: "btn btn-ghost btn-xs",
                                    onclick: move |_| {
                                        run.set(None);
                                        pending.set(None);
                                    },
                                    "Dismiss"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The four tiers, as an index with a link and a count each.
///
/// Cost of change, not subject. The seven groups on the InnoDB tile answer
/// where a variable lives and are read in place; these answer what moving
/// one costs, which is the question somebody sends a colleague a link to.
/// That is why these four are destinations and those seven are not.
///
/// The counts are read live and summed from the tier the backend put each
/// variable in, never typed here. This page has already shipped one wrong
/// denominator and does not need a fifth number nobody re-checks.
#[component]
pub(super) fn Tiers() -> Element {
    let report = use_resource(|| async move { api::fetch_variables().await });

    // Finding one variable without first knowing which tier it is in.
    //
    // The four links answer "show me everything that costs this much"; this
    // answers "what does THIS one cost, and can I change it" - which is the
    // question someone arrives with, and the one the four links cannot take.
    // Results carry their tier, because a row with no control is read-only
    // rather than broken and the tier is what says which.
    let mut query = use_signal(String::new);
    let drafts = use_signal(Vec::<(String, String)>::new);
    let pending = use_signal(|| None::<(String, String)>);
    let notice = use_signal(|| None::<(String, String)>);

    // Only the figures need the server. The four links and what each costs
    // are in the header, where they are true before any read lands and stay
    // true when one fails - which is why the loading and error states below
    // are about the counts alone and never about the tiers.
    //
    // One row per tier rather than a row of four numbers: the count says how
    // big a tier is, and who chose the values in it is the part a reader can
    // act on. They are opposite answers on this server - every variable
    // anyone has set is in one tier, and the largest tier holds none of them
    // - and a bare count cannot show that.
    let rows: Option<Vec<(usize, String)>> = match &*report.read_unchecked() {
        Some(Ok(r)) if r.configured => Some(
            TIERS
                .iter()
                .map(|(name, ..)| {
                    let mine: Vec<&api::Variable> =
                        r.variables.iter().filter(|v| v.tier == *name).collect();
                    // The server's own origins, in three groups a reader can
                    // do something with: someone typed it, the server worked
                    // it out at startup, or nobody has ever touched it.
                    // AUTO is its own group deliberately - it is not a
                    // default and it is not a decision, and folding it into
                    // either would misreport both.
                    let chosen = mine
                        .iter()
                        .filter(|v| matches!(v.origin.as_str(), "CONFIG" | "COMMAND-LINE" | "SQL"))
                        .count();
                    let auto = mine.iter().filter(|v| v.origin == "AUTO").count();
                    let rest = mine.len() - chosen - auto;
                    // Said in words when the whole tier is untouched, because
                    // "3 untouched" beside a count of 3 prints the same number
                    // twice and reads as two facts.
                    if rest == mine.len() {
                        return (mine.len(), "none set by anyone".to_string());
                    }
                    let mut parts = Vec::new();
                    if chosen > 0 {
                        parts.push(format!("{chosen} set by hand"));
                    }
                    if auto > 0 {
                        parts.push(format!("{auto} sized at startup"));
                    }
                    if rest > 0 {
                        parts.push(format!("{rest} untouched"));
                    }
                    (mine.len(), parts.join(" \u{b7} "))
                })
                .collect(),
        ),
        _ => None,
    };
    let total: Option<usize> = rows.as_ref().map(|r| r.iter().map(|(n, _)| n).sum());

    // Substring and case-insensitive, over the name only. Searching the
    // value would match 378 rows on OFF and tell a reader nothing.
    let needle = query().trim().to_ascii_lowercase();
    let found: Vec<api::Variable> = match &*report.read_unchecked() {
        Some(Ok(r)) if !needle.is_empty() => r
            .variables
            .iter()
            .filter(|v| v.name.to_ascii_lowercase().contains(&needle))
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    // A prefix like "innodb" matches 137. Showing all of them would bury the
    // panel this search sits in, so the list is capped and says what it cut
    // rather than silently truncating.
    const HITS: usize = 12;
    let cut = found.len().saturating_sub(HITS);
    let editing = match &*report.read_unchecked() {
        Some(Ok(r)) => Editing {
            writes_enabled: r.writes_enabled,
            can_persist: r.writes_enabled && r.persist_path.is_some(),
            drafts,
            pending,
            notice,
            report,
        },
        _ => Editing {
            writes_enabled: false,
            can_persist: false,
            drafts,
            pending,
            notice,
            report,
        },
    };

    rsx! {
        Panel {
            title: "What changing a system variable costs".to_string(),
            subtitle: match total {
                Some(n) => format!("Four tiers over this server's {n} variables, cheapest first"),
                None => "Four tiers, cheapest first".to_string(),
            },
            info: "Cost of change rather than subject, which is the one cut of these \
                   variables that says what to do next: a subject taxonomy answers where a \
                   variable lives, this answers what moving it will take.\n\n\
                   MariaDB publishes no such cut. It states READ_ONLY per variable and \
                   stops there, so live is the server's own answer and the other three are \
                   a reading of the ones it refuses. Two had to be written down by hand \
                   because no query produces them: information_schema's \
                   COMMAND_LINE_ARGUMENT is null for character_set_server, which -C sets \
                   perfectly well, and the variables table in mariadbd --help --verbose is \
                   a dump of current values that lists read-only names beside settable \
                   ones. What defeats a name join even in principle is that MariaDB's \
                   option names and its variable names are separate namespaces - --memlock \
                   sets locked_in_memory and --external-locking sets \
                   skip_external_locking. Both sat in reports until their options were \
                   found, and both are ordinary restart variables.\n\n\
                   Reports is last because it is the tier with no price rather than a \
                   cheap one; first would read as cheapest. It is 26 of this server's 693 \
                   and nothing you can write reaches one: ten have_* flags compiled into \
                   the binary, five that report the last statement, five replication \
                   positions, and the rest identity - hostname, license, \
                   character_set_system.\n\n\
                   Why a variable nobody can set is worth having: the use case is the \
                   READ, and being unsettable is what makes the answer worth trusting. A \
                   value you can set is a claim the next statement can falsify; one you \
                   cannot is a fact a client may branch on. have_crypt=NO tells a driver \
                   not to call ENCRYPT() - setting it to YES would not compile the \
                   function in, only make the server lie. character_set_system is how a \
                   client knows to encode an identifier. warning_count is read after a \
                   statement: SELECT @@warning_count is the API, and writing it is \
                   incoherent.\n\n\
                   This app already leans on that. Of GLPI's three install-time server \
                   checks, on the panel beside this one, two read variables that cannot be \
                   changed on a running server - version, and innodb_page_size, which is \
                   one of the three in install. GLPI is not configuring anything there; it \
                   is asking whether the server is admissible, and a settable answer would \
                   be useless for that.\n\n\
                   Read-only is not the same as constant - warning_count moves with every \
                   statement - and READ_ONLY on its own would have made this tier 196 \
                   rather than 26."
                .to_string(),

            // In the title row directly after the info button, not in the
            // actions slot: these four are the whole of what this panel is,
            // so they belong to the heading rather than parked at the far end
            // of it, where justify-between put them on a line of their own.
            // Each keeps the one line that used to follow it, and the
            // paragraph that used to follow that is behind its own info
            // button - the tier is a figure a reader could misread, so it
            // gets a modal rather than a tooltip.
            beside_title: rsx! {
                div { class: "flex flex-wrap items-center gap-x-5 gap-y-2",
                    for (name , cost , why) in TIERS {
                        div { key: "{name}", class: "flex items-center gap-1.5",
                            Link {
                                class: "link link-primary font-mono text-sm",
                                to: Route::Db {
                                    tab: "vars".to_string(),
                                    sub: name.to_string(),
                                },
                                "{name}"
                            }
                            span { class: "text-xs text-base-content/60", "{cost}" }
                            InfoButton { title: name.to_string(), body: why.to_string() }
                        }
                    }
                }
            },

            match rows.as_ref() {
                Some(rs) => rsx! {
                    // Grid rather than four flex rows, so the counts align on
                    // their own column: 497 beside 3 only reads as a scale
                    // when the digits line up. `contents` lets each tier's
                    // three cells belong to the one grid.
                    // The same stats strip the Counts panel and the Computers
                    // page use, so four figures read here the way four
                    // figures read everywhere else in this app. Four across
                    // rather than four stacked rows: the tiers are peers
                    // being compared, and a row of three short cells left
                    // most of the panel's width empty.
                    //
                    // Not StatTile, which is the component for this shape,
                    // and the reason is the info buttons: StatTile carries
                    // one beside its title, and these four already have
                    // theirs on the links in the header. Two buttons per
                    // tier opening the same text is a choice a reader should
                    // not have to make.
                    div {
                        class: "stats stats-vertical w-full border border-base-300 bg-base-100 sm:stats-horizontal",
                        for (i , (name , ..)) in TIERS.iter().enumerate() {
                            div { key: "{name}", class: "stat",
                                // A label, not a second link, for the same
                                // reason there is no second info button.
                                div { class: "stat-title font-mono", "{name}" }
                                div { class: "stat-value text-2xl", "{rs[i].0}" }
                                div { class: "stat-desc", "{rs[i].1}" }
                            }
                        }
                    }

                    div { class: "mt-4",
                        div { class: "flex flex-wrap items-baseline gap-2",
                            input {
                                class: "input input-sm w-72 font-mono",
                                r#type: "search",
                                placeholder: "find a variable by name\u{2026}",
                                value: "{query}",
                                oninput: move |e: Event<FormData>| query.set(e.value()),
                            }
                            if !needle.is_empty() {
                                span { class: "text-sm text-base-content/60",
                                    "{found.len()} of {total.unwrap_or(0)} match"
                                }
                                button {
                                    class: "btn btn-ghost btn-xs",
                                    onclick: move |_| query.set(String::new()),
                                    "Clear"
                                }
                            }
                        }

                        if !needle.is_empty() {
                            if found.is_empty() {
                                p { class: "mt-2 text-sm text-base-content/60",
                                    "Nothing here is called that. The name is the server's own "
                                    "spelling - innodb_buffer_pool_size, not innodb buffer pool."
                                }
                            } else {
                                div { class: "mt-2 overflow-x-auto",
                                    table { class: "table table-sm",
                                        tbody {
                                            for v in found.iter().take(HITS) {
                                                {variable_rows(v, false, true, editing)}
                                            }
                                        }
                                    }
                                }
                                if cut > 0 {
                                    p { class: "mt-1 text-sm text-base-content/60",
                                        "{cut} more match. Narrow the name to see them."
                                    }
                                }
                            }
                        }
                    }
                },
                // Three states rather than an empty row, and none of them
                // takes the header down with it: a blank line here would read
                // as a tier with nothing in it.
                None => match &*report.read_unchecked() {
                    Some(Err(e)) => rsx! {
                        FetchError { error: e.clone() }
                    },
                    Some(Ok(_)) => rsx! {
                        div { class: "alert alert-info",
                            "No database connection is configured, so the variables cannot be "
                            "counted. What each tier costs is unaffected."
                        }
                    },
                    None => rsx! {
                        div { class: "flex items-center gap-2 text-base-content/60",
                            span { class: "loading loading-spinner loading-sm" }
                            "Counting\u{2026}"
                        }
                    },
                },
            }
        }
    }
}

/// Every InnoDB setting the server has, in seven groups.
///
/// Reference rather than telemetry, and the largest thing on the page: 137
/// rows on this server. It is here because InnoDB is not one engine choice
/// among several for GLPI - it is named in all 447 of the installer's CREATE
/// TABLE statements, so its settings are the terms GLPI's storage is
/// actually on.
///
/// A strip rather than seven stacked tables, which stacked are one page
/// nobody reaches the end of. Which group is open is local view state, like
/// the RSQL strip: the sidebar does not take this level, because a group of
/// settings is not a destination.
///
/// The grouping is this app's and the panel says so. MariaDB publishes none -
/// SHOW VARIABLES LIKE 'innodb%' is 137 alphabetical rows and nothing else -
/// so every placement is a reading, and the rules are in glpi::refused where
/// they are tested.
#[component]
pub(super) fn Innodb() -> Element {
    // Mutable because a write re-reads it: one setting can move another, so
    // the panel refetches the lot rather than patching the row that changed.
    let mut report = use_resource(|| async move { api::fetch_innodb().await });
    let mut at = use_signal(|| 0usize);

    rsx! {
        match &*report.read_unchecked() {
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
                    "No database connection is configured, so the engine's own variables "
                    "cannot be read. What this page takes from GLPI's source is unaffected."
                }
            },
            Some(Ok(r)) => {
                let groups = r.groups.clone();
                let total: usize = groups.iter().map(|g| g.variables.len()).sum();
                // One past Startup, which is one past the last group. Both
                // live outside the group indices so that a strip whose tabs
                // changed with the server could not silently select one of
                // them.
                let top_index = groups.len() + 1;
                let on_top = at() == top_index;
                let startup_count = groups
                    .iter()
                    .flat_map(|g| g.variables.iter())
                    .filter(|v| v.read_only)
                    .count();
                // One past the last group is the Startup tab, so the clamp
                // that keeps a stale index inside the strip has to allow it.
                let on_startup = at() == groups.len();
                let current = groups.get(at().min(groups.len().saturating_sub(1))).cloned();
                rsx! {
                    Panel {
                        title: "InnoDB".to_string(),
                        subtitle: match (&r.persist_path, r.writes_enabled) {
                            (_, false) => format!("{total} variables, in {} groups - read-only", groups.len()),
                            (Some(p), true) => format!("{total} variables, in {} groups - kept ones are replayed from {p}", groups.len()),
                            (None, true) => format!(
                                "{total} variables, in {} groups - changes last until the server restarts",
                                groups.len(),
                            ),
                        },
                        info: "Every innodb_% variable the server reports, read live from the \
                               running instance. The seven groups are this app's reading \
                               and not MariaDB's: the server publishes no taxonomy of its \
                               own, SHOW VARIABLES LIKE 'innodb%' being alphabetical rows \
                               and nothing more. Others is \
                               the honest remainder - instrumentation, recovery, the \
                               full-text family, the internal spin tuning - and it is also \
                               where a variable a future MariaDB adds will appear, \
                               uncategorised rather than dropped. Nothing here is compared \
                               against anything: this is what the engine is set to, and \
                               which of it matters depends on the question being asked. \
                               WHAT A CHANGE LASTS. Nothing in MariaDB persists SET GLOBAL - \
                               there is no SET PERSIST, which is MySQL 8, and no \
                               mysqld-auto.cnf - so on its own a change here holds until the \
                               server restarts and my.cnf wins. Keep writes it instead into \
                               a file MariaDB replays with --init-file before any client \
                               connects, which is why it covers these variables and not the \
                               31 taken at startup: that file is SQL, and SQL can only set \
                               what SET GLOBAL can set. One thing to know about it, measured \
                               on 11.4.12 rather than assumed: a line that fails does not \
                               stop the server, but the rest of the file is skipped, so one \
                               variable a later MariaDB no longer understands takes every \
                               line below it with it. That is what the warning beside a row \
                               means - the file asks for one thing and the server has \
                               another."
                            .to_string(),

                        div { class: "mb-3 flex items-center gap-2",

                        div {
                            role: "tablist",
                            class: "tabs tabs-sm tabs-lift flex-nowrap overflow-x-auto",

                            // First, before the seven groups, because it is
                            // where to start: a reader who does not already
                            // know which of 137 settings decide anything is
                            // otherwise left to read all seven groups to
                            // find out. The groups answer "where is this
                            // setting"; this one answers "which should I
                            // look at".
                            button {
                                role: "tab",
                                class: if on_top { "tab tab-active" } else { "tab" },
                                onclick: move |_| at.set(top_index),
                                "Top 8"
                            }

                            for (i , g) in groups.iter().enumerate() {
                                button {
                                    key: "{g.category}",
                                    role: "tab",
                                    class: if i == at() { "tab tab-active" } else { "tab" },
                                    onclick: move |_| at.set(i),
                                    "{g.category}"
                                    span { class: "badge badge-ghost badge-xs ml-2",
                                        "{g.variables.len()}"
                                    }
                                }
                            }

                            // Last, after the seven, because it is not an
                            // eighth category - it is the same settings cut
                            // the other way, by whether a running server
                            // will take a new value at all. Each of these
                            // also appears under its own group above, with
                            // its value and no control; here they are
                            // together, which is the question "why does
                            // that row have no dropdown" answered in one
                            // place.
                            button {
                                role: "tab",
                                class: if at() == groups.len() { "tab tab-active" } else { "tab" },
                                onclick: move |_| at.set(groups.len()),
                                "Startup"
                                span { class: "badge badge-ghost badge-xs ml-2", "{startup_count}" }
                            }
                        }

                        // Beside the strip rather than in the tab: a button
                        // inside a tab is a second thing to hit in the place
                        // a reader is aiming to switch tabs, and nesting one
                        // inside the other is not markup a browser will keep.
                        // Out here it still reads as belonging to the tab it
                        // follows, and it is reachable before the tab is
                        // opened - which is when "what is this" gets asked.
                        StartupInfo {}

                        }

                        if on_top {
                            TopSettings {
                                groups: groups.clone(),
                                writes_enabled: r.writes_enabled,
                                can_persist: r.persist_path.is_some(),
                                on_set: move |_| report.restart(),
                            }
                        } else if on_startup {
                            Startup { groups: groups.clone() }
                        } else if let Some(g) = current {
                            if g.variables.is_empty() {
                                // Not an error, and not hidden: a group with
                                // nothing in it is a fact about this server,
                                // and a strip whose tabs came and went with
                                // the server would be worse.
                                p { class: "text-sm text-base-content/60",
                                    "This server reports no variables in this group."
                                }
                            } else {
                                div { class: "overflow-x-auto",
                                    table { class: "table table-sm",
                                        tbody {
                                            for v in g.variables.iter() {
                                                tr { key: "{v.name}",
                                                    td { class: "font-mono text-xs whitespace-nowrap",
                                                        "{v.name}"
                                                    }
                                                    td {
                                                        SettingValue {
                                                            setting: v.clone(),
                                                            writes_enabled: r.writes_enabled,
                                                            can_persist: r.persist_path.is_some(),
                                                            on_set: move |_| report.restart(),
                                                        }
                                                    }
                                                    // A column of its own, fixed width and
                                                    // last, so 137 buttons line up down one
                                                    // edge instead of tracking the name
                                                    // beside them - innodb_ft_server_stopword_table
                                                    // and innodb_doublewrite differ by 26
                                                    // characters, and a button that moves with
                                                    // the text is a button the eye has to hunt
                                                    // for on every row.
                                                    td { class: "w-8 text-right align-top",
                                                        SettingInfo {
                                                            name: v.name.clone(),
                                                            help: v.help.clone(),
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
        }
    }
}

/// The settings worth looking at first, and what each one decides.
///
/// THIS LIST IS THIS APP'S, not the server's, and it is the only thing on
/// this panel that is a judgement rather than a reading. MariaDB ranks
/// nothing: `SHOW VARIABLES` is 137 alphabetical rows and the help text says
/// what each one does, never which matter. So the order below is argued for
/// in the panel's own explanation rather than presented as fact, and every
/// value beside it is still read live.
///
/// Why these eight. The first three are the classic throughput levers - how
/// much stays in memory, how often a commit reaches disk, and how much redo
/// can be outstanding before a checkpoint stalls writes. The next three are
/// about the storage underneath: whether pages are cached twice, and the two
/// that between them decide how fast the background flusher may go - a floor
/// without its ceiling settles nothing, which is why they are a pair rather
/// than one entry. The seventh trades a write for crash safety. The last
/// cannot be changed at all after the data directory exists, which is why it
/// is here: a setting nobody can fix later belongs where it is seen early.
///
/// IT WAS SEVEN UNTIL 2026-11-15, and the eighth was left off for a bad
/// reason worth recording: `innodb_io_capacity_max` mattered, but including
/// it would have made the count disagree with the label. That is the label
/// deciding the content. The fix is the one that was available all along -
/// rename the label - and the rule it leaves behind is that a name counting
/// things follows the list, never the other way round.
pub(super) const TOP_SETTINGS: [(&str, &str); 8] = [
    (
        "innodb_buffer_pool_size",
        "How much data and index stays in RAM. The single biggest lever on read          performance, and the one that starts to matter the moment the working set          outgrows it.",
    ),
    (
        "innodb_flush_log_at_trx_commit",
        "Whether a commit reaches disk before it is acknowledged. 1 is durable and          slowest; 2 and 0 trade a window of committed-but-lost writes for throughput.",
    ),
    (
        "innodb_log_file_size",
        "How much redo can be outstanding. Too small under write load means constant          checkpoint flushing. Resizable while the server runs, on this version.",
    ),
    (
        "innodb_flush_method",
        "Whether pages are cached twice - once by InnoDB, once by the operating system.          O_DIRECT skips the second copy.",
    ),
    (
        "innodb_io_capacity",
        "How fast the background flusher may go, in IOPS. The default assumes a spinning          disk and is far below what an SSD will take.",
    ),
    (
        "innodb_io_capacity_max",
        "The ceiling the flusher may reach when it has fallen behind. Raising io_capacity \
         without it moves the floor and leaves the ceiling where it was, so the two are \
         set together or not at all.",
    ),
    (
        "innodb_doublewrite",
        "Protection against half-written pages after a power loss. Turning it off is          faster and risks a corrupt page nothing will repair.",
    ),
    (
        "innodb_page_size",
        "Row and index density. Fixed when the data directory was created: changing it          later means dumping, re-initialising and restoring, which gets more expensive          with every machine that reports.",
    ),
];

/// The eight, in that order, with the same controls the groups give them.
///
/// Rows, not prose: a reader who came here to see whether the buffer pool is
/// big enough wants this server's number and a way to change it, not an
/// article. The sentence beside each says why it is on the list, which is
/// the only part this app is asserting.
///
/// A name the server does not report is skipped rather than shown empty -
/// the list is written here and the settings come from the server, so the
/// two can disagree after an upgrade, and a row with no value would be this
/// app claiming a setting exists because it used to.
#[component]
pub(super) fn TopSettings(
    groups: Vec<api::InnodbGroup>,
    writes_enabled: bool,
    can_persist: bool,
    on_set: EventHandler<()>,
) -> Element {
    let mut rows: Vec<(api::InnodbSetting, &'static str)> = Vec::new();
    for (name, why) in TOP_SETTINGS {
        if let Some(v) = groups
            .iter()
            .flat_map(|g| g.variables.iter())
            .find(|v| v.name == name)
        {
            rows.push((v.clone(), why));
        }
    }

    rsx! {
        div { class: "mb-2 flex flex-wrap items-center gap-x-3",
            div { class: "flex items-center gap-2",
                h3 { class: "text-sm font-semibold tracking-tight", "Top 8" }
                TopInfo {}
            }
            span { class: "text-xs text-base-content/60",
                "This app's ranking, not the server's. Every value is read live."
            }
        }

        div { class: "overflow-x-auto",
            table { class: "table table-sm",
                tbody {
                    for (v , why) in rows.iter() {
                        tr { key: "{v.name}",
                            td { class: "font-mono text-xs whitespace-nowrap align-top",
                                "{v.name}"
                            }
                            td { class: "align-top",
                                SettingValue {
                                    setting: v.clone(),
                                    writes_enabled,
                                    can_persist,
                                    on_set: move |_| on_set.call(()),
                                }
                            }
                            td { class: "max-w-md text-xs text-base-content/70", "{why}" }
                            td { class: "w-8 text-right align-top",
                                SettingInfo { name: v.name.clone(), help: v.help.clone() }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Why these eight and not eight others.
#[component]
pub(super) fn TopInfo() -> Element {
    rsx! {
        InfoButton {
            title: "Top 8".to_string(),
            body: "The only list on this panel that is an opinion. MariaDB ranks nothing - \
                   its help text says what each variable does and never which of them \
                   matter - so these eight are chosen here, and the sentence beside each \
                   row is the argument for it rather than something read off the server. \
                   What they have in common is that each one decides something no other \
                   variable can compensate for: how much stays in memory, how often a \
                   commit reaches disk, how much redo may be outstanding, whether pages \
                   are cached twice, the floor and the ceiling on how fast the flusher \
                   may go, whether a half-written page is survivable, and how densely \
                   rows are packed. It was seven until the io_capacity ceiling was left \
                   off to keep the count tidy, which is the label deciding the list; the \
                   list decides the label. Two of them are \
                   taken at startup and appear under Startup as well - and the last, the \
                   page size, is fixed when the data directory is created, so it is the \
                   one whose cost to change rises with every machine that reports. \
                   Nothing here says any of them is currently wrong on this server: the \
                   values are read live beside each row, and on a database that fits \
                   entirely in the buffer pool none of these will be measurable. They are \
                   the ones to look at first when that stops being true, which is a \
                   question of how large the install grows rather than of how it is \
                   configured today."
                .to_string(),
        }
    }
}

/// What the Startup tab is, beside the tab itself.
///
/// Its own component because it is rendered from the strip, which is in a
/// different part of the tree from the list it describes - and because the
/// explanation is the longest thing on this page, which would otherwise sit
/// in the middle of the markup that draws eight tab buttons.
#[component]
pub(super) fn StartupInfo() -> Element {
    rsx! {
        InfoButton {
            title: "Variables taken at startup".to_string(),
                body: "These are read once, as the server starts, before any client can \
                       connect and therefore before any SQL exists to send - so neither the \
                       controls above nor the file this app keeps them in can touch them. \
                       Only a configuration file the server reads at startup can, and on \
                       this machine there is exactly one: /etc/my.cnf, a read-only Nix store \
                       path. Three things close every other route, each measured on this \
                       install rather than assumed. The unit starts the server with \
                       --defaults-file, and that makes --defaults-extra-file be ignored \
                       outright - with both given, the server reports only bind-address, \
                       datadir and port, where the extra file alone is read in full - so \
                       there is no second file to drop beside the first. /etc/systemd/system \
                       is a symlink into /etc/static and read-only, so there is no unit \
                       drop-in either, and the start script's only variable parts are two \
                       Galera environment variables that come from the unit itself. And \
                       restarting the database is a system service, which is root. So no \
                       script, and nothing this app runs as, can restart MariaDB with one of \
                       these changed - which is the whole of what cannot be automated here, \
                       and it is about this operating system's model rather than about \
                       MariaDB. What does work is the declarative route: set it under \
                       services.mysql.settings.mysqld in the NixOS configuration and \
                       rebuild. That rewrites my.cnf and restarts the database into the new \
                       value by itself, because the unit's restart trigger is the my.cnf \
                       store path - so it is one root action, not a config edit plus a \
                       restart someone has to remember."
                        .to_string(),
        }
    }
}

/// The settings SQL cannot reach, and what changing one actually takes.
///
/// The counterpart to the panel above: those are the settings a running
/// server will take a new value for, these are the ones it reads once before
/// any SQL exists to send. The page would be incoherent without them - 106
/// rows with controls and 31 without, and no statement anywhere about why -
/// so the division is named rather than left to be inferred from which rows
/// happen to have a dropdown.
///
/// Built from the same fetch as the panel: this is a filter over rows
/// already on screen, not a second request, and the count is whatever the
/// server reported rather than a number written here. The group each one
/// falls in is carried through because it is the only grouping this app has
/// - the same seven the strip above uses - and a reader looking for one of
/// these will look for it where the panel put it.
#[component]
pub(super) fn Startup(groups: Vec<api::InnodbGroup>) -> Element {
    // Group order is the panel's order, which is INNODB_GROUPS' order, so a
    // reader scanning this list meets the categories in the sequence the
    // strip above showed them.
    let mut rows: Vec<(String, api::InnodbSetting)> = Vec::new();
    for g in groups.iter() {
        for v in g.variables.iter().filter(|v| v.read_only) {
            rows.push((g.category.clone(), v.clone()));
        }
    }
    let categories = rows
        .iter()
        .map(|(c, _)| c.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let total: usize = groups.iter().map(|g| g.variables.len()).sum();

    rsx! {
        div { class: "mb-2 flex flex-wrap items-center gap-x-3",
            span { class: "text-xs text-base-content/60",
                "{rows.len()} of {total} variables, across {categories} of the 7 groups"
            }
        }

        div { class: "overflow-x-auto",
                table { class: "table table-sm",
                    tbody {
                        for (category , v) in rows.iter() {
                            tr { key: "{v.name}",
                                td { class: "font-mono text-xs whitespace-nowrap", "{v.name}" }
                                td { class: "font-mono text-xs break-all", "{v.value}" }
                                // The group it would be under in the strip
                                // above, so a setting found here can be
                                // found there - this app has one grouping
                                // and both lists use it.
                                td { class: "text-xs whitespace-nowrap text-base-content/60",
                                    "{category}"
                                }
                            td { class: "w-8 text-right align-top",
                                SettingInfo { name: v.name.clone(), help: v.help.clone() }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One setting's value: a control where the server will take a change, the
/// value as text where it will not.
///
/// Which it is comes from the server, never from a list here: READ_ONLY says
/// whether there is a control, VARIABLE_TYPE and ENUM_VALUE_LIST say which
/// one, and the range and block size furnish it. 106 of this server's 137
/// settings are writable; the other 31 are taken at startup and render as
/// they always did.
///
/// Every control is applied explicitly rather than on change. A select that
/// writes as it is opened is a server setting changed by scrolling, and the
/// one request this app makes that is not a read should take a decision.
///
/// What is shown after a write is what the server reports, not what was
/// typed: ask the buffer pool for 100000000 and it is 100663296, because the
/// value is rounded to the setting's block size.
#[component]
pub(super) fn SettingValue(
    setting: api::InnodbSetting,
    writes_enabled: bool,
    /// Whether a startup file is configured. Without one there is nothing to
    /// write, so the row offers no Keep button and the panel's header says
    /// why - rather than a button that writes a file nothing reads.
    can_persist: bool,
    /// Fires after a write lands, so the panel can re-read every value - one
    /// setting can move another, and a table that only updated the row that
    /// was touched would be quietly wrong about the rest.
    on_set: EventHandler<()>,
) -> Element {
    let api::InnodbSetting {
        name,
        value,
        read_only,
        options,
        kind,
        min,
        max,
        block,
        persisted,
        ..
    } = setting.clone();

    let mut draft = use_signal(|| value.clone());
    let mut busy = use_signal(|| false);
    let mut failure = use_signal(|| None::<String>);
    let mut settled = use_signal(|| None::<String>);

    // The row re-renders with a fresh value after every refetch, so the draft
    // has to follow the server rather than keep whatever was in the box, or
    // a rounded value would be overwritten by the number that was asked for.
    use_effect(use_reactive(&value, move |v| {
        draft.set(v);
        settled.set(None);
    }));

    let dirty = draft() != value;
    let numeric = options.is_empty() && (kind.contains("INT") || kind == "DOUBLE");

    // The whole point of showing the file beside the server: MariaDB stops
    // replaying the startup file at its first failing line, so a setting can
    // be written there and silently not applied. The server's value is the
    // truth; this says what the next restart intends.
    let drifted = persisted.as_ref().is_some_and(|p| *p != value);

    // Cloned per closure rather than captured: three of them want the name,
    // and the component owns exactly one.
    let apply_name = name.clone();
    let apply = move |_| {
        let (n, v) = (apply_name.clone(), draft());
        busy.set(true);
        failure.set(None);
        spawn(async move {
            match api::set_innodb(&n, &v).await {
                Ok(change) => {
                    // Said out loud only when it differs from the request:
                    // the server rounding 100000000 to 100663296 is the
                    // kind of thing a reader must not have to notice.
                    if change.value != change.requested {
                        settled.set(Some(change.value.clone()));
                    }
                    on_set.call(());
                }
                Err(e) => failure.set(Some(e)),
            }
            busy.set(false);
        });
    };

    // Writes the value the server actually has, not the draft: Keep only
    // appears when the two already agree, so there is one value to mean.
    let persist_keep = {
        let (n, v) = (name.clone(), value.clone());
        move |_| {
            let (n, v) = (n.clone(), v.clone());
            busy.set(true);
            failure.set(None);
            spawn(async move {
                if let Err(e) = api::persist_innodb(&n, Some(&v)).await {
                    failure.set(Some(e));
                }
                busy.set(false);
                on_set.call(());
            });
        }
    };

    let persist_drop = {
        let n = name.clone();
        move |_| {
            let n = n.clone();
            busy.set(true);
            failure.set(None);
            spawn(async move {
                if let Err(e) = api::persist_innodb(&n, None).await {
                    failure.set(Some(e));
                }
                busy.set(false);
                on_set.call(());
            });
        }
    };

    if read_only {
        return rsx! {
            div { class: "flex items-center gap-2",
                span { class: "font-mono text-xs break-all", "{value}" }
                // Said, not implied by an absent control: a row with nothing
                // beside it reads as an oversight.
                span { class: "badge badge-ghost badge-xs whitespace-nowrap", "at startup" }
            }
        };
    }

    rsx! {
        div { class: "flex flex-col gap-1",
            div { class: "flex flex-wrap items-center gap-2",
                if !options.is_empty() {
                    select {
                        class: "select select-bordered select-xs w-40 font-mono",
                        disabled: !writes_enabled || busy(),
                        value: "{draft}",
                        onchange: move |e| draft.set(e.value()),
                        for o in options.iter() {
                            option { key: "{o}", value: "{o}", "{o}" }
                        }
                    }
                } else {
                    input {
                        class: "input input-bordered input-xs w-56 font-mono",
                        r#type: if numeric { "number" } else { "text" },
                        min: min.clone().unwrap_or_default(),
                        max: max.clone().unwrap_or_default(),
                        step: block.clone().unwrap_or_default(),
                        disabled: !writes_enabled || busy(),
                        value: "{draft}",
                        oninput: move |e| draft.set(e.value()),
                    }
                }

                // Only once the value differs from the server's, so 106 live
                // buttons do not sit on a page where nothing has been asked
                // for yet.
                if dirty && writes_enabled {
                    button {
                        class: "btn btn-xs",
                        disabled: busy(),
                        onclick: apply,
                        if busy() {
                            span { class: "loading loading-spinner loading-xs" }
                        }
                        "Apply"
                    }
                    button {
                        class: "btn btn-ghost btn-xs",
                        disabled: busy(),
                        onclick: move |_| {
                            draft.set(value.clone());
                            failure.set(None);
                        },
                        "Reset"
                    }
                }
            }

            // Keeping is a second decision, taken after a value is the
            // one you want: the live change is instant, this is about what
            // the server comes back as.
            if can_persist && writes_enabled && !dirty {
                div { class: "flex flex-wrap items-center gap-2",
                    if persisted.is_some() {
                        span {
                            class: if drifted { "badge badge-warning badge-xs whitespace-nowrap" } else { "badge badge-ghost badge-xs whitespace-nowrap" },
                            "kept at startup"
                        }
                        button {
                            class: "btn btn-ghost btn-xs",
                            disabled: busy(),
                            onclick: persist_drop,
                            "Stop keeping"
                        }
                    } else {
                        button {
                            class: "btn btn-ghost btn-xs",
                            disabled: busy(),
                            onclick: persist_keep,
                            "Keep"
                        }
                    }
                }
            }

            if drifted {
                p { class: "text-xs text-warning break-words",
                    "The startup file asks for "
                    span { class: "font-mono", "{persisted.clone().unwrap_or_default()}" }
                    ", which is not what the server has. MariaDB stops replaying that file "
                    "at its first failing line, so a line above this one may have been "
                    "rejected."
                }
            }

            if let Some(v) = settled() {
                p { class: "text-xs text-base-content/60",
                    "The server rounded it to "
                    span { class: "font-mono", "{v}" }
                    "."
                }
            }
            if let Some(e) = failure() {
                p { class: "text-xs text-error break-words", "{e}" }
            }
        }
    }
}

/// The info button on one InnoDB setting.
///
/// Its own component because the absent case needs saying, not hiding. Two of
/// this server's 137 variables have no description in `mariadbd --help
/// --verbose`, and a row with no button there would read as "nothing to
/// explain" rather than "the server does not say" - the same distinction
/// between absent and unavailable the rest of this app insists on.
///
/// The body is the server's own sentence verbatim; see glpi::innodb_help for
/// why none of it is written here.
#[component]
pub(super) fn SettingInfo(name: String, help: Option<String>) -> Element {
    rsx! {
        InfoButton {
            title: name.clone(),
            body: match &help {
                Some(h) => h.clone(),
                None => format!(
                    "The server does not describe this one. {name} is reported by SHOW \
                     VARIABLES but has no entry in `mariadbd --help --verbose`, which is \
                     where every other description on this panel comes from - so there is \
                     nothing to quote, and nothing is invented in its place. Two of this \
                     server's 137 InnoDB variables are in that position."
                ),
            },
        }
    }
}
