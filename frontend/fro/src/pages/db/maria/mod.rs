//! The DB page: the Maria tab (general, storage, databases, heidi). Split out of pages/db.rs on 2026-12-04.
use super::*;

// One file per sub-tab.
mod databases;
mod general;
mod heidi;
mod storage;

use databases::*;
use general::*;
use heidi::*;
use storage::*;

/// What the server is and what GLPI asks of it, as distinct from what GLPI
/// puts in it.
///
/// A container for four sub-tabs: general for the server itself, storage for
/// the choices GLPI's installer makes, db's for what else is on the server,
/// heidi for the client that connects to it.
/// There was a fourth, engine, carrying a tab per storage engine and a
/// control that could move a GLPI table between them. It is gone: GLPI wraps
/// each inventory import in one transaction (Inventory.php:328), so a GLPI
/// table on a non-transactional engine loses a rollback it never reports
/// losing - which leaves the only engines the server would accept as the
/// ones GLPI cannot afford. A page whose every answer was "do not do this"
/// was not worth the room.
#[component]
pub(super) fn Maria(sub: String) -> Element {
    // general first, so it is what a bare ?tab=maria lands on - orientation,
    // then detail. The strip itself is drawn by the page, in SubTabs, so it
    // can share the page tabs' line.
    let at = nav::MARIA_SUBS
        .iter()
        .position(|(n, _)| *n == sub)
        .unwrap_or(0);

    rsx! {

        if at == 3 {
            Heidi {}
        } else if at == 2 {
            Databases {}
        } else if at == 1 {
            MariaStorage {}
        } else {
            MariaGeneral {}
        }
    }
}
