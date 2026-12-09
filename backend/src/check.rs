//! `glpi-inv-backend check-config`: is this install able to work?
//!
//! Installer plan 2.7b. Every installer's post-install message points here,
//! and so does anyone who just edited the env file. One line per check,
//! exit 1 if any failed. It READS only: a GLPI login and logout, a v1
//! session opened and killed, `SELECT VERSION()`, and the recorded schema
//! version. It creates nothing - not even `glpi_inv` (that is `migrate`).
//!
//! Nothing printed is a secret: settings are named, never echoed.
use std::path::PathBuf;

use crate::config::Config;
use crate::glpi;
use crate::platform::Platform;
use crate::settings::Loaded;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// Works, but worth reading.
    Note,
    /// Will not work as configured.
    Fail,
}

pub struct Line {
    pub outcome: Outcome,
    pub what: &'static str,
    pub detail: String,
}

fn line(outcome: Outcome, what: &'static str, detail: impl Into<String>) -> Line {
    Line {
        outcome,
        what,
        detail: detail.into(),
    }
}

pub fn render(l: &Line) -> String {
    let tag = match l.outcome {
        Outcome::Ok => "ok  ",
        Outcome::Note => "note",
        Outcome::Fail => "FAIL",
    };
    format!("{tag}  {:<16} {}", l.what, l.detail)
}

/// Run every check, printing each line as it completes so a slow GLPI is
/// visibly the slow step. True when nothing failed.
pub async fn run(loaded: &Loaded, static_dir: Option<PathBuf>, platform: &Platform) -> bool {
    let mut failed = false;
    let mut out = |l: Line| {
        failed |= l.outcome == Outcome::Fail;
        println!("{}", render(&l));
    };

    out(match &loaded.path {
        Some(p) => line(Outcome::Ok, "env file", p.display().to_string()),
        None => line(
            Outcome::Note,
            "env file",
            "none found; settings from the environment only",
        ),
    });
    for w in &loaded.warnings {
        out(line(Outcome::Note, "env file", w.clone()));
    }

    let cfg = match Config::from_env() {
        Ok(c) => {
            out(line(
                Outcome::Ok,
                "settings",
                "every required setting is present",
            ));
            c
        }
        Err(e) => {
            out(line(Outcome::Fail, "settings", format!("{e:#}")));
            // Nothing further can be tried without credentials.
            return false;
        }
    };

    if let Some(ca) = cfg.ca_file.as_deref() {
        out(match glpi::trust_ca_file(ca) {
            Ok(n) => line(
                Outcome::Ok,
                "GLPI_CA_FILE",
                format!("{n} certificate(s) from {ca}"),
            ),
            Err(e) => line(Outcome::Fail, "GLPI_CA_FILE", format!("{e:#}")),
        });
    }

    let db = match cfg.db_url.as_deref() {
        None => {
            out(line(
                Outcome::Note,
                "database",
                "GLPI_DB_URL unset: the pages that read MariaDB directly say so",
            ));
            None
        }
        Some(u) => match glpi::refused::Db::new(u, cfg.db_ca_file.as_deref(), cfg.db_insecure) {
            Err(e) => {
                out(line(Outcome::Fail, "database", format!("{e:#}")));
                None
            }
            Ok(db) => {
                out(match db.server_version().await {
                    Ok(v) => line(
                        Outcome::Ok,
                        "database",
                        format!(
                            "MariaDB {v}, login {:?}, transport {:?}",
                            db.link.login, db.link.transport
                        ),
                    ),
                    Err(e) => line(Outcome::Fail, "database", format!("{e:#}")),
                });
                Some(db)
            }
        },
    };

    // The API, the way the service uses it.
    let client = glpi::Client::new(
        &cfg.glpi_url,
        cfg.client_id.clone(),
        cfg.client_secret.clone(),
        cfg.username.clone(),
        cfg.password.clone(),
        db.clone(),
    );
    out(match client.get("session").await {
        Ok(_) => line(
            Outcome::Ok,
            "GLPI API v2.3",
            format!("{} - OAuth login as {} works", cfg.glpi_url, cfg.username),
        ),
        Err(e) => line(Outcome::Fail, "GLPI API v2.3", format!("{e:#}")),
    });

    let legacy = glpi::legacy::Legacy::new(
        &cfg.glpi_url,
        cfg.username.clone(),
        cfg.password.clone(),
        db.clone(),
    );
    out(
        match legacy
            .with_session(|s| async move { (s, Ok::<(), anyhow::Error>(())) })
            .await
        {
            Ok(()) => line(
                Outcome::Ok,
                "GLPI API v1",
                "session opened and closed (Status and Rights pages)",
            ),
            Err(e) => line(Outcome::Fail, "GLPI API v1", format!("{e:#}")),
        },
    );

    out(match (&db, cfg.sampler) {
        (_, false) => line(
            Outcome::Note,
            "sampler",
            "off (GLPI_INV_SAMPLER unset): no history is recorded",
        ),
        (None, true) => line(
            Outcome::Fail,
            "sampler",
            "GLPI_INV_SAMPLER is set but there is no usable GLPI_DB_URL to sample into",
        ),
        (Some(db), true) => {
            let latest = glpi::migrate::latest();
            match db.schema_version().await {
                Ok(v) if v == latest => line(
                    Outcome::Ok,
                    "sampler",
                    format!("on; glpi_inv at version {v}"),
                ),
                Ok(v) if v < latest => line(
                    Outcome::Note,
                    "sampler",
                    format!(
                        "on; glpi_inv at version {v}, this binary brings it to {latest} \
                         at start (or run `migrate`)"
                    ),
                ),
                Ok(v) => line(
                    Outcome::Fail,
                    "sampler",
                    format!(
                        "glpi_inv is at version {v}, newer than this binary knows ({latest}): \
                         an older glpi-inv was installed over a newer one"
                    ),
                ),
                Err(e) => line(Outcome::Fail, "sampler", format!("{e:#}")),
            }
        }
    });

    out(match cfg.ldap_url.as_deref() {
        None => line(
            Outcome::Note,
            "login",
            "GLPI_INV_LDAP_URL unset: no login, every page is open to whoever reaches the port",
        ),
        Some(u) => line(
            Outcome::Ok,
            "login",
            format!("LDAP at {u}; a bind is tried at each sign-in, not here"),
        ),
    });

    out(match tokio::net::TcpListener::bind(&cfg.bind).await {
        Ok(_) => line(Outcome::Ok, "listen", format!("{} is free", cfg.bind)),
        // In use is the normal answer on a running install, so not a failure.
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => line(
            Outcome::Note,
            "listen",
            format!(
                "{} is in use - the service is probably already running",
                cfg.bind
            ),
        ),
        Err(e) => line(Outcome::Fail, "listen", format!("{}: {e}", cfg.bind)),
    });

    out(match static_dir {
        Some(d) => line(Outcome::Ok, "web UI", d.display().to_string()),
        None if crate::api::ui_embedded() => line(Outcome::Ok, "web UI", "embedded in this binary"),
        None => line(
            Outcome::Fail,
            "web UI",
            "no bundle found beside the binary and GLPI_INV_STATIC_DIR unset: the API \
             would be served with no page",
        ),
    });

    let missing = platform.missing();
    out(if missing.is_empty() {
        line(
            Outcome::Ok,
            "host",
            format!("{}: every host feature available", platform.os),
        )
    } else {
        line(
            Outcome::Note,
            "host",
            format!(
                "{}: these pages answer \"not available on this host\": {missing:?}",
                platform.os
            ),
        )
    });

    !failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_tagged_and_aligned() {
        assert_eq!(
            render(&line(Outcome::Fail, "database", "x")),
            "FAIL  database         x"
        );
        assert!(render(&line(Outcome::Ok, "web UI", "y")).starts_with("ok    web UI"));
    }
}
