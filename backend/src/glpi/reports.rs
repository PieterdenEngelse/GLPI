//! Report definitions, read and written in GLPI's `glpi_plugin_swcat_reports`.
//!
//! A GLPI report is normally a PHP file. The `swcat` plugin turns it into a
//! row instead: one parameterised renderer serves every definition, and the
//! plugin rebuilds its Tools > Reports menu from this table on every request.
//! So a row written here becomes a report in GLPI immediately - no plugin
//! file, and on this host no `nixos-rebuild`, because nothing new has to land
//! in /nix/store.
//!
//! **Why writing here is allowed.** `CLAUDE.md` used to say this app reads and
//! must keep reading; that blanket rule was lifted on 2026-11-26, and the
//! distinction that replaced it is the one this module sits on. The hazard was
//! never "the `glpi` schema" - it was writing into tables GLPI *manages*, where
//! an UPDATE skips the history, entity scoping and derived state GLPI
//! maintains for its own data. A plugin's own `glpi_plugin_*` table has none of
//! those: GLPI neither logs it nor derives anything from it, so there is
//! nothing behind this app's back to corrupt. Writes into GLPI's own tables
//! still go through the API or GLPI's code, never a query.
//!
//! Gated on `GLPI_INV_REPORT_WRITES` regardless, like every other write path
//! here, and for the reason `config.rs` records: one flag per capability,
//! because reusing one silently widened a write's scope once before.
use anyhow::{Context, Result};
use mysql_async::prelude::*;
use serde::{Deserialize, Serialize};

use super::refused::Db;

/// One row of the definitions table, as it comes back from MariaDB.
///
/// A named alias because clippy rejects the seven-field tuple written inline,
/// and the column order is already spelled out in the SELECT that fills it:
/// id, name, itemtypes, group_by, rollup, relations, is_active.
type ReportRow = (
    i64,
    String,
    Option<String>,
    String,
    i8,
    Option<String>,
    Option<String>,
    i8,
);

/// A definition's filters: column name to required value, applied by the
/// plugin to every item table that has that column (`swcat_count_by`). A
/// table without the column is not filtered on it - the plugin skips it
/// rather than failing, which is why the builder says so beside the field.
pub type Filters = std::collections::BTreeMap<String, String>;

/// More than this many conditions is not a report any more, it is a query.
const MAX_FILTERS: usize = 10;

/// Guards against a definition set growing until `plugin_init_swcat()` - which
/// reads this table on EVERY GLPI request - stops being a cheap lookup.
const MAX_DEFINITIONS: usize = 200;

/// One saved report.
#[derive(Debug, Clone, Serialize)]
pub struct ReportDef {
    pub id: i64,
    pub name: String,
    /// CI classes to include. `None` means every type the field exists on.
    pub itemtypes: Option<Vec<String>>,
    /// The dropdown foreign key to group by, e.g. `locations_id`.
    pub group_by: String,
    /// Aggregate a tree to its root. Ignored by the renderer, with a notice,
    /// when the field is not a tree.
    pub rollup: bool,
    /// Owner types to additionally count through their link tables - Contract,
    /// Certificate, SoftwareLicense. These carry no grouped field of their
    /// own, so each is counted under the value of the items it links to. The
    /// renderer puts them in a second table and does not make them clickable,
    /// because GLPI's search cannot express that join in one hop.
    pub relations: Option<Vec<String>>,
    /// `None` when the definition has no filters.
    pub filters: Option<Filters>,
    pub is_active: bool,
}

/// What the builder submits. No `id`: an update takes it from the path.
#[derive(Debug, Clone, Deserialize)]
pub struct NewReport {
    pub name: String,
    #[serde(default)]
    pub itemtypes: Option<Vec<String>>,
    pub group_by: String,
    #[serde(default)]
    pub rollup: bool,
    #[serde(default)]
    pub relations: Option<Vec<String>>,
    #[serde(default)]
    pub filters: Option<Filters>,
}

/// Why a definition was refused, in words the UI can show as-is.
#[derive(Debug)]
pub enum Invalid {
    EmptyName,
    BadGroupBy,
    BadFilter,
    TooMany,
}

impl Invalid {
    pub fn message(&self) -> String {
        match self {
            Self::EmptyName => "A report needs a name: it is what appears in GLPI's \
                                Tools > Reports menu."
                .into(),
            Self::BadGroupBy => "The group-by field must look like a GLPI foreign key - \
                                 lowercase, ending in `_id`, for example `locations_id` \
                                 or `states_id`."
                .into(),
            Self::BadFilter => format!(
                "Each filter needs a column name - lowercase letters, digits and \
                 underscores, such as `states_id` or `is_dynamic` - and a value. At most \
                 {MAX_FILTERS} filters."
            ),
            Self::TooMany => format!(
                "There are already {MAX_DEFINITIONS} definitions. The plugin reads this \
                 table on every GLPI page load, so the list is capped deliberately."
            ),
        }
    }
}

/// Shape check only.
///
/// Deliberately NOT a check that the field exists: the plugin resolves
/// `group_by` at render time and already reports an unknown field clearly, and
/// duplicating that here would be a second copy of GLPI's own table-name rules
/// that could disagree with the first. This rejects what cannot be a foreign
/// key at all, which is enough to keep nonsense out of the table.
fn valid_group_by(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.ends_with("_id")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A filter column must be a plain identifier: the plugin interpolates it
/// into `$table.$column`, so anything else is refused here rather than
/// trusted to the plugin's own `fieldExists` check.
fn valid_filter_column(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn valid_filters(f: &Option<Filters>) -> bool {
    match f {
        None => true,
        Some(m) => {
            m.len() <= MAX_FILTERS
                && m.iter()
                    .all(|(k, v)| valid_filter_column(k) && !v.trim().is_empty() && v.len() <= 255)
        }
    }
}

/// The checks create and update share, so an edit cannot save what a new
/// definition would have been refused.
fn validate(def: &NewReport) -> Result<(), Invalid> {
    if def.name.trim().is_empty() {
        return Err(Invalid::EmptyName);
    }
    if !valid_group_by(&def.group_by) {
        return Err(Invalid::BadGroupBy);
    }
    if !valid_filters(&def.filters) {
        return Err(Invalid::BadFilter);
    }
    Ok(())
}

/// The JSON columns, encoded once for both INSERT and UPDATE. An empty list
/// or map is stored as NULL, which the renderer reads as "no restriction".
fn encode(def: &NewReport) -> Result<(Option<String>, Option<String>, Option<String>)> {
    let itemtypes = def
        .itemtypes
        .as_ref()
        .filter(|v| !v.is_empty())
        .map(serde_json::to_string)
        .transpose()
        .context("encoding itemtypes")?;
    let relations = def
        .relations
        .as_ref()
        .filter(|v| !v.is_empty())
        .map(serde_json::to_string)
        .transpose()
        .context("encoding relations")?;
    let filters = def
        .filters
        .as_ref()
        .filter(|m| !m.is_empty())
        .map(serde_json::to_string)
        .transpose()
        .context("encoding filters")?;
    Ok((itemtypes, relations, filters))
}

impl Db {
    /// Every definition, newest last, for the builder's list.
    pub async fn report_defs(&self) -> Result<Vec<ReportDef>> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;

        // Absent until the swcat plugin has been installed. An empty list is
        // the honest answer then - the builder says so rather than erroring,
        // because "no reports yet" and "plugin not installed" look the same
        // to someone who has not opened GLPI.
        let exists: Option<String> = conn
            .query_first("SHOW TABLES LIKE 'glpi_plugin_swcat_reports'")
            .await
            .context("looking for glpi_plugin_swcat_reports")?;
        if exists.is_none() {
            return Ok(Vec::new());
        }

        let rows: Vec<ReportRow> = conn
            .query(
                "SELECT id, name, itemtypes, group_by, rollup, relations, filters, is_active \
                 FROM glpi_plugin_swcat_reports \
                 ORDER BY name",
            )
            .await
            .context("reading report definitions")?;

        Ok(rows
            .into_iter()
            .map(
                |(id, name, itemtypes, group_by, rollup, relations, filters, is_active)| {
                    ReportDef {
                        id,
                        // Invalid JSON is treated as "no restriction", matching the
                        // renderer. A definition is not worth hiding over a field
                        // the report itself would shrug at.
                        itemtypes: itemtypes
                            .as_deref()
                            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
                            .filter(|v| !v.is_empty()),
                        name,
                        group_by,
                        rollup: rollup != 0,
                        relations: relations
                            .as_deref()
                            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
                            .filter(|v| !v.is_empty()),
                        filters: filters
                            .as_deref()
                            .and_then(|s| serde_json::from_str::<Filters>(s).ok())
                            .filter(|m| !m.is_empty()),
                        is_active: is_active != 0,
                    }
                },
            )
            .collect())
    }

    /// Save a new definition. Returns its id.
    pub async fn create_report_def(&self, def: &NewReport) -> Result<Result<i64, Invalid>> {
        if let Err(invalid) = validate(def) {
            return Ok(Err(invalid));
        }

        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;

        let count: Option<i64> = conn
            .query_first("SELECT COUNT(*) FROM glpi_plugin_swcat_reports")
            .await
            .context("counting report definitions")?;
        if count.unwrap_or(0) as usize >= MAX_DEFINITIONS {
            return Ok(Err(Invalid::TooMany));
        }

        // Bound parameters, not formatting: `name` is free text straight from
        // the builder. The ids elsewhere in this crate are formatted because
        // they are i64 from GLPI's own API; this is not that.
        let (itemtypes, relations, filters) = encode(def)?;

        conn.exec_drop(
            "INSERT INTO glpi_plugin_swcat_reports \
                 (name, itemtypes, group_by, rollup, relations, filters, is_active, \
                  date_creation, date_mod) \
             VALUES (:name, :itemtypes, :group_by, :rollup, :relations, :filters, 1, \
                     NOW(), NOW())",
            params! {
                "name" => def.name.trim(),
                "itemtypes" => itemtypes,
                "group_by" => &def.group_by,
                "rollup" => i8::from(def.rollup),
                "relations" => relations,
                "filters" => filters,
            },
        )
        .await
        .context("inserting report definition")?;

        let id = conn.last_insert_id().unwrap_or_default() as i64;
        Ok(Ok(id))
    }

    /// Replace one definition in place. `Ok(false)` when no such row.
    ///
    /// Keeps the id, so the GLPI menu entry and any link to
    /// `report/builder.php?id=N` keep working - the reason this exists when
    /// delete-then-create already reaches the same content. Gated by the same
    /// flag as create and delete for that reason too: it can write nothing
    /// those two together could not.
    pub async fn update_report_def(
        &self,
        id: i64,
        def: &NewReport,
    ) -> Result<Result<bool, Invalid>> {
        if let Err(invalid) = validate(def) {
            return Ok(Err(invalid));
        }

        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;

        let (itemtypes, relations, filters) = encode(def)?;

        // affected_rows() counts CHANGED rows by default, so an unchanged
        // save would read as "not found". Existence is checked separately.
        let exists: Option<i64> = conn
            .exec_first(
                "SELECT id FROM glpi_plugin_swcat_reports WHERE id = :id",
                params! { "id" => id },
            )
            .await
            .context("looking up report definition")?;
        if exists.is_none() {
            return Ok(Ok(false));
        }

        conn.exec_drop(
            "UPDATE glpi_plugin_swcat_reports SET \
                 name = :name, itemtypes = :itemtypes, group_by = :group_by, \
                 rollup = :rollup, relations = :relations, filters = :filters, \
                 date_mod = NOW() \
             WHERE id = :id",
            params! {
                "id" => id,
                "name" => def.name.trim(),
                "itemtypes" => itemtypes,
                "group_by" => &def.group_by,
                "rollup" => i8::from(def.rollup),
                "relations" => relations,
                "filters" => filters,
            },
        )
        .await
        .context("updating report definition")?;

        Ok(Ok(true))
    }

    /// Delete one definition. `false` when no such row.
    ///
    /// A real DELETE rather than clearing `is_active`: GLPI keeps no history
    /// of this table, so a soft delete would leave a row nothing displays and
    /// nothing can explain.
    pub async fn delete_report_def(&self, id: i64) -> Result<bool> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;

        conn.exec_drop(
            "DELETE FROM glpi_plugin_swcat_reports WHERE id = :id",
            params! { "id" => id },
        )
        .await
        .context("deleting report definition")?;

        Ok(conn.affected_rows() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::{valid_filters, valid_group_by, Filters};

    #[test]
    fn filters_must_be_identifiers_with_values() {
        let ok: Filters = [("states_id".into(), "3".into())].into();
        assert!(valid_filters(&Some(ok)));
        assert!(valid_filters(&None));
        for (k, v) in [
            ("states_id; DROP", "3"),
            ("Glpi_x", "1"),
            ("", "1"),
            ("states_id", " "),
            ("a.b", "1"),
        ] {
            let f: Filters = [(k.to_string(), v.to_string())].into();
            assert!(!valid_filters(&Some(f)), "{k:?}={v:?} should be refused");
        }
        let many: Filters = (0..11)
            .map(|i| (format!("c{i}"), "1".to_string()))
            .collect();
        assert!(!valid_filters(&Some(many)));
    }

    #[test]
    fn accepts_real_foreign_keys() {
        for s in [
            "locations_id",
            "states_id",
            "manufacturers_id",
            "computertypes_id",
        ] {
            assert!(valid_group_by(s), "{s} should be accepted");
        }
    }

    #[test]
    fn rejects_what_cannot_be_one() {
        // Trailing `_id` is the cheap half; the rest is what keeps a quoted
        // string or a path out of a column name.
        for s in [
            "",
            "locations",
            "Locations_id",
            "locations id",
            "locations_id; DROP TABLE x",
            "../etc/passwd_id",
        ] {
            assert!(!valid_group_by(s), "{s:?} should be rejected");
        }
    }
}
