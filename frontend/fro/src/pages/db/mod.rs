//! Where GLPI actually keeps the things this app reads - and where it does
//! not.
//!
//! This page is reference, not telemetry. It answers a question that came up
//! repeatedly while scoping the Rights page: "could we just read the database
//! for that?" For rights VALUES the answer is yes and the app already does it
//! through the API; for almost everything else the answer is no, because it is
//! PHP rather than data. Writing it down stops the question being re-opened
//! from memory.
//!
//! Every table and path named here was read in the GLPI 12.0.1 source or
//! observed against the live instance. The counts, though, are computed from
//! the live /api/rights response rather than quoted - a number nobody
//! re-checks rots into a lie, and this app has already shipped one wrong
//! denominator for exactly that reason.
use crate::api::{self, RightsReport};
use crate::app::Route;
use crate::components::nav;
use crate::components::{FetchError, InfoButton, InfoLink, InfoSection, Panel, StatTile};
use dioxus::prelude::*;
use dioxus_router::Link;

// One file per tab. Split out of this file (then pages/db.rs) on 2026-12-04;
// the page itself and its tab dispatch stay here.
mod api_read;
mod db_read;
mod maria;
mod overview;
mod vars;

use api_read::*;
use db_read::*;
use maria::*;
use overview::*;
use vars::*;

#[component]
pub fn Db(tab: String, sub: String) -> Element {
    let report = use_resource(|| async move { api::fetch_rights().await });

    // The reference panels do not depend on the fetch, so they render either
    // way. Only the counts need it, and a failed count says so rather than
    // taking the whole page down - the same distinction between "absent" and
    // "failed" the rest of this app insists on.
    let counts = match &*report.read_unchecked() {
        Some(Ok(r)) => Some(derive(r)),
        _ => None,
    };

    // Names, not indices, so a reordered strip cannot change what an existing
    // link points at. Unknown or absent is Overview, never an error.
    // "rules" is gone: it is the Rules page now (/admin/rules). An old
    // ?tab=rules link lands on Overview, like any unknown tab.
    const TABS: [&str; 5] = ["overview", "db-read", "api-read", "maria", "vars"];
    let at = TABS.iter().position(|t| *t == tab).unwrap_or(0);

    rsx! {
        // Overview only. It describes the page as a whole, which is what a
        // reader who has just arrived at the top of it needs; further in, it
        // answers a question that reader has already moved past, and the
        // sidebar keeps the structure in view regardless. A named link rather
        // than the usual icon because the mistake it heads off - reading this
        // as a map of GLPI's database, or as the API's schemas - is made
        // before a reader has anything to hover.
        //
        // Every tab strip this page used to carry is in the sidebar now,
        // including the sub-tabs under Maria and api-read, which is why this
        // row holds one link and nothing else.
        if at == 0 {
            div { class: "mb-3 flex flex-wrap items-center gap-x-4 gap-y-2",
                InfoButton {
                    label: "What is this".to_string(),
                    title: "What this page is".to_string(),
                    // One body, no tabs. Merged from four sections holding 1719
                    // characters between them - about fifteen lines at this
                    // modal's width, which fits unscrolled, and a tab strip that
                    // hides text the reader could already see is a click that
                    // buys nothing. Single paragraph because InfoButton renders
                    // body inside a <p>, so blank lines would collapse to spaces.
                    body: "Two tables of GLPI's database, column by column, with each column \
                           marked according to whether anything in this app actually reads it; \
                           the rest of the page is the reasoning around them - what GLPI keeps \
                           as data, what it keeps as program, and what a database account \
                           therefore cannot answer however wide you make it. Only two, but not \
                           because the rest is forbidden: the account was granted SELECT on \
                           glpi_refusedequipments and glpi_logs and nothing else, and since \
                           2026-11-13 it holds every privilege on the server, so all 447 tables \
                           of a GLPI 12.0.1 install are reachable. These two are still the only \
                           ones this app reads, for an unchanged reason - everything else comes \
                           through GLPI's API, which applies the entity and profile rules that \
                           direct database access steps around - so what was once the shape of a \
                           grant is now the shape of a decision. Nothing here describes GLPI's \
                           database as a whole, and it is not meant to grow into that: a table \
                           this app cannot read is a table it cannot be broken by, which is why \
                           it is left out, and the list is the app's own coupling to GLPI's \
                           schema, written down so it can be compared against a GLPI release \
                           rather than documentation of GLPI. One word to disentangle before you \
                           go looking: GLPI's API publishes a description of itself declaring \
                           around 330 schemas - Computer, User, Agent and so on - but those are \
                           shapes of API responses, not tables, and none of them appear here. \
                           The app compares five of them against what it is really sent, which \
                           is how it catches a field GLPI's permissions quietly drop instead of \
                           refusing, and that comparison is a diagnostic run on demand with no \
                           page of its own. If you came here expecting 330 of anything, that is \
                           the list you were thinking of."
                        .to_string(),
                }
            }
        }

        if at == 4 {
            Vars { sub: sub.clone() }
        } else if at == 3 {
            Maria { sub: sub.clone() }
        } else if at == 1 {
            DbRead {}
        } else if at == 2 {
            // Fetches inside the tab, never with the page: this one pulls
            // GLPI's whole OpenAPI document, about 4.6 MB, and the Overview
            // must not pay for a tab nobody opened.
            ApiRead { sub: sub.clone() }
        } else {
            match counts {
                Some(c) => rsx! { Counts { counts: c } },
                // The schema map does not depend on the rights report, so it
                // keeps its tile when the counts beside it are unavailable.
                None => rsx! {
                    div { class: "stats mb-3 border border-base-300 bg-base-100 shadow-sm", SchemaTile {} }
                    div { class: "mb-5 text-sm text-base-content/60",
                        "The figures on this page are read live and are not available right now; "
                        "the rest of the page is reference and is unaffected."
                    }
                },
            }

            WhereItLives {}
            div { class: "mt-5", NotInTheDatabase {} }
            div { class: "mt-5", CustomObjects {} }
        }
    }
}
