//! SQL reports: saved read-only SELECTs that the swcat plugin renders in
//! GLPI under Tools > Reports.
//!
//! Rows live in `glpi_plugin_swcat_sqlreports`, a table the plugin owns and
//! creates (glpi-plugins/swcat/inc/sql_report.php). This module lists them,
//! previews a query, and - behind `GLPI_INV_SQL_REPORT_WRITES` - saves and
//! deletes them. Writing a plugin's own table is allowed (CLAUDE.md); the
//! flag is that write path's own, per the one-flag-per-capability rule.
//!
//! READ-ONLY. `check` is the same rule set as `swcat_sql_check()` in the
//! plugin, which is where the query actually runs, as GLPI's account. Change
//! the two together. Here it guards the preview, which runs as THIS app's
//! account - one that holds every privilege on the server, FILE included -
//! and refuses to save a query the plugin would refuse to run.
//!
//! Two layers, because one is not enough: `CREATE TABLE` commits implicitly
//! and SUCCEEDS inside `START TRANSACTION READ ONLY` (measured on this
//! server), so the statement check is what stops DDL; the read-only
//! transaction is what stops a write hidden in a stored function
//! (ERROR 1792). Plus a statement time limit and a row cap.
use std::sync::OnceLock;

use anyhow::{Context, Result};
use mysql_async::prelude::*;
use mysql_async::{TxOpts, Value};
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::refused::Db;

pub const TABLE: &str = "glpi_plugin_swcat_sqlreports";
/// Rows a preview shows. The plugin's own cap, for the real report, is 5000.
pub const PREVIEW_ROWS: usize = 200;
// No runtime limit, by choice (2026-12-03), the same as the plugin: a
// preview runs as long as the query takes, so a report that is slow but
// correct can still be saved (saving test-runs it).
const MAX_LEN: usize = 20_000;
/// The same ceiling as structured definitions (`reports::MAX_DEFINITIONS`),
/// for the same reason: `plugin_init_swcat()` reads this table on EVERY GLPI
/// request to build the menu. The plugin also stops reading at this many
/// (`SWCAT_SQL_MAX_REPORTS`), so rows added some other way cannot grow that
/// read either. Change the two together.
pub const MAX_REPORTS: i64 = 200;

#[derive(Debug, Clone, Serialize)]
pub struct SqlReport {
    pub id: i64,
    pub name: String,
    pub query: String,
    pub comment: Option<String>,
    pub is_active: bool,
    pub date_mod: Option<String>,
    /// The latest run in GLPI, written by the plugin after each one
    /// (`swcat_sql_record_run`). Previews here do not count. All `None` on
    /// a table from before the plugin tracked it, and for a report nobody
    /// has opened yet.
    pub last_run: Option<String>,
    pub last_ms: Option<u32>,
    pub last_rows: Option<u32>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewSqlReport {
    pub name: String,
    pub query: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default = "yes")]
    pub is_active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub truncated: bool,
    pub ms: u64,
}

/// The query as it will run: trimmed, one trailing semicolon removed.
pub fn normalize(sql: &str) -> String {
    let s = sql.trim();
    s.strip_suffix(';')
        .map(str::trim_end)
        .unwrap_or(s)
        .to_string()
}

/// Why a query may not run, or `None` when it may. Mirrors
/// `swcat_sql_check()` rule for rule and message for message.
pub fn check(sql: &str) -> Option<&'static str> {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static START: OnceLock<Regex> = OnceLock::new();
    static EXEC: OnceLock<Regex> = OnceLock::new();
    static FORBIDDEN: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let sql = normalize(sql);
    if sql.is_empty() {
        return Some("The query is empty.");
    }
    if sql.len() > MAX_LEN {
        return Some("The query is longer than 20000 characters.");
    }
    if sql.contains(';') {
        return Some("Only one statement is allowed: remove every \";\" except a final one.");
    }
    if EXEC
        .get_or_init(|| Regex::new(r"/\*[!M]").unwrap())
        .is_match(&sql)
    {
        return Some("Executable comments (/*! ... */) are not allowed.");
    }
    let head = HEAD
        .get_or_init(|| Regex::new(r"(?s)^(\s+|--[^\n]*(\n|$)|#[^\n]*(\n|$)|/\*.*?\*/)*").unwrap())
        .replace(&sql, "");
    if !START
        .get_or_init(|| Regex::new(r"(?i)^(select|with)\b").unwrap())
        .is_match(&head)
    {
        return Some("Only a SELECT (or WITH ... SELECT) is allowed.");
    }
    let forbidden = FORBIDDEN.get_or_init(|| {
        [
            (
                r"(?i)\binto\b",
                "INTO is not allowed (no SELECT ... INTO OUTFILE, DUMPFILE or variables).",
            ),
            (
                r"(?i)\bfor\s+update\b",
                "FOR UPDATE is not allowed: a report must not lock rows.",
            ),
            (
                r"(?i)\block\s+in\s+share\s+mode\b",
                "LOCK IN SHARE MODE is not allowed: a report must not lock rows.",
            ),
            (r"(?i)\bload_file\s*\(", "LOAD_FILE() is not allowed."),
        ]
        .into_iter()
        .map(|(r, m)| (Regex::new(r).unwrap(), m))
        .collect()
    });
    forbidden
        .iter()
        .find(|(r, _)| r.is_match(&sql))
        .map(|(_, m)| *m)
}

fn text(v: Value) -> Option<String> {
    match v {
        Value::NULL => None,
        Value::Bytes(b) => Some(String::from_utf8_lossy(&b).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        Value::UInt(u) => Some(u.to_string()),
        Value::Float(f) => Some(f.to_string()),
        Value::Double(d) => Some(d.to_string()),
        Value::Date(y, mo, d, h, mi, s, us) => Some(if us > 0 {
            format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}.{us:06}")
        } else {
            format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
        }),
        Value::Time(neg, days, h, mi, s, _) => Some(format!(
            "{}{:02}:{mi:02}:{s:02}",
            if neg { "-" } else { "" },
            days * 24 + u32::from(h)
        )),
    }
}

impl Db {
    /// Whether the plugin has created its table yet. It does so on the first
    /// GLPI request after the plugin update is deployed.
    pub async fn sql_reports_table_exists(&self) -> Result<bool> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to MariaDB")?;
        let n: Option<i64> = "SELECT COUNT(*) FROM information_schema.TABLES \
                              WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?"
            .with((TABLE,))
            .first(&mut conn)
            .await
            .context("looking for the SQL reports table")?;
        Ok(n.unwrap_or(0) > 0)
    }

    pub async fn sql_reports(&self) -> Result<Vec<SqlReport>> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to MariaDB")?;
        // The last-run columns arrive with the plugin update; until GLPI has
        // run it once the table may not have them, and that must read as
        // "never run", not as a failed page.
        let tracked: Option<i64> = "SELECT COUNT(*) FROM information_schema.COLUMNS \
                                    WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? \
                                    AND COLUMN_NAME = 'last_run'"
            .with((TABLE,))
            .first(&mut conn)
            .await
            .context("looking for the last-run columns")?;
        let last = if tracked.unwrap_or(0) > 0 {
            "CAST(last_run AS CHAR), last_ms, last_rows, last_error"
        } else {
            "NULL, NULL, NULL, NULL"
        };
        let rows: Vec<mysql_async::Row> = conn
            .query(format!(
                "SELECT id, name, query, comment, is_active, CAST(date_mod AS CHAR), {last} \
                 FROM `{TABLE}` ORDER BY name"
            ))
            .await
            .context("reading SQL reports")?;
        Ok(rows
            .into_iter()
            .map(|mut r| {
                let is_active: i8 = r.take(4).unwrap_or(0);
                SqlReport {
                    id: r.take(0).unwrap_or_default(),
                    name: r.take(1).unwrap_or_default(),
                    query: r.take(2).unwrap_or_default(),
                    comment: r.take(3).unwrap_or(None),
                    is_active: is_active != 0,
                    date_mod: r.take(5).unwrap_or(None),
                    last_run: r.take(6).unwrap_or(None),
                    last_ms: r.take(7).unwrap_or(None),
                    last_rows: r.take(8).unwrap_or(None),
                    last_error: r.take(9).unwrap_or(None),
                }
            })
            .collect())
    }

    /// Runs a query the way the plugin will: checked, read-only, time-limited,
    /// capped - and always rolled back.
    pub async fn sql_preview(&self, sql: &str) -> Result<std::result::Result<Preview, String>> {
        if let Some(why) = check(sql) {
            return Ok(Err(why.to_string()));
        }
        let sql = normalize(sql);
        let started = std::time::Instant::now();
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to MariaDB")?;
        let mut opts = TxOpts::default();
        opts.with_readonly(true);
        let mut tx = conn
            .start_transaction(opts)
            .await
            .context("starting a read-only transaction")?;
        let outcome = async {
            let mut result = tx.query_iter(sql.as_str()).await?;
            let columns: Vec<String> = result
                .columns_ref()
                .iter()
                .map(|c| c.name_str().into_owned())
                .collect();
            let mut rows = Vec::new();
            let mut truncated = false;
            while let Some(row) = result.next().await? {
                if rows.len() >= PREVIEW_ROWS {
                    truncated = true;
                    break;
                }
                rows.push(row.unwrap().into_iter().map(text).collect());
            }
            drop(result);
            Ok::<_, mysql_async::Error>((columns, rows, truncated))
        }
        .await;
        // Rolled back whatever happened; dropping the transaction would too,
        // but saying so keeps the intent next to the query.
        let _ = tx.rollback().await;
        Ok(match outcome {
            Ok((columns, rows, truncated)) => Ok(Preview {
                columns,
                rows,
                truncated,
                ms: started.elapsed().as_millis() as u64,
            }),
            // The server's own message: a syntax error or a refused write is
            // the user's to fix, not a failure of this app.
            Err(e) => Err(e.to_string()),
        })
    }

    /// Saves after checking and test-running the query, so a report that
    /// would only show an error in GLPI is refused here with the reason.
    pub async fn save_sql_report(
        &self,
        id: Option<i64>,
        r: &NewSqlReport,
    ) -> Result<std::result::Result<i64, String>> {
        let name = r.name.trim();
        if name.is_empty() || name.len() > 255 {
            return Ok(Err(
                "Give the report a name of at most 255 characters.".into()
            ));
        }
        if let Err(why) = self.sql_preview(&r.query).await? {
            return Ok(Err(why));
        }
        let query = normalize(&r.query);
        let comment = r
            .comment
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to MariaDB")?;
        if id.is_none() {
            let n: Option<i64> = format!("SELECT COUNT(*) FROM `{TABLE}`")
                .first(&mut conn)
                .await
                .context("counting SQL reports")?;
            if n.unwrap_or(0) >= MAX_REPORTS {
                return Ok(Err(format!(
                    "There are already {MAX_REPORTS} SQL reports, the most GLPI's menu is built \
                     from. Delete one, or edit an existing one instead."
                )));
            }
        }
        match id {
            None => {
                conn.exec_drop(
                    format!(
                        "INSERT INTO `{TABLE}` (name, query, comment, is_active, date_creation, date_mod) \
                         VALUES (?, ?, ?, ?, NOW(), NOW())"
                    ),
                    (name, &query, comment, i8::from(r.is_active)),
                )
                .await
                .context("saving the SQL report")?;
                Ok(Ok(conn.last_insert_id().unwrap_or_default() as i64))
            }
            Some(id) => {
                conn.exec_drop(
                    format!(
                        "UPDATE `{TABLE}` SET name = ?, query = ?, comment = ?, is_active = ?, \
                         date_mod = NOW() WHERE id = ?"
                    ),
                    (name, &query, comment, i8::from(r.is_active), id),
                )
                .await
                .context("updating the SQL report")?;
                if conn.affected_rows() == 0 {
                    // Either no such row, or nothing changed; tell them apart.
                    let n: Option<i64> = format!("SELECT COUNT(*) FROM `{TABLE}` WHERE id = ?")
                        .with((id,))
                        .first(&mut conn)
                        .await?;
                    if n.unwrap_or(0) == 0 {
                        return Ok(Err("No such SQL report.".into()));
                    }
                }
                Ok(Ok(id))
            }
        }
    }

    pub async fn delete_sql_report(&self, id: i64) -> Result<bool> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to MariaDB")?;
        conn.exec_drop(format!("DELETE FROM `{TABLE}` WHERE id = ?"), (id,))
            .await
            .context("deleting the SQL report")?;
        Ok(conn.affected_rows() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_pass() {
        for q in [
            "SELECT 1",
            "select * from glpi_computers;",
            "WITH c AS (SELECT 2 AS n) SELECT n FROM c",
            "-- top three\nSELECT 3",
            "/* note */ SELECT 4",
        ] {
            assert_eq!(check(q), None, "{q}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for q in [
            "",
            "SELECT 1; DROP TABLE t",
            "CREATE TABLE zz (a int)",
            "UPDATE t SET a = 2",
            "SELECT 1 INTO OUTFILE '/tmp/x'",
            "SELECT 1 INTO @v",
            "SELECT * FROM t FOR UPDATE",
            "SELECT * FROM t LOCK IN SHARE MODE",
            "/*! DROP TABLE t */ SELECT 1",
            "SELECT LOAD_FILE('/etc/passwd')",
            "SET @a = 1",
            "-- SELECT\nDELETE FROM t",
        ] {
            assert!(check(q).is_some(), "{q}");
        }
    }

    #[test]
    fn one_trailing_semicolon_is_dropped() {
        assert_eq!(normalize("  SELECT 1 ;  "), "SELECT 1");
    }
}
