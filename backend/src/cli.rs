//! The command line: `serve` (the default) and the installer subcommands.
//!
//! Installer plan 2.7b: logic installers would otherwise carry as scripts
//! lives here instead, in the one binary, with tests. Hand-parsed - a handful
//! of fixed forms does not earn a CLI crate.
use std::path::PathBuf;

pub const USAGE: &str = "\
usage: glpi-inv-backend [--config <env-file>]            run the service
       glpi-inv-backend check-config [--config <env-file>]
       glpi-inv-backend migrate [--config <env-file>]
       glpi-inv-backend print-env-template [--os linux|windows]
       glpi-inv-backend print-db-sql [--user <name>] [--host <host>] [--database <db>]
       glpi-inv-backend --version
Windows only:
       glpi-inv-backend install-service      register the service (manual start) + secure-config
       glpi-inv-backend uninstall-service    stop and remove it
       glpi-inv-backend secure-config        restrict %ProgramData%\\glpi-inv to SYSTEM, Administrators
                                             and (read) the service account";

#[derive(Debug, PartialEq, Eq)]
pub enum Cmd {
    Serve {
        config: Option<PathBuf>,
    },
    CheckConfig {
        config: Option<PathBuf>,
    },
    Migrate {
        config: Option<PathBuf>,
    },
    Template {
        windows: bool,
    },
    DbSql(DbSqlArgs),
    Version,
    /// Started by the Windows Service Control Manager; not for people.
    RunService,
    InstallService,
    UninstallService,
    SecureConfig,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DbSqlArgs {
    pub user: String,
    pub host: String,
    pub database: String,
}

pub fn parse(args: &[String]) -> Result<Cmd, String> {
    let (sub, rest) = match args.first().map(String::as_str) {
        Some("--version" | "-V") if args.len() == 1 => return Ok(Cmd::Version),
        Some(s) if !s.starts_with('-') => (s, &args[1..]),
        _ => ("serve", args),
    };
    let flags = flags(rest)?;
    let allow = |ok: &[&str]| -> Result<(), String> {
        match flags.iter().find(|(k, _)| !ok.contains(&k.as_str())) {
            Some((k, _)) => Err(format!("{sub} does not take --{k}")),
            None => Ok(()),
        }
    };
    let get = |k: &str| flags.iter().find(|(f, _)| f == k).map(|(_, v)| v.clone());
    let config = || get("config").map(PathBuf::from);
    match sub {
        "serve" => allow(&["config"]).map(|_| Cmd::Serve { config: config() }),
        "check-config" => allow(&["config"]).map(|_| Cmd::CheckConfig { config: config() }),
        "migrate" => allow(&["config"]).map(|_| Cmd::Migrate { config: config() }),
        // Parsed on every OS so the usage is the same everywhere; main
        // refuses them off Windows.
        "run-service" => allow(&[]).map(|_| Cmd::RunService),
        "install-service" => allow(&[]).map(|_| Cmd::InstallService),
        "uninstall-service" => allow(&[]).map(|_| Cmd::UninstallService),
        "secure-config" => allow(&[]).map(|_| Cmd::SecureConfig),
        "print-env-template" => {
            allow(&["os"])?;
            match get("os").as_deref() {
                None => Ok(Cmd::Template {
                    windows: cfg!(windows),
                }),
                Some("linux") => Ok(Cmd::Template { windows: false }),
                Some("windows") => Ok(Cmd::Template { windows: true }),
                Some(o) => Err(format!("--os takes linux or windows, not {o}")),
            }
        }
        "print-db-sql" => {
            allow(&["user", "host", "database"])?;
            let a = DbSqlArgs {
                user: get("user").unwrap_or_else(|| "glpi-inv".into()),
                host: get("host").unwrap_or_else(|| "localhost".into()),
                database: get("database").unwrap_or_else(|| "glpi".into()),
            };
            // These are pasted into SQL a human then runs as an admin, so
            // anything that could close a quote is refused rather than
            // escaped.
            for (k, v) in [
                ("user", &a.user),
                ("host", &a.host),
                ("database", &a.database),
            ] {
                if v.is_empty()
                    || !v
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._-%:".contains(c))
                {
                    return Err(format!("--{k} {v:?}: letters, digits and . _ - % : only"));
                }
            }
            Ok(Cmd::DbSql(a))
        }
        other => Err(format!("unknown command: {other}")),
    }
}

/// `--key value` pairs; every flag here takes a value.
fn flags(rest: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let Some(k) = a.strip_prefix("--") else {
            return Err(format!("unexpected argument: {a}"));
        };
        let v = it.next().ok_or_else(|| format!("--{k} needs a value"))?;
        if out.iter().any(|(f, _): &(String, String)| f == k) {
            return Err(format!("--{k} given twice"));
        }
        out.push((k.to_string(), v.clone()));
    }
    Ok(out)
}

/// The SQL for glpi-inv's own MariaDB account (installer plan 2.3a).
///
/// Printed, never run: creating accounts is a DBA's act, and the password is
/// theirs to choose. On localhost one account accepts both logins - the OS
/// user over the socket, or a password. For any other host there is no
/// socket, so password only, and `REQUIRE SSL` so the server refuses the
/// cleartext connection the backend also refuses (GLPI_INV_DB_INSECURE).
pub fn db_sql(a: &DbSqlArgs) -> String {
    let who = format!("'{}'@'{}'", a.user, a.host);
    let db = &a.database;
    let local = a.host == "localhost";
    let mut s = String::from(
        "-- glpi-inv's MariaDB account. Generated by `glpi-inv-backend print-db-sql`.\n\
         -- Review it, replace CHANGE-ME, and run it as a MariaDB admin. glpi-inv never\n\
         -- runs this itself. Needs MariaDB 10.4 or later.\n\n",
    );
    if local {
        s += &format!(
            "-- Two ways in, one account: the OS user `{u}` over the local socket with no\n\
             -- password (unix_socket - the service must run as an OS user of that name),\n\
             -- or the password over TCP to loopback.\n\
             --   GLPI_DB_URL=mysql://{u}@localhost/{db}?socket=/run/mysqld/mysqld.sock\n\
             --   GLPI_DB_URL=mysql://{u}:CHANGE-ME@127.0.0.1:3306/{db}\n\
             CREATE USER {who}\n  IDENTIFIED VIA unix_socket\n  \
             OR mysql_native_password USING PASSWORD('CHANGE-ME');\n\n",
            u = a.user
        );
    } else {
        s += &format!(
            "-- From {h}: no socket there, so password only, and the server itself\n\
             -- refuses a connection without TLS.\n\
             --   GLPI_DB_URL=mysql://{u}:CHANGE-ME@<this-server>:3306/{db}?require_ssl=true\n\
             --   (plus GLPI_DB_CA_FILE when the server's certificate is from a private CA)\n\
             CREATE USER {who} IDENTIFIED BY 'CHANGE-ME' REQUIRE SSL;\n\n",
            h = a.host,
            u = a.user
        );
    }
    s += &format!(
        "-- Reads: refused submissions, change history, SQL report previews, the schema map.\n\
         -- A direct read sees every entity; GLPI's entity permissions do not apply.\n\
         GRANT SELECT ON `{db}`.* TO {who};\n\n\
         -- GLPI_INV_SAMPLER (history): its own schema `glpi_inv`, the tables, the EVENT.\n\
         GRANT ALL PRIVILEGES ON `glpi_inv`.* TO {who};\n\
         -- The sampler also turns event_scheduler ON when it is off. Either set\n\
         -- event_scheduler=ON in the server's config, or grant this:\n\
         -- GRANT SUPER ON *.* TO {who};\n\n\
         -- Optional, each only with its flag set (docs/claude/writes.md):\n\
         -- GLPI_INV_REPORT_WRITES, GLPI_INV_SQL_REPORT_WRITES, GLPI_INV_SWCAT_SETTINGS_WRITES\n\
         --   - the swcat plugin's own tables, never GLPI's:\n\
         -- GRANT INSERT, UPDATE, DELETE ON `{db}`.`glpi_plugin_swcat_reports` TO {who};\n\
         -- GRANT INSERT, UPDATE, DELETE ON `{db}`.`glpi_plugin_swcat_sqlreports` TO {who};\n\
         -- GRANT INSERT, UPDATE, DELETE ON `{db}`.`glpi_plugin_swcat_settings` TO {who};\n\
         -- GLPI_INV_INNODB_WRITES, GLPI_INV_VARIABLE_WRITES - SET GLOBAL on the server.\n\
         -- SUPER covers most variables; some need their own privilege and SUPER does\n\
         -- not imply it (max_connections: CONNECTION ADMIN, checked on MariaDB 11.4).\n\
         -- The refusal names the one missing.\n\
         -- GRANT SUPER ON *.* TO {who};\n"
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Cmd, String> {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_command_line_forms() {
        assert_eq!(p(&[]), Ok(Cmd::Serve { config: None }));
        assert_eq!(p(&["--version"]), Ok(Cmd::Version));
        assert_eq!(
            p(&["--config", "/etc/glpi-inv/env"]),
            Ok(Cmd::Serve {
                config: Some("/etc/glpi-inv/env".into())
            })
        );
        assert_eq!(
            p(&["check-config", "--config", "x"]),
            Ok(Cmd::CheckConfig {
                config: Some("x".into())
            })
        );
        assert_eq!(p(&["migrate"]), Ok(Cmd::Migrate { config: None }));
        assert_eq!(p(&["run-service"]), Ok(Cmd::RunService));
        assert_eq!(p(&["install-service"]), Ok(Cmd::InstallService));
        assert!(p(&["install-service", "--config", "x"]).is_err());
        assert_eq!(
            p(&["print-env-template", "--os", "windows"]),
            Ok(Cmd::Template { windows: true })
        );
        assert_eq!(
            p(&["print-db-sql", "--host", "10.0.0.5"]),
            Ok(Cmd::DbSql(DbSqlArgs {
                user: "glpi-inv".into(),
                host: "10.0.0.5".into(),
                database: "glpi".into()
            }))
        );
    }

    #[test]
    fn mistakes_are_refused() {
        assert!(p(&["--confg", "x"]).is_err());
        assert!(p(&["print-env-template", "--os", "mac"]).is_err());
        assert!(p(&["migrate", "--os", "linux"]).is_err());
        assert!(p(&["check-config", "--config"]).is_err());
        assert!(p(&["frobnicate"]).is_err());
        assert!(p(&["serve", "--config", "a", "--config", "b"]).is_err());
    }

    /// Pasted into SQL an admin runs: nothing that can close a quote.
    #[test]
    fn print_db_sql_refuses_quotes() {
        assert!(p(&["print-db-sql", "--user", "x'; DROP USER root; --"]).is_err());
        assert!(p(&["print-db-sql", "--host", "a`b"]).is_err());
    }

    #[test]
    fn localhost_gets_both_logins_and_a_remote_host_gets_tls() {
        let local = db_sql(&DbSqlArgs {
            user: "glpi-inv".into(),
            host: "localhost".into(),
            database: "glpi".into(),
        });
        assert!(local.contains("IDENTIFIED VIA unix_socket\n  OR mysql_native_password"));
        assert!(!local.contains("REQUIRE SSL"));
        let remote = db_sql(&DbSqlArgs {
            user: "glpi-inv".into(),
            host: "10.0.0.5".into(),
            database: "glpi".into(),
        });
        assert!(remote.contains("REQUIRE SSL"));
        assert!(!remote.contains("unix_socket"));
    }

    /// The only uncommented statements are the account and the two grants
    /// every install needs; every write grant stays commented.
    #[test]
    fn write_grants_are_commented_out() {
        let sql = db_sql(&DbSqlArgs {
            user: "glpi-inv".into(),
            host: "localhost".into(),
            database: "glpi".into(),
        });
        let live: Vec<_> = sql.lines().filter(|l| l.starts_with("GRANT")).collect();
        assert_eq!(live.len(), 2, "{live:?}");
        assert!(live
            .iter()
            .all(|l| !l.contains("SUPER") && !l.contains("INSERT")));
    }
}
