//! Security posture: four high-level questions about this install.
//!
//! Three states, never two. Most of what matters here cannot be fully
//! determined - a password cannot be verified, only observed never to have
//! changed - so "unknown" is a first-class answer and is never coloured like
//! "fine". That is the same rule the rest of this app applies to an empty
//! list versus a failed fetch.
//!
//! There is deliberately no overall score. One number hides which check
//! failed and invites tuning the number rather than the system.
use crate::api::{self, Finding, PostureTile};
use crate::components::{InfoButton, InfoSection, Panel};
use crate::glpi_link;
use dioxus::prelude::*;

#[component]
pub fn Sec() -> Element {
    let tiles = use_resource(|| async move { api::fetch_posture().await });

    rsx! {
        match &*tiles.read_unchecked() {
            Some(Err(e)) => rsx! {
                div { class: "alert alert-error",
                    div {
                        div { class: "font-semibold", "Could not read the posture checks." }
                        pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{e}" }
                    }
                }
            },
            Some(Ok(list)) => rsx! {
                p { class: "mb-5 max-w-prose text-sm text-base-content/70",
                    "What this app and the GLPI it reads are currently configured to allow. "
                    "Every check says what it cannot establish, because a check you trust "
                    "further than it reaches is worse than no check."
                }
                // Jump links, the same plain #anchors the Database page uses.
                // The two panels below are fixed, so their links are too.
                div { class: "mb-4 text-sm",
                    for (i , t) in list.iter().enumerate() {
                        span { key: "{t.id}",
                            if i > 0 {
                                " \u{b7} "
                            }
                            a { class: "link link-primary", href: "#sec-{t.id}", "{t.title}" }
                        }
                    }
                    if !list.is_empty() {
                        " \u{b7} "
                    }
                    a { class: "link link-primary", href: "#sec-glpi-health", "GLPI's own health" }
                    " \u{b7} "
                    a { class: "link link-primary", href: "#sec-login-sessions", "Login sessions" }
                    " \u{b7} "
                    a { class: "link link-primary", href: "#sec-login-limits", "Login Limits" }
                    " \u{b7} "
                    a { class: "link link-primary", href: "#sec-ldap-password", "LDAP password change" }
                }
                div { class: "grid gap-4 lg:grid-cols-2",
                    for t in list.iter() {
                        div { key: "{t.id}", id: "sec-{t.id}",
                            TileCard { tile: t.clone() }
                        }
                    }
                }

                // Below the tiles, and each fetching on its own. The tiles are
                // the page's answer and must not wait on either of these.
                div { class: "mt-6 grid gap-4",
                    div { id: "sec-glpi-health", GlpiHealthPanel {} }
                    div { id: "sec-login-sessions", LoginSessionPanel {} }
                    div { id: "sec-login-limits", LoginLimitsPanel {} }
                    div { id: "sec-ldap-password", LdapPasswordPanel {} }
                }
            },
            None => rsx! {
                div { class: "flex items-center gap-2 text-base-content/60",
                    span { class: "loading loading-spinner loading-sm" }
                    "Loading…"
                }
            },
        }
    }
}

/// Amber for attention, not red: these are observations about how something
/// is configured, not something that has broken. Red here would compete with
/// the Agents page, where red means a machine has actually gone quiet.
fn badge_for(state: &str) -> (&'static str, &'static str) {
    match state {
        "ok" => ("badge badge-success badge-sm", "ok"),
        "attention" => ("badge badge-warning badge-sm", "attention"),
        _ => ("badge badge-ghost badge-sm", "unknown"),
    }
}

#[component]
fn TileCard(tile: PostureTile) -> Element {
    let (badge, label) = badge_for(&tile.state);
    let attention = tile
        .findings
        .iter()
        .filter(|f| f.state == "attention")
        .count();

    rsx! {
        section { class: "rounded-box border border-base-300 bg-base-100 shadow-sm",
            div { class: "flex items-center justify-between gap-3 border-b border-base-300 px-4 py-3",
                div { class: "flex items-center gap-2",
                    h2 { class: "text-sm font-semibold tracking-tight", "{tile.title}" }
                    InfoButton {
                        title: tile.title.clone(),
                        body: "What this tile checks, and the limit of what it can tell you."
                            .to_string(),
                        sections: vec![
                            InfoSection::new("What it cannot check", &tile.cannot_check),
                            InfoSection::new(
                                "Why there is no score",
                                "Each finding stands on its own. A single number would hide \
                                 which check failed, and would invite improving the number \
                                 rather than the thing it measures.",
                            ),
                            InfoSection::new(
                                "Unknown is not ok",
                                "A check that could not run is shown as unknown and never as \
                                 passing. Most of what matters here is only partly \
                                 observable, so the difference is the point.",
                            ),
                        ],
                    }
                }
                div { class: "flex items-center gap-2",
                    if attention > 0 {
                        span { class: "text-xs text-base-content/60", "{attention} to look at" }
                    }
                    span { class: "{badge}", "{label}" }
                }
            }

            ul { class: "divide-y divide-base-300",
                for f in tile.findings.iter() {
                    FindingRow { key: "{f.label}", finding: f.clone() }
                }
            }
        }
    }
}

#[component]
fn FindingRow(finding: Finding) -> Element {
    let (badge, _) = badge_for(&finding.state);
    let href = finding.link.as_deref().and_then(glpi_link::link);

    rsx! {
        li { class: "px-4 py-3",
            div { class: "flex items-start gap-2",
                span { class: "{badge} mt-0.5 shrink-0" }
                div { class: "min-w-0",
                    div { class: "text-sm font-medium", "{finding.label}" }
                    p { class: "mt-0.5 text-sm leading-relaxed text-base-content/70",
                        "{finding.detail}"
                    }
                    if let Some(h) = href {
                        a {
                            class: "link link-primary mt-1 inline-block text-xs",
                            href: "{h}",
                            target: "_blank",
                            rel: "noopener noreferrer",
                            "Change this in GLPI ↗"
                        }
                    }
                }
            }
        }
    }
}

/// GLPI's own health, with its automatic actions as the headline.
///
/// This belongs on this page rather than the Status page because it is about
/// the install's condition rather than about whether this dashboard can read
/// it. The headline is the scheduled work: a GLPI task that stopped running
/// is the same failure this app was built to find one layer down, and GLPI
/// reports it while nothing here read it before.
#[component]
fn GlpiHealthPanel() -> Element {
    let status = use_resource(|| async move { api::fetch_system_status().await });

    rsx! {
        Panel {
            title: "GLPI's own health".to_string(),
            subtitle: "What the install says about itself".to_string(),
            info: "GLPI runs scheduled work of its own, and a task that stops looks exactly \
                  like a task with nothing to do - the same blind spot this app exists to \
                  close for inventory agents. Why a stuck task matters here: GLPI's \
                  automatic actions are what keep its own data moving. One that has hung \
                  reports nothing and blocks nothing visibly; the only trace is in this \
                  status check. 12.0 added a separate list for actions that failed \
                  repeatedly and now need a human, which is a stronger signal than hung. Why \
                  the headline figure is not shown: GLPI publishes an overall status, and it \
                  is the rollup across every service written back into the GLPI entry - so \
                  it reads as a problem whenever anything at all is unhappy, including a \
                  stuck task that has nothing to do with GLPI's own health. The schema check \
                  below is GLPI's actual condition; the rollup is shown separately and \
                  labelled as such. Unknown is most of this install: LDAP, IMAP, CAS and \
                  mail collection all report no data here because none of them is \
                  configured. That is not a fault and is not shown as one - but it is also \
                  not health, so it reads as unknown."
                .to_string(),
            match &*status.read_unchecked() {
                None => rsx! {
                    div { class: "flex items-center gap-2 text-base-content/60",
                        span { class: "loading loading-spinner loading-sm" }
                        "Asking GLPI about itself…"
                    }
                },
                Some(Err(e)) => rsx! {
                    div { class: "alert alert-error",
                        div {
                            div { class: "font-semibold", "Could not read GLPI's status." }
                            pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{e}" }
                        }
                    }
                },
                Some(Ok(s)) => {
                    let (cron_badge, cron_label) = badge_for(&s.crontask_state);
                    let (schema_badge, schema_label) = badge_for(&s.schema_state);
                    rsx! {
                        // The automatic actions first: it is the only part of
                        // this that is this app's own subject.
                        div { class: "mb-4",
                            div { class: "mb-1 flex flex-wrap items-center gap-2",
                                span { class: "font-semibold", "Automatic actions" }
                                span { class: "{cron_badge}", "{cron_label}" }
                            }
                            if s.stuck.is_empty() && s.errored.is_empty() {
                                div { class: "text-sm text-base-content/70",
                                    "Nothing hung and nothing in error."
                                }
                            }
                            if !s.stuck.is_empty() {
                                div { class: "mt-1 text-sm",
                                    span { class: "text-base-content/70", "Hung: " }
                                    for n in s.stuck.iter() {
                                        span { class: "badge badge-warning badge-outline badge-sm font-mono mr-1",
                                            "{n}"
                                        }
                                    }
                                }
                            }
                            if !s.errored.is_empty() {
                                div { class: "mt-1 text-sm",
                                    span { class: "text-base-content/70",
                                        "Failed repeatedly, needs a human: "
                                    }
                                    for n in s.errored.iter() {
                                        span { class: "badge badge-warning badge-sm font-mono mr-1",
                                            "{n}"
                                        }
                                    }
                                }
                            }
                            if let Some(msg) = s.crontask_summary.as_ref() {
                                div { class: "mt-1 font-mono text-xs text-base-content/50", "{msg}" }
                            }
                        }

                        div { class: "mb-4",
                            div { class: "mb-1 flex flex-wrap items-center gap-2",
                                span { class: "font-semibold", "Database schema" }
                                span { class: "{schema_badge}", "{schema_label}" }
                            }
                            if s.redacted {
                                // Not a schema problem: GLPI hid the answer.
                                div { class: "text-sm text-base-content/70",
                                    "GLPI served the anonymous view of this check, which reports "
                                    "a current install as out of date regardless. Nothing can be "
                                    "concluded from it - and this app should not be seeing that "
                                    "view, so the reading itself is the finding."
                                }
                            } else if let Some(installed) = s.schema_installed.as_ref() {
                                div { class: "font-mono text-xs text-base-content/70",
                                    "{installed}"
                                }
                                if s.schema_defined.as_ref() != Some(installed) {
                                    div { class: "mt-1 text-sm",
                                        "The code expects "
                                        span { class: "font-mono", "{s.schema_defined.clone().unwrap_or_default()}" }
                                        " - a migration has not been run."
                                    }
                                }
                            }
                        }

                        div { class: "overflow-x-auto",
                            table { class: "table table-sm",
                                thead {
                                    tr {
                                        th { "Service" }
                                        th { "State" }
                                        th { "GLPI's word" }
                                    }
                                }
                                tbody {
                                    for svc in s.services.iter() {
                                        ServiceRow { key: "{svc.name}", svc: svc.clone(), overall: s.overall.clone() }
                                    }
                                }
                            }
                        }

                        p { class: "mt-3 max-w-prose text-xs text-base-content/60", "{s.cannot_check}" }
                    }
                },
            }
        }
    }
}

/// One service row.
#[component]
fn ServiceRow(svc: api::StatusService, overall: String) -> Element {
    let (badge, label) = badge_for(&svc.state);

    // The `glpi` row's status is the global rollup rather than that service's
    // own health, so it is labelled instead of being shown as a verdict about
    // GLPI. See glpi::system_status for why GLPI writes it there.
    let is_rollup = svc.name == "glpi";

    rsx! {
        tr {
            td { class: "font-mono text-xs",
                "{svc.name}"
                if is_rollup {
                    span { class: "ml-2 badge badge-ghost badge-xs", "rollup of all services" }
                }
            }
            td {
                if is_rollup {
                    span { class: "{badge_for(&overall).0}", "{badge_for(&overall).1}" }
                } else {
                    span { class: "{badge}", "{label}" }
                }
            }
            td { class: "font-mono text-xs text-base-content/50",
                "{svc.raw.clone().unwrap_or_default()}"
            }
        }
    }
}

/// The Login Limits text, shared by the panel below and the "Login limits"
/// info button on /admin/ldap, so the two never drift apart. A link to the
/// panel could not work: Login sessions above it loads later and grows by
/// hundreds of rows, pushing the panel away after any jump.
///
/// Static text, not a live check: every line was read from the GLPI 12.0.1
/// source or this install on 2026-12-08 (see ~/docs/gl-ldap-plan.md). A
/// setting changed since then is not reflected here, which the subtitle says.
const LOGIN_LIMITS_INTRO: &str =
    "What limits a password guess against GLPI and the LDAP directory behind it. \
     GLPI changes an LDAP password nowhere, so a password-change page is planned; \
     its four limits are listed as planned, not as in force. Read from GLPI 12.0.1 \
     and this install on 2026-12-08: a setting changed since then is not reflected.";

/// (limit, where, state, detail). State uses the page's three badges: "ok" in
/// force, "attention" absent, anything else (here "planned") unknown.
const LOGIN_LIMITS: [(&str, &str, &str, &str); 8] = [
    (
        "Delay or lockout after a wrong password",
        "GLPI login",
        "attention",
        "None. Nothing in Auth.php, AuthLDAP.php or front/login.php slows or blocks \
             repeated failures, for internal and LDAP accounts alike.",
    ),
    (
        "Cross-site request protection",
        "GLPI login",
        "ok",
        "Header-based, not a form token: every POST is checked against the browser's \
             Sec-Fetch-Site header, or Origin for older browsers (CheckCsrfListener). The \
             login form carries no token.",
    ),
    (
        "Password rules",
        "GLPI internal accounts",
        "attention",
        "Configured (8 characters, capital, letter, number, symbol) but not enforced: \
             use_password_security is off. They would not cover LDAP accounts anyway.",
    ),
    (
        "Password policy",
        "OpenLDAP directory",
        "attention",
        "None: no ppolicy overlay, so no minimum length, history or lockout. The \
             directory listens on 127.0.0.1 only, so guesses arrive through GLPI's login \
             or from this machine.",
    ),
    (
        "POST only",
        "Password-change page (planned)",
        "planned",
        "The page answers a change only on POST, never on a GET with values in the URL.",
    ),
    (
        "Per-session form token",
        "Password-change page (planned)",
        "planned",
        "A token tied to the session, so a form posted from another site is refused.",
    ),
    (
        "Minimum length",
        "Password-change page (planned)",
        "planned",
        "A new password below the minimum is refused before it reaches the directory.",
    ),
    (
        "Delay after a wrong password",
        "Password-change page (planned)",
        "planned",
        "A short pause after a wrong current password, so guessing through the page is slow.",
    ),
];

/// The badge word for a Login Limits state, in the popup's headings.
fn limit_state_word(state: &str) -> &'static str {
    match state {
        "planned" => "planned",
        s => badge_for(s).1,
    }
}

/// Login Limits as info-button sections, for /admin/ldap.
pub fn login_limits_info() -> (String, Vec<InfoSection>) {
    let sections = LOGIN_LIMITS
        .iter()
        .map(|(limit, place, state, detail)| {
            InfoSection::new(
                &format!("{limit} \u{2013} {place} ({})", limit_state_word(state)),
                detail,
            )
        })
        .collect();
    (LOGIN_LIMITS_INTRO.to_string(), sections)
}

/// What stands between a password guess and an account: GLPI's login, the
/// OpenLDAP directory behind it, and the planned LDAP password-change page.
#[component]
fn LoginLimitsPanel() -> Element {
    let rows = LOGIN_LIMITS;

    rsx! {
        Panel {
            title: "Login Limits".to_string(),
            subtitle: "Read from GLPI 12.0.1 and this install on 2026-12-08, not live".to_string(),
            info: "What limits a password guess against GLPI and the LDAP directory behind it. \
                  GLPI changes an LDAP password nowhere, so a password-change page is planned; \
                  its four limits are listed as planned, not as in force. Why this is static: \
                  none of these is exposed by GLPI's API, and the LDAP side is not something \
                  this app reads. A setting changed after the date in the subtitle is not \
                  reflected here."
                .to_string(),
            ul { class: "divide-y divide-base-300",
                for (limit , place , state , detail) in rows.iter() {
                    li { key: "{place}-{limit}", class: "py-3",
                        div { class: "flex items-start gap-2",
                            span { class: "{badge_for(state).0} mt-0.5 shrink-0",
                                if *state == "planned" {
                                    "planned"
                                } else {
                                    "{badge_for(state).1}"
                                }
                            }
                            div { class: "min-w-0",
                                div { class: "text-sm font-medium",
                                    "{limit}"
                                    span { class: "ml-2 text-xs font-normal text-base-content/60",
                                        "{place}"
                                    }
                                }
                                p { class: "mt-0.5 text-sm leading-relaxed text-base-content/70",
                                    "{detail}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// How an LDAP password is changed, since GLPI cannot do it.
///
/// Static text, like Login Limits: the commands match the OpenLDAP setup in
/// /etc/nixos/openldap.nix (dc=example,dc=local, ldapi admin as root, users
/// may write their own userPassword) as of 2026-12-08.
const LDAP_PASSWORD_INTRO: &str =
    "Accounts that log in through the LDAP directory (pde, inv, user1) keep their \
     password in OpenLDAP, not in GLPI, and GLPI cannot change it. Use ldappasswd \
     on this machine; the new password works in GLPI at the next login. Both \
     commands ask questions, so run them in a terminal of your own. Replace \
     <login> with the account name, for example uid=inv.";

/// (who, when, command). Both prompt with -S, so they need a terminal of
/// their own; a non-interactive runner cannot answer the prompts.
const LDAP_PASSWORD_OPTIONS: [(&str, &str, &str); 2] = [
    (
        "The user, own password",
        "Knows the current password. No sudo: the directory lets every user change \
             their own password. -S asks for the new one twice, -W then for the current one.",
        "ldappasswd -x -H ldap://127.0.0.1 -D uid=<login>,ou=people,dc=example,dc=local -W -S",
    ),
    (
        "Root, any account",
        "Forgotten password or a reset. Needs no current password: root on the ldapi \
             socket has full control. -S asks for the new one twice.",
        "sudo ldappasswd -Y EXTERNAL -H ldapi:/// -S uid=<login>,ou=people,dc=example,dc=local",
    ),
];

/// LDAP password change as info-button sections, for /admin/ldap.
pub fn ldap_password_info() -> (String, Vec<InfoSection>) {
    let sections = LDAP_PASSWORD_OPTIONS
        .iter()
        .map(|(who, when, cmd)| InfoSection::new(who, &format!("{when}\n\n{cmd}")))
        .collect();
    (LDAP_PASSWORD_INTRO.to_string(), sections)
}

#[component]
fn LdapPasswordPanel() -> Element {
    let options = LDAP_PASSWORD_OPTIONS;

    rsx! {
        Panel {
            title: "LDAP password change".to_string(),
            subtitle: "GLPI cannot change it; the directory can".to_string(),
            info: "Accounts that log in through the LDAP directory (pde, inv, user1) keep their \
                  password in OpenLDAP, not in GLPI. GLPI shows password fields only for its \
                  own internal accounts and has no code that writes a password to a \
                  directory, so the change happens with ldappasswd on this machine. The new \
                  password works in GLPI at the next login. Both commands prompt for input, \
                  so run them in a terminal of your own. A web page for this is planned; its \
                  limits are under Login Limits."
                .to_string(),
            ul { class: "divide-y divide-base-300",
                for (who , when , cmd) in options.iter() {
                    li { key: "{who}", class: "py-3",
                        div { class: "text-sm font-medium", "{who}" }
                        p { class: "mt-0.5 text-sm leading-relaxed text-base-content/70", "{when}" }
                        pre { class: "mt-2 overflow-x-auto rounded bg-base-200 p-2 font-mono text-xs",
                            "{cmd}"
                        }
                    }
                }
            }
            p { class: "mt-3 max-w-prose text-xs text-base-content/60",
                "Replace <login> with the account name, for example uid=inv. GLPI's own accounts "
                "(glpi) change their password in GLPI as before."
            }
        }
    }
}

/// Who is logged into GLPI, and whether this account may see all of them.
#[component]
fn LoginSessionPanel() -> Element {
    let report = use_resource(|| async move { api::fetch_login_sessions().await });

    rsx! {
        Panel {
            title: "Login sessions".to_string(),
            subtitle: "New in GLPI 12".to_string(),
            info: "Who holds a live session in GLPI, authenticating how, and from where. GLPI \
                  11 could not answer this at any API version. Read the scope before the \
                  list: GLPI narrows this list to the account's own sessions unless that \
                  account may change configuration - and it answers successfully either way, \
                  without saying it narrowed anything. So under a narrowed scope a short \
                  list means \u{201c}only mine\u{201d} and says nothing whatever about who \
                  else is signed in. The scope is stated above the table for that reason. \
                  Why this app's own sessions dominate: Each time this dashboard \
                  authenticates, GLPI records a session, and an API sign-in never explicitly \
                  ends - it expires. So these accumulate, and most of them are this app. \
                  GLPI 12 added a scheduled task to purge old login history, which is the \
                  intended answer to that growth. It starts at the upgrade: The table behind \
                  this is new in GLPI 12, so it holds nothing from before this install was \
                  upgraded. An empty or short history is not evidence about the past."
                .to_string(),
            match &*report.read_unchecked() {
                None => rsx! {
                    div { class: "flex items-center gap-2 text-base-content/60",
                        span { class: "loading loading-spinner loading-sm" }
                        "Reading sessions…"
                    }
                },
                Some(Err(e)) => rsx! {
                    div { class: "alert alert-error",
                        div {
                            div { class: "font-semibold", "Could not read the login sessions." }
                            div { class: "text-sm",
                                "On a GLPI older than 12 this endpoint does not exist, which "
                                "reads as a 404 rather than as an empty list."
                            }
                            pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{e}" }
                        }
                    }
                },
                Some(Ok(r)) => rsx! {
                    div { class: "mb-4 flex flex-wrap items-center gap-2 text-sm",
                        match r.scope.as_str() {
                            "fleet" => rsx! {
                                span { class: "badge badge-success badge-sm", "every user" }
                                span { class: "text-base-content/70",
                                    "This account may see all sessions, so the list is complete."
                                }
                            },
                            "self_only" => rsx! {
                                span { class: "badge badge-warning badge-sm", "this account only" }
                                span { class: "text-base-content/70",
                                    "GLPI narrowed this to this app's own sessions. It says "
                                    "nothing about who else is signed in."
                                }
                            },
                            _ => rsx! {
                                span { class: "badge badge-ghost badge-sm", "scope unknown" }
                                span { class: "text-base-content/70",
                                    "This account's own rights could not be read, so whether the "
                                    "list is complete is unknown - it is not assumed to be."
                                }
                            },
                        }
                    }

                    if r.sessions.is_empty() {
                        div { class: "text-sm text-base-content/70",
                            "No sessions recorded."
                            if r.scope != "fleet" {
                                " Under the scope above, that is not the same as nobody being signed in."
                            }
                        }
                    } else {
                        div { class: "overflow-x-auto",
                            table { class: "table table-sm",
                                thead {
                                    tr {
                                        th { "User" }
                                        th { "How" }
                                        th { "From" }
                                        th { "Signed in" }
                                        th { "Last used" }
                                        th { "Ended" }
                                    }
                                }
                                tbody {
                                    for s in r.sessions.iter() {
                                        tr { key: "{s.id.unwrap_or_default()}",
                                            td { "{s.user.clone().unwrap_or_default()}" }
                                            td { class: "text-xs", "{s.auth_label}" }
                                            td { class: "font-mono text-xs",
                                                "{s.ip_address.clone().unwrap_or_default()}"
                                            }
                                            td { class: "font-mono text-xs",
                                                "{s.logged_in_at.clone().unwrap_or_default()}"
                                            }
                                            td { class: "font-mono text-xs",
                                                "{s.last_activity_at.clone().unwrap_or_default()}"
                                            }
                                            td { class: "text-xs",
                                                match s.logged_out_at.as_ref() {
                                                    Some(t) => rsx! { span { class: "font-mono", "{t}" } },
                                                    None => rsx! {
                                                        span { class: "badge badge-ghost badge-sm", "still open" }
                                                    },
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    p { class: "mt-3 max-w-prose text-xs text-base-content/60", "{r.cannot_check}" }
                },
            }
        }
    }
}
