//! The Trigger maker's side in this app: the swcat plugin's trigger rows.
//!
//! A trigger is a row in `glpi_plugin_swcat_triggers` - "when <field> of a
//! <itemtype> <changes / becomes x / ...>, do <action>". The swcat plugin
//! (`glpi-plugins/swcat/inc/triggers.php`) runs it inside GLPI, from GLPI's own
//! item hooks; this module only reads and writes the plugin's own two tables
//! (CLAUDE.md: `glpi_plugin_*` is fair game, GLPI's own tables never are).
//! Writes: `GLPI_INV_TRIGGER_WRITES`. The test, which makes and purges an item
//! in GLPI through GLPI's own classes: `GLPI_INV_TRIGGER_TESTS`.
//!
//! The tables are the plugin's: it creates them on the first GLPI request
//! after its code lands. This module never does; a missing table is
//! `plugin_ready: false`, and a write refuses.
//!
//! Nothing here depends on the OS: database rows and one HTTP request to
//! GLPI. Itemtypes and fields come from GLPI's database structure
//! (information_schema), which a read-only account can see.
use anyhow::{bail, Context, Result};
use mysql_async::prelude::*;
use serde::{Deserialize, Serialize};

use super::refused::Db;
use super::swcat_settings::TABLE as SETTINGS;

pub const TRIGGERS: &str = "glpi_plugin_swcat_triggers";
pub const LOG: &str = "glpi_plugin_swcat_trigger_log";

/// GLPI itemtypes the Trigger maker offers, by GLPI's own menu: menu,
/// itemtype, table (CommonDBTM::getTable(), i.e. getTableForItemType()).
/// Only those whose table exists on this install are shown.
pub const ITEMTYPES: &[(&str, &str, &str)] = &[
    ("Assets", "Computer", "glpi_computers"),
    ("Assets", "Monitor", "glpi_monitors"),
    ("Assets", "Software", "glpi_softwares"),
    ("Assets", "NetworkEquipment", "glpi_networkequipments"),
    ("Assets", "Peripheral", "glpi_peripherals"),
    ("Assets", "Printer", "glpi_printers"),
    ("Assets", "Phone", "glpi_phones"),
    ("Assets", "Rack", "glpi_racks"),
    ("Assets", "Enclosure", "glpi_enclosures"),
    ("Assets", "PDU", "glpi_pdus"),
    ("Assets", "Cable", "glpi_cables"),
    ("Assistance", "Ticket", "glpi_tickets"),
    ("Assistance", "Problem", "glpi_problems"),
    ("Assistance", "Change", "glpi_changes"),
    ("Management", "Contract", "glpi_contracts"),
    ("Management", "Supplier", "glpi_suppliers"),
    ("Management", "Contact", "glpi_contacts"),
    ("Management", "Budget", "glpi_budgets"),
    ("Management", "Document", "glpi_documents"),
    ("Management", "SoftwareLicense", "glpi_softwarelicenses"),
    ("Management", "Line", "glpi_lines"),
    ("Management", "Certificate", "glpi_certificates"),
    ("Management", "Datacenter", "glpi_datacenters"),
    ("Management", "Cluster", "glpi_clusters"),
    ("Management", "Domain", "glpi_domains"),
    ("Management", "Appliance", "glpi_appliances"),
    ("Management", "Database", "glpi_databases"),
    ("Tools", "Project", "glpi_projects"),
    ("Tools", "ProjectTask", "glpi_projecttasks"),
    ("Tools", "Reminder", "glpi_reminders"),
    ("Tools", "KnowbaseItem", "glpi_knowbaseitems"),
    ("Administration", "User", "glpi_users"),
    ("Administration", "Group", "glpi_groups"),
    ("Administration", "Entity", "glpi_entities"),
    ("Setup", "Location", "glpi_locations"),
    ("Setup", "State", "glpi_states"),
];

/// What can happen. Mirrors swcat_trigger_matches() and the hooks.
pub const EVENTS: &[&str] = &["update", "add", "purge"];
pub const OPS: &[&str] = &[
    "changes",
    "equals",
    "not_equals",
    "in",
    "contains",
    "is_empty",
    "is_not_empty",
];
/// What the plugin can do. Mirrors swcat_trigger_act().
pub const ACTIONS: &[&str] = &["log", "set_field", "followup", "webhook"];

#[derive(Debug, Clone, Serialize)]
pub struct Catalog {
    /// Both plugin tables exist: the plugin code is installed.
    pub plugin_ready: bool,
    pub itemtypes: Vec<ItemtypeInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemtypeInfo {
    pub menu: String,
    pub itemtype: String,
    pub table: String,
    pub fields: Vec<FieldInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FieldInfo {
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Trigger {
    pub id: Option<i64>,
    pub name: String,
    pub itemtype: String,
    pub field: String,
    pub on_event: String,
    pub condition_op: String,
    pub condition_value: Option<String>,
    pub action_type: String,
    /// JSON object, e.g. {"message": "..."} or {"url": "https://..."}.
    pub action_args: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogRow {
    pub id: i64,
    pub triggers_id: i64,
    pub itemtype: String,
    pub items_id: i64,
    pub field: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub action_type: String,
    pub ok: bool,
    pub message: Option<String>,
    pub date: Option<String>,
}

/// Is the trigger one the plugin can run? Err says what is wrong.
pub fn validate(t: &Trigger, catalog: &Catalog) -> Result<()> {
    let Some(it) = catalog.itemtypes.iter().find(|i| i.itemtype == t.itemtype) else {
        bail!(
            "\"{}\" is not an itemtype the Trigger maker offers here",
            t.itemtype
        );
    };
    if !EVENTS.contains(&t.on_event.as_str()) {
        bail!("unknown event \"{}\"", t.on_event);
    }
    if t.on_event == "update" && t.field.is_empty() {
        bail!("a change needs the field it watches");
    }
    if !t.field.is_empty() && !it.fields.iter().any(|f| f.name == t.field) {
        bail!("{} has no field \"{}\"", t.itemtype, t.field);
    }
    if !OPS.contains(&t.condition_op.as_str()) {
        bail!("unknown condition \"{}\"", t.condition_op);
    }
    if !ACTIONS.contains(&t.action_type.as_str()) {
        bail!("unknown action \"{}\"", t.action_type);
    }
    let args: serde_json::Value = match t.action_args.as_deref().filter(|a| !a.trim().is_empty()) {
        Some(a) => serde_json::from_str(a).context("the action's arguments are not JSON")?,
        None => serde_json::json!({}),
    };
    match t.action_type.as_str() {
        "set_field" => {
            let f = args["field"].as_str().unwrap_or("");
            if !it.fields.iter().any(|x| x.name == f) {
                bail!("set_field: {} has no field \"{f}\"", t.itemtype);
            }
        }
        "followup" if !["Ticket", "Change", "Problem"].contains(&t.itemtype.as_str()) => {
            bail!("followup: only tickets, changes and problems have follow-ups");
        }
        "webhook" => {
            let u = args["url"].as_str().unwrap_or("");
            if !(u.starts_with("http://") || u.starts_with("https://")) {
                bail!("webhook: an http(s) URL is needed");
            }
        }
        _ => {}
    }
    Ok(())
}

impl Db {
    async fn plugin_tables_exist(&self) -> Result<bool> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        let n: Option<i64> = conn
            .exec_first(
                "SELECT COUNT(*) FROM information_schema.TABLES \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME IN (?, ?)",
                (TRIGGERS, LOG),
            )
            .await
            .context("checking for the swcat trigger tables")?;
        Ok(n == Some(2))
    }

    /// The itemtypes on offer with their fields, as GLPI's tables hold them.
    pub async fn trigger_catalog(&self) -> Result<Catalog> {
        let plugin_ready = self.plugin_tables_exist().await?;
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        let tables: Vec<String> = ITEMTYPES.iter().map(|(_, _, t)| format!("'{t}'")).collect();
        let rows: Vec<(String, String, String)> = conn
            .query(format!(
                "SELECT TABLE_NAME, COLUMN_NAME, DATA_TYPE FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME IN ({}) ORDER BY TABLE_NAME, ORDINAL_POSITION",
                tables.join(",")
            ))
            .await
            .context("reading GLPI's item tables")?;
        let itemtypes = ITEMTYPES
            .iter()
            .filter_map(|(menu, itemtype, table)| {
                let fields: Vec<FieldInfo> = rows
                    .iter()
                    .filter(|(t, _, _)| t == table)
                    .map(|(_, c, k)| FieldInfo {
                        name: c.clone(),
                        kind: k.clone(),
                    })
                    .collect();
                (!fields.is_empty()).then(|| ItemtypeInfo {
                    menu: menu.to_string(),
                    itemtype: itemtype.to_string(),
                    table: table.to_string(),
                    fields,
                })
            })
            .collect();
        Ok(Catalog {
            plugin_ready,
            itemtypes,
        })
    }

    pub async fn triggers(&self) -> Result<Vec<Trigger>> {
        if !self.plugin_tables_exist().await? {
            return Ok(Vec::new());
        }
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        let rows: Vec<mysql_async::Row> = conn
            .query(format!(
                "SELECT id, name, itemtype, field, on_event, condition_op, condition_value, \
                 action_type, action_args, is_active FROM {TRIGGERS} ORDER BY id"
            ))
            .await
            .context("reading the triggers")?;
        Ok(rows
            .into_iter()
            .map(|mut r| Trigger {
                id: r.take("id"),
                name: r.take("name").unwrap_or_default(),
                itemtype: r.take("itemtype").unwrap_or_default(),
                field: r.take("field").unwrap_or_default(),
                on_event: r.take("on_event").unwrap_or_default(),
                condition_op: r.take("condition_op").unwrap_or_default(),
                condition_value: r.take::<Option<String>, _>("condition_value").flatten(),
                action_type: r.take("action_type").unwrap_or_default(),
                action_args: r.take::<Option<String>, _>("action_args").flatten(),
                is_active: r.take::<i64, _>("is_active").unwrap_or(0) == 1,
            })
            .collect())
    }

    fn refuse_missing() -> anyhow::Error {
        anyhow::anyhow!(
            "{TRIGGERS} does not exist yet. The swcat plugin creates it on the first GLPI \
             page load after its new code is installed: install it, open any GLPI page, \
             and try again."
        )
    }

    /// A new trigger, switched off unless `t.is_active`. Returns its id.
    pub async fn create_trigger(&self, t: &Trigger) -> Result<i64> {
        if !self.plugin_tables_exist().await? {
            return Err(Self::refuse_missing());
        }
        validate(t, &self.trigger_catalog().await?)?;
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        conn.exec_drop(
            format!(
                "INSERT INTO {TRIGGERS} (name, itemtype, field, on_event, condition_op, condition_value, \
                 action_type, action_args, is_active, date_creation, date_mod) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, NOW(), NOW())"
            ),
            (
                &t.name,
                &t.itemtype,
                &t.field,
                &t.on_event,
                &t.condition_op,
                &t.condition_value,
                &t.action_type,
                &t.action_args,
                i64::from(t.is_active),
            ),
        )
        .await
        .context("saving the trigger")?;
        Ok(conn.last_insert_id().unwrap_or(0) as i64)
    }

    pub async fn set_trigger_active(&self, id: i64, active: bool) -> Result<()> {
        if !self.plugin_tables_exist().await? {
            return Err(Self::refuse_missing());
        }
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        conn.exec_drop(
            format!("UPDATE {TRIGGERS} SET is_active = ?, date_mod = NOW() WHERE id = ?"),
            (i64::from(active), id),
        )
        .await
        .context("switching the trigger")?;
        Ok(())
    }

    /// The trigger and its log.
    pub async fn delete_trigger(&self, id: i64) -> Result<()> {
        if !self.plugin_tables_exist().await? {
            return Err(Self::refuse_missing());
        }
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        conn.exec_drop(format!("DELETE FROM {LOG} WHERE triggers_id = ?"), (id,))
            .await
            .context("deleting the trigger's log")?;
        conn.exec_drop(format!("DELETE FROM {TRIGGERS} WHERE id = ?"), (id,))
            .await
            .context("deleting the trigger")?;
        Ok(())
    }

    /// The newest runs, newest first.
    pub async fn trigger_log(&self, limit: u32) -> Result<Vec<LogRow>> {
        if !self.plugin_tables_exist().await? {
            return Ok(Vec::new());
        }
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        let rows: Vec<mysql_async::Row> = conn
            .exec(
                format!(
                    "SELECT id, triggers_id, itemtype, items_id, field, old_value, new_value, action_type, ok, \
                     message, DATE_FORMAT(date, '%Y-%m-%d %H:%i:%s') AS date FROM {LOG} ORDER BY id DESC LIMIT ?"
                ),
                (limit.min(500),),
            )
            .await
            .context("reading the trigger log")?;
        Ok(rows
            .into_iter()
            .map(|mut r| LogRow {
                id: r.take("id").unwrap_or(0),
                triggers_id: r.take("triggers_id").unwrap_or(0),
                itemtype: r.take("itemtype").unwrap_or_default(),
                items_id: r.take("items_id").unwrap_or(0),
                field: r.take("field").unwrap_or_default(),
                old_value: r.take::<Option<String>, _>("old_value").flatten(),
                new_value: r.take::<Option<String>, _>("new_value").flatten(),
                action_type: r.take("action_type").unwrap_or_default(),
                ok: r.take::<i64, _>("ok").unwrap_or(0) == 1,
                message: r.take::<Option<String>, _>("message").flatten(),
                date: r.take::<Option<String>, _>("date").flatten(),
            })
            .collect())
    }

    /// Removes an unused test token (the page could not be reached).
    pub async fn clear_trigger_test_token(&self) -> Result<()> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        conn.exec_drop(
            format!("DELETE FROM {SETTINGS} WHERE name IN ('trigger_test_token', 'trigger_test_token_until')"),
            (),
        )
        .await
        .context("removing the test token")?;
        Ok(())
    }

    /// A one-time token for the plugin's test page, valid for a minute, in
    /// the plugin's own settings table. The page deletes it on first use.
    pub async fn trigger_test_token(&self) -> Result<String> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;
        let exists: Option<i64> = conn
            .exec_first(
                "SELECT 1 FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?",
                (SETTINGS,),
            )
            .await
            .context("checking for the swcat settings table")?;
        if exists.is_none() {
            bail!("{SETTINGS} does not exist yet: the swcat plugin is not installed.");
        }
        // No new crate (it would move the vendor hash): std's RandomState is
        // seeded from the OS's randomness. Enough for a token that is used
        // once and dies within a minute.
        let token: String = (0..4)
            .map(|i| {
                use std::hash::{BuildHasher, Hasher};
                let mut h = std::collections::hash_map::RandomState::new().build_hasher();
                h.write_u64(i);
                h.write_u128(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0),
                );
                format!("{:016x}", h.finish())
            })
            .collect();
        let until = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() + 60)
            .unwrap_or(0)
            .to_string();
        let sql = format!(
            "INSERT INTO {SETTINGS} (name, value, date_mod) VALUES (?, ?, NOW()) \
             ON DUPLICATE KEY UPDATE value = VALUES(value), date_mod = NOW()"
        );
        conn.exec_drop(&sql, ("trigger_test_token", &token))
            .await
            .context("writing the test token")?;
        conn.exec_drop(&sql, ("trigger_test_token_until", &until))
            .await
            .context("writing the test token")?;
        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog {
            plugin_ready: true,
            itemtypes: vec![ItemtypeInfo {
                menu: "Assets".into(),
                itemtype: "Computer".into(),
                table: "glpi_computers".into(),
                fields: ["name", "states_id", "comment"]
                    .iter()
                    .map(|n| FieldInfo {
                        name: n.to_string(),
                        kind: "varchar".into(),
                    })
                    .collect(),
            }],
        }
    }

    fn t() -> Trigger {
        Trigger {
            id: None,
            name: "x".into(),
            itemtype: "Computer".into(),
            field: "states_id".into(),
            on_event: "update".into(),
            condition_op: "changes".into(),
            condition_value: None,
            action_type: "log".into(),
            action_args: None,
            is_active: false,
        }
    }

    #[test]
    fn validate_accepts_and_refuses() {
        let c = catalog();
        assert!(validate(&t(), &c).is_ok());
        assert!(validate(
            &Trigger {
                itemtype: "Nope".into(),
                ..t()
            },
            &c
        )
        .is_err());
        assert!(validate(
            &Trigger {
                field: "nope".into(),
                ..t()
            },
            &c
        )
        .is_err());
        assert!(
            validate(
                &Trigger {
                    field: String::new(),
                    ..t()
                },
                &c
            )
            .is_err(),
            "an update needs a field"
        );
        assert!(validate(
            &Trigger {
                condition_op: "drop".into(),
                ..t()
            },
            &c
        )
        .is_err());
        assert!(
            validate(
                &Trigger {
                    action_type: "followup".into(),
                    ..t()
                },
                &c
            )
            .is_err(),
            "computers have no follow-ups"
        );
        let set = Trigger {
            action_type: "set_field".into(),
            action_args: Some(r#"{"field":"comment","value":"x"}"#.into()),
            ..t()
        };
        assert!(validate(&set, &c).is_ok());
        let bad_hook = Trigger {
            action_type: "webhook".into(),
            action_args: Some(r#"{"url":"ftp://x"}"#.into()),
            ..t()
        };
        assert!(validate(&bad_hook, &c).is_err());
        assert!(validate(
            &Trigger {
                action_args: Some("not json".into()),
                ..t()
            },
            &c
        )
        .is_err());
    }
}
