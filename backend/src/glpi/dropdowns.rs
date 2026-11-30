//! How full GLPI's dropdowns are: which types hold entries, and how many.
//!
//! A dropdown is GLPI's name for a list of reusable values a field picks from
//! instead of free text - manufacturers, models, types, statuses, locations.
//! The figure is per TYPE, not per entry: the useful question about an estate
//! is which lists anybody has filled in, and the entries themselves are
//! GLPI's own Setup > Dropdowns screens.
//!
//! WHERE THE LIST OF TYPES COMES FROM. v2.3 `GET /Dropdowns/`, GLPI's own
//! index of what it serves: `[{itemtype, name, href}]`, built by
//! `DropdownController::index` from the hand-written `getDropdownTypes()`
//! array (`src/Glpi/Api/HL/Controller/DropdownController.php:2195` in
//! 12.0.1). It names 68 types on this install. That is NOT GLPI's own
//! Setup > Dropdowns page, which `Dropdown::getStandardDropdownItemTypes()`
//! builds from a separate list of 128 - so a type can exist in GLPI and be
//! absent here. Reading the index rather than hard-coding the 68 means a GLPI
//! upgrade that adds one shows up without a code change.
//!
//! HOW EACH TYPE IS COUNTED. One request per type with `limit=1`, reading
//! the total from `Content-Range` - see `Client::count`. Measured across all
//! 68 on 12.0.1: every answer carries the header, an empty collection
//! included (`0-0/0`), and exactly one type is refused to this account -
//! `ITILValidationTemplate`, served at `/Dropdowns/ValidationTemplate`, 403.
//! The itemtype and the route name differ, so search for both. A refusal is
//! carried as `total: None` so the
//! page can say "not readable" instead of reporting an empty list, which
//! would be the opposite finding.
//!
//! Scoped like everything else here: counted as the service account, through
//! its profile and entities, so a figure is what this account can see and not
//! what the tables hold.
use serde::{Deserialize, Serialize};

/// One row of GLPI's `/Dropdowns/` index. Field names are GLPI's own.
#[derive(Debug, Clone, Deserialize)]
pub struct IndexEntry {
    /// GLPI's class name, e.g. "Location", "NetworkPortType".
    pub itemtype: String,
    /// GLPI's translated display name, e.g. "Status of items".
    pub name: String,
    /// The collection route, relative to the API version, e.g.
    /// "/Dropdowns/Location". Measured without a version prefix.
    pub href: String,
}

/// One dropdown type and how many entries this account can see in it.
#[derive(Debug, Clone, Serialize)]
pub struct Dropdown {
    pub itemtype: String,
    pub name: String,
    pub href: String,
    /// Entries visible to this account. `None` means GLPI answered 403 for
    /// this type: the account may not read it, which says nothing about
    /// whether it is empty.
    pub total: Option<i64>,
}

/// How many counts are in flight at once.
///
/// 68 requests in series is a second or two of page load for one tile; all
/// 68 at once is 68 PHP-FPM workers' worth of load on a GLPI that serves real
/// users from the same pool. Eight is enough to make the fan-out fast without
/// being the thing that slows GLPI down.
pub const FANOUT: usize = 8;
