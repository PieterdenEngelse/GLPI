//! Versioned migrations of this app's own schema, `glpi_inv`.
//!
//! Installer plan 2.7b (`~/docs/gl-installer-plan.md`): a change to
//! `glpi_inv` is a numbered migration here, never SQL in a package script,
//! so every installer upgrades the schema the same way - by running this
//! binary.
//!
//! `glpi_inv.schema_version` holds one row per applied migration. Migration
//! 1 is the DDL `ensure_sampler` used to run on every start, written with
//! `IF NOT EXISTS`, so on an install that already has the tables it changes
//! nothing and only records version 1.
//!
//! WHAT IS NOT A MIGRATION: the sampling EVENT and `event_scheduler`. The
//! event is code - `CREATE OR REPLACE` on every sampler start, so a changed
//! counter list needs no migration - and the scheduler is a server-wide
//! setting, not this schema. Both stay in `sampler::ensure_sampler`, which is
//! why `glpi-inv-backend migrate` is safe against a server whose scheduler is
//! meant to stay off (the :3307 test copy).
//!
//! Never `glpi.`: nothing here may touch GLPI's schema (tested below).
use anyhow::{Context, Result};
use mysql_async::prelude::*;
use serde::Serialize;

use super::refused::Db;
use super::sampler::SCHEMA;

pub struct Migration {
    pub version: u32,
    pub description: &'static str,
    statements: fn() -> Vec<String>,
}

/// In order, contiguous from 1. Append only: an applied migration is never
/// edited, a fix is the next number.
pub static MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        description: "status_samples and php_samples (the sampler's tables before versioning)",
        statements: v1,
    },
    Migration {
        version: 2,
        description: "rule_actions (the rule runner's log, created on use before versioning)",
        statements: v2,
    },
];

/// The schema version this binary expects.
pub fn latest() -> u32 {
    MIGRATIONS.last().map_or(0, |m| m.version)
}

fn v1() -> Vec<String> {
    vec![
        // Narrow rather than a column per counter, so adding one is a change
        // to SAMPLED_COUNTERS and never a migration. The key is (name,
        // taken_at) and not the reverse because every read is one series
        // over a window, which that order makes a range scan.
        format!(
            "CREATE TABLE IF NOT EXISTS {SCHEMA}.status_samples ( \
               name      VARCHAR(64)  NOT NULL, \
               taken_at  TIMESTAMP(0) NOT NULL DEFAULT CURRENT_TIMESTAMP, \
               value     BIGINT       NOT NULL, \
               PRIMARY KEY (name, taken_at) \
             ) ENGINE=InnoDB"
        ),
        // PHP's timings, which no EVENT can collect: the database cannot make
        // an HTTP request, so this table is filled by a task in this process
        // instead. Same schema, same pruning, different writer - and that
        // asymmetry is the whole reason the two are separate tables rather
        // than one with a "kind" column.
        format!(
            "CREATE TABLE IF NOT EXISTS {SCHEMA}.php_samples ( \
               name      VARCHAR(32)  NOT NULL, \
               taken_at  TIMESTAMP(0) NOT NULL DEFAULT CURRENT_TIMESTAMP, \
               ms        DOUBLE       NOT NULL, \
               ok        TINYINT(1)   NOT NULL, \
               PRIMARY KEY (name, taken_at) \
             ) ENGINE=InnoDB"
        ),
    ]
}

fn v2() -> Vec<String> {
    vec![super::rule_log::create_sql()]
}

/// What a `migrate` run did.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Migrated {
    pub before: u32,
    pub after: u32,
    pub applied: Vec<u32>,
}

const LOCK: &str = "glpi_inv.migrate";

/// Set once this process has migrated, so a writer that needs the schema
/// (the rule log) pays for the lock and the version read once, not per row.
static MIGRATED: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

impl Db {
    /// The applied schema version; 0 when `glpi_inv` or its version table
    /// does not exist. Reads only - `check-config` uses it.
    pub async fn schema_version(&self) -> Result<u32> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to MariaDB")?;
        let exists: Option<i64> = format!(
            "SELECT COUNT(*) FROM information_schema.TABLES \
              WHERE TABLE_SCHEMA = '{SCHEMA}' AND TABLE_NAME = 'schema_version'"
        )
        .first(&mut conn)
        .await
        .context("looking for glpi_inv.schema_version")?;
        if exists.unwrap_or(0) == 0 {
            return Ok(0);
        }
        let v: Option<u32> =
            format!("SELECT COALESCE(MAX(version), 0) FROM {SCHEMA}.schema_version")
                .first(&mut conn)
                .await
                .context("reading glpi_inv.schema_version")?;
        Ok(v.unwrap_or(0))
    }

    /// `migrate`, at most once per process. For writers into `glpi_inv`
    /// that are not the sampler - the rule log must record an applied rule
    /// whether or not GLPI_INV_SAMPLER is on.
    pub async fn ensure_migrated(&self) -> Result<()> {
        MIGRATED
            .get_or_try_init(|| async { self.migrate().await.map(|_| ()) })
            .await
            .map(|_| ())
    }

    /// Apply every migration above the recorded version.
    ///
    /// Under a named lock, so a service start and a package scriptlet
    /// running `migrate` at the same moment do not both apply version N.
    /// MariaDB DDL is not transactional; the statements are written to be
    /// safe to re-run, and the version row is inserted only after all of a
    /// migration's statements succeeded.
    pub async fn migrate(&self) -> Result<Migrated> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to MariaDB")?;

        let got: Option<i64> = format!("SELECT GET_LOCK('{LOCK}', 30)")
            .first(&mut conn)
            .await
            .context("taking the migration lock")?;
        anyhow::ensure!(
            got == Some(1),
            "another process held the glpi_inv migration lock for 30 s"
        );

        let result = self.migrate_locked(&mut conn).await;

        // Released whatever happened; the lock also dies with the
        // connection, so a failure here is not worth masking the result.
        let _ = format!("DO RELEASE_LOCK('{LOCK}')").ignore(&mut conn).await;
        result
    }

    async fn migrate_locked(&self, conn: &mut mysql_async::Conn) -> Result<Migrated> {
        format!(
            "CREATE DATABASE IF NOT EXISTS {SCHEMA} \
             CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci"
        )
        .ignore(&mut *conn)
        .await
        .with_context(|| format!("creating the {SCHEMA} schema"))?;
        format!(
            "CREATE TABLE IF NOT EXISTS {SCHEMA}.schema_version ( \
               version     INT UNSIGNED NOT NULL PRIMARY KEY, \
               description VARCHAR(200) NOT NULL, \
               applied_at  TIMESTAMP(0) NOT NULL DEFAULT CURRENT_TIMESTAMP \
             ) ENGINE=InnoDB"
        )
        .ignore(&mut *conn)
        .await
        .context("creating glpi_inv.schema_version")?;

        let before: u32 = format!("SELECT COALESCE(MAX(version), 0) FROM {SCHEMA}.schema_version")
            .first::<u32, _>(&mut *conn)
            .await
            .context("reading glpi_inv.schema_version")?
            .unwrap_or(0);

        let mut applied = Vec::new();
        for m in MIGRATIONS.iter().filter(|m| m.version > before) {
            for sql in (m.statements)() {
                sql.ignore(&mut *conn)
                    .await
                    .with_context(|| format!("migration {} ({})", m.version, m.description))?;
            }
            format!("INSERT INTO {SCHEMA}.schema_version (version, description) VALUES (?, ?)")
                .with((m.version, m.description))
                .ignore(&mut *conn)
                .await
                .with_context(|| format!("recording migration {}", m.version))?;
            applied.push(m.version);
        }
        Ok(Migrated {
            before,
            after: applied.last().copied().unwrap_or(before),
            applied,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_contiguous_from_one() {
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(m.version as usize, i + 1, "{}", m.description);
        }
        assert_eq!(latest() as usize, MIGRATIONS.len());
    }

    /// The line the sampler module draws: this app's schema, never GLPI's.
    #[test]
    fn no_migration_touches_glpis_schema() {
        for m in MIGRATIONS {
            for sql in (m.statements)() {
                let lower = sql.to_ascii_lowercase();
                assert!(!lower.contains(" glpi."), "migration {}: {sql}", m.version);
                assert!(
                    lower.contains("glpi_inv."),
                    "migration {} unqualified: {sql}",
                    m.version
                );
            }
        }
    }

    /// Migration 1 must be a no-op on an install that already has the
    /// tables, which is every install from before versioning.
    #[test]
    fn migrations_from_before_versioning_are_safe_to_rerun() {
        for sql in v1().into_iter().chain(v2()) {
            assert!(sql.contains("IF NOT EXISTS"), "{sql}");
        }
    }
}
