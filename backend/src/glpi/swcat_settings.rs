//! The swcat plugin's settings, read and written in its own
//! `glpi_plugin_swcat_settings` - today the switch for the status-restore
//! hook (glpi-plugins/swcat/inc/status_restore.php).
//!
//! **Why writing here is allowed** is the reasoning in `glpi::reports`: a
//! plugin's own `glpi_plugin_*` table is not one GLPI manages - GLPI neither
//! logs it nor derives state from it. The hook it switches DOES change GLPI
//! data, through GLPI's own `Computer::update()`; this only flips the switch.
//! Gated on its own flag, GLPI_INV_SWCAT_SETTINGS_WRITES (docs/claude/writes.md).
//!
//! **This never creates the table.** The plugin does: on install, and on the
//! first GLPI request after its new code lands (plugin_swcat_ensure_settings). A missing table means the plugin code that reads it
//! is not installed yet (it ships with a NixOS rebuild), and a switch written
//! into a table this app made would sit there with nothing honouring it - the
//! page says "not installed" instead.
use anyhow::{Context, Result};
use mysql_async::prelude::*;
use serde::Serialize;

use super::refused::Db;

pub const TABLE: &str = "glpi_plugin_swcat_settings";

/// The settings this app may write. Anything else is refused: the table is
/// the plugin's, and a typo here must not become a row it never reads.
pub const RESTORE_ON_INVENTORY: &str = "restore_status_on_inventory";
pub const RESTORE_FROM_STATES: &str = "restore_from_states";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SwcatSettings {
    /// The table exists, i.e. the plugin code that reads it is installed.
    pub installed: bool,
    /// The hook is switched on (`restore_status_on_inventory = '1'`).
    pub restore_status_on_inventory: bool,
    /// Status ids that count as stale. Empty = the plugin falls back to
    /// GLPI's own stale_agents_status.
    pub restore_from_states: Vec<i64>,
}

/// "3, 5,x,0" -> [3, 5]: what the plugin itself accepts
/// (swcat_restore_from_states keeps positive integers only).
pub fn parse_states(raw: &str) -> Vec<i64> {
    raw.split(',')
        .filter_map(|p| p.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
        .collect()
}

impl Db {
    pub async fn swcat_settings(&self) -> Result<SwcatSettings> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;

        let exists: Option<i64> = conn
            .exec_first(
                "SELECT 1 FROM information_schema.TABLES \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?",
                (TABLE,),
            )
            .await
            .context("checking for the swcat settings table")?;
        if exists.is_none() {
            return Ok(SwcatSettings {
                installed: false,
                restore_status_on_inventory: false,
                restore_from_states: Vec::new(),
            });
        }

        let rows: Vec<(String, Option<String>)> = conn
            .query(format!("SELECT name, value FROM {TABLE}"))
            .await
            .context("reading swcat settings")?;
        let get = |n: &str| {
            rows.iter()
                .find(|(name, _)| name == n)
                .and_then(|(_, v)| v.clone())
        };
        Ok(SwcatSettings {
            installed: true,
            // The plugin compares with '1' exactly; so does this.
            restore_status_on_inventory: get(RESTORE_ON_INVENTORY).as_deref() == Some("1"),
            restore_from_states: get(RESTORE_FROM_STATES)
                .map(|v| parse_states(&v))
                .unwrap_or_default(),
        })
    }

    /// Writes the two settings. Refuses when the table is missing rather
    /// than creating it - see the module comment.
    pub async fn set_swcat_restore(&self, enabled: bool, from_states: &[i64]) -> Result<()> {
        if !self.swcat_settings().await?.installed {
            anyhow::bail!(
                "{TABLE} does not exist yet. The swcat plugin creates it on the first \
                 GLPI page load after its code is installed (a NixOS rebuild): open any \
                 GLPI page and try again."
            );
        }
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        let states = from_states
            .iter()
            .filter(|id| **id > 0)
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "INSERT INTO {TABLE} (name, value, date_mod) VALUES (?, ?, NOW()) \
             ON DUPLICATE KEY UPDATE value = VALUES(value), date_mod = NOW()"
        );
        conn.exec_drop(
            &sql,
            (RESTORE_ON_INVENTORY, if enabled { "1" } else { "0" }),
        )
        .await
        .context("writing restore_status_on_inventory")?;
        conn.exec_drop(&sql, (RESTORE_FROM_STATES, states))
            .await
            .context("writing restore_from_states")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::parse_states;

    #[test]
    fn states_keep_positive_integers_only() {
        assert_eq!(parse_states("3, 5,x,0,-2,"), vec![3, 5]);
        assert!(parse_states("").is_empty());
    }
}
