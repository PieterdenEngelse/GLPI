//! The groups this account can read.
//!
//! Read from v2.3 `Administration/Group`, which exposes the schema at
//! `src/Glpi/Api/HL/Controller/AdministrationController.php:296` with a
//! collection route at `:1218`. So this needs neither v1 nor SQL, and the
//! rows arrive already filtered by the account's profile and entity scope.
//!
//! WHY THE FIELD LIST STOPS WHERE IT DOES. v2.3 publishes `id`, `name`,
//! `comment`, `completename` and a `parent` object, and nothing else - not
//! the eight `is_*` purpose flags that decide what a group is FOR, and not
//! the membership counts. Those are columns on `glpi_groups` and rows in
//! `glpi_groups_items`, reachable only by SQL, and nothing here needs them
//! yet: the tile counts groups and the explanation describes them. Adding a
//! purpose breakdown later means a direct read and the care that comes with
//! it, not a wider API call, because the API does not carry it at any
//! version.
//!
//! `completename` is the tree path. Groups are a `CommonTreeDropdown` in
//! GLPI, so a group can hold child groups and the bare name stops
//! identifying one as soon as two branches each hold a "Support".
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub id: i64,
    pub name: Option<String>,

    /// GLPI's full path, e.g. "IT > Support". Preferred over `name` for
    /// display for the same reason entities prefer it: once groups nest, the
    /// bare name identifies nothing.
    pub completename: Option<String>,

    /// Free text on the group in GLPI. Carried because it is usually where
    /// an estate records what the group is actually for, which is the one
    /// thing the eight purpose flags do not say.
    pub comment: Option<String>,
}
