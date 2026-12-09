//! The rule runner's action log: one row per change a rule applied, in this
//! app's own `glpi_inv` schema.
//!
//! WHY IT EXISTS. GLPI's history records what changed and who changed it -
//! here, this app's GLPI user - but never which rule did it, from what, or
//! that an attempt failed. This table is that record, and the old value it
//! keeps is what a later "revert" would need.
//!
//! WHAT IT MAY TOUCH. `glpi_inv` only, the same line `super::sampler` draws:
//! nothing here reads or writes `glpi`. The change to GLPI itself goes
//! through the API in the apply handler; this only records it.
//!
//! WHY NO FLAG of its own. Rows are written only by an apply, which is
//! already gated by GLPI_INV_RULE_RUNNER_WRITES, and only into this app's
//! schema - the sampler's reasoning (docs/claude/writes.md). A log behind a
//! second switch would let changes happen unrecorded, which is the one
//! outcome it exists to prevent.
//!
//! THE TABLE IS MIGRATION 2 since 2026-12-09 (`glpi::migrate`). Until then
//! every read and write ran its CREATE TABLE, so even showing the log page
//! created a schema. Now the first write in a process runs the migrations
//! (`ensure_migrated`) - deliberately not tied to GLPI_INV_SAMPLER, or a rule
//! applied with the sampler off would go unrecorded - and a read creates
//! nothing: a missing table is an install where no rule has been applied.
use anyhow::{Context, Result};
use mysql_async::prelude::*;
use serde::Serialize;

use super::refused::Db;
use super::sampler::SCHEMA;

/// One change a rule made, or tried to make.
#[derive(Debug, Clone)]
pub struct NewAction<'a> {
    pub rule: &'a str,
    pub itemtype: &'a str,
    pub items_id: i64,
    pub item_name: Option<&'a str>,
    /// The field changed, by its v2.3 name (e.g. "status").
    pub field: &'a str,
    pub old_id: Option<i64>,
    pub old_value: Option<&'a str>,
    pub new_id: Option<i64>,
    pub new_value: Option<&'a str>,
    pub ok: bool,
    pub error: Option<&'a str>,
}

/// A logged action, as the page reads it.
#[derive(Debug, Clone, Serialize)]
pub struct Action {
    pub id: i64,
    /// Server local time, "YYYY-MM-DD HH:MM:SS".
    pub at: String,
    pub rule: String,
    pub itemtype: String,
    pub items_id: i64,
    pub item_name: Option<String>,
    pub field: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub ok: bool,
    pub error: Option<String>,
}

pub(super) fn create_sql() -> String {
    // old_id/new_id beside the names: the names are for reading, the ids
    // are what a revert would PATCH back. Keyed for the one read this has,
    // newest first.
    format!(
        "CREATE TABLE IF NOT EXISTS {SCHEMA}.rule_actions ( \
           id         BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
           at         TIMESTAMP(0) NOT NULL DEFAULT CURRENT_TIMESTAMP, \
           rule       VARCHAR(64)  NOT NULL, \
           itemtype   VARCHAR(64)  NOT NULL, \
           items_id   BIGINT       NOT NULL, \
           item_name  VARCHAR(255) NULL, \
           field      VARCHAR(64)  NOT NULL, \
           old_id     BIGINT       NULL, \
           old_value  VARCHAR(255) NULL, \
           new_id     BIGINT       NULL, \
           new_value  VARCHAR(255) NULL, \
           ok         TINYINT(1)   NOT NULL, \
           error      TEXT         NULL, \
           PRIMARY KEY (id), \
           KEY at (at) \
         ) ENGINE=InnoDB"
    )
}

impl Db {
    async fn rule_log_conn(&self) -> Result<mysql_async::Conn> {
        self.pool.get_conn().await.context("connecting to MariaDB")
    }

    /// Records one action. Parameterised: item names come from GLPI and are
    /// never spliced into the SQL.
    pub async fn log_rule_action(&self, a: &NewAction<'_>) -> Result<()> {
        self.ensure_migrated().await?;
        let mut conn = self.rule_log_conn().await?;
        conn.exec_drop(
            format!(
                "INSERT INTO {SCHEMA}.rule_actions \
                 (rule, itemtype, items_id, item_name, field, old_id, old_value, \
                  new_id, new_value, ok, error) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
            ),
            (
                a.rule,
                a.itemtype,
                a.items_id,
                a.item_name,
                a.field,
                a.old_id,
                a.old_value,
                a.new_id,
                a.new_value,
                a.ok,
                a.error,
            ),
        )
        .await
        .context("writing to rule_actions")
    }

    /// The most recent actions, newest first.
    pub async fn recent_rule_actions(&self, limit: u32) -> Result<Vec<Action>> {
        let mut conn = self.rule_log_conn().await?;
        type Row = (
            i64,
            String,
            String,
            String,
            i64,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
            bool,
            Option<String>,
        );
        let rows: Vec<Row> = match conn
            .exec(
                format!(
                    "SELECT id, DATE_FORMAT(at, '%Y-%m-%d %H:%i:%s'), rule, itemtype, \
                            items_id, item_name, field, old_value, new_value, ok, error \
                     FROM {SCHEMA}.rule_actions ORDER BY id DESC LIMIT ?"
                ),
                (limit,),
            )
            .await
        {
            Ok(r) => r,
            // ER_NO_SUCH_TABLE: never migrated, so no rule was ever applied
            // here. That IS an empty log - unlike an unreachable server,
            // which still fails below.
            Err(mysql_async::Error::Server(e)) if e.code == 1146 => Vec::new(),
            Err(e) => return Err(e).context("reading rule_actions"),
        };
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    at,
                    rule,
                    itemtype,
                    items_id,
                    item_name,
                    field,
                    old_value,
                    new_value,
                    ok,
                    error,
                )| {
                    Action {
                        id,
                        at,
                        rule,
                        itemtype,
                        items_id,
                        item_name,
                        field,
                        old_value,
                        new_value,
                        ok,
                        error,
                    }
                },
            )
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sampler's rule, held here too: nothing in this module may name
    /// GLPI's schema.
    #[test]
    fn the_table_lives_in_this_apps_schema_only() {
        let sql = create_sql();
        assert!(sql.contains("glpi_inv.rule_actions"));
        assert!(!sql.contains(" glpi."));
    }
}
