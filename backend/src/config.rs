//! Configuration, from the environment.
//!
//! The OAuth client secret is read from the environment and never written to
//! a file in the repo or to the Nix store - both are world-readable. See the
//! .env note in CLAUDE.md.
use anyhow::{Context, Result};

use crate::settings::var;

#[derive(Clone, Debug)]
pub struct Config {
    /// Where this backend listens. Loopback by default: this is a local
    /// dashboard, and anything wider is an explicit choice.
    pub bind: String,

    /// GLPI's base URL, e.g. http://localhost:8080 - NOT including /api.php.
    pub glpi_url: String,

    /// OAuth2 client credentials, created in GLPI under its API settings.
    /// The HL API uses OAuth2; there is no simple user-token path to it,
    /// unlike the legacy /apirest.php API.
    pub client_id: String,
    pub client_secret: String,

    /// A GLPI USER to act as. The High-Level API authorises per user - it
    /// checks Session::getLoginUserID() - so a client-only token is refused
    /// however valid it is. See the long note in glpi::Client::token.
    ///
    /// Use a dedicated service account with a read-only profile, not a
    /// super-admin: this app only ever reads.
    pub username: String,
    pub password: String,

    /// Optional direct read of GLPI's database, for what neither API
    /// exposes: refused submissions and field-level history.
    ///
    /// The account's grant stopped being the limit on 2026-11-13 - it now
    /// holds all privileges server-wide - so what this app reads is decided
    /// by the code below and nothing else. One query, one table. See
    /// CLAUDE.md for what that widening cost and what it did not.
    ///
    /// Absent by default and the app is fully functional without it - the
    /// Refused page then says it is not configured rather than showing an
    /// empty table, because "no refusals" and "cannot look" mean opposite
    /// things.
    ///
    /// Expected to use socket authentication, which needs no password:
    ///   mysql://pde@localhost/glpi?socket=/run/mysqld/mysqld.sock
    /// The account should hold SELECT on glpi_refusedequipments and
    /// glpi_logs and nothing else.
    pub db_url: Option<String>,

    /// Whether the two restart links on the Maria page may run
    /// scripts/db-restart.sh.
    ///
    /// Off unless GLPI_INV_DB_RESTART is set. Deliberately NOT the same flag
    /// as GLPI_INV_INNODB_WRITES: that one governs SET GLOBAL, which is
    /// reversible by setting the value back, while this one restarts GLPI's
    /// database and takes every in-flight inventory import with it. The
    /// script still asks polkit before it touches a system unit, so an
    /// operator consents to the action itself; this flag is what keeps an
    /// unattended install from offering it at all.
    pub db_restart: bool,

    /// Whether the "copy db to testdb" button may run
    /// scripts/db-copy-test.sh for real. Previews run without it.
    ///
    /// Its own flag, per the rule that every write path gets one. It writes
    /// only the TEST server, never GLPI's - but it replaces everything there,
    /// and a test database is exactly where someone has work they did not
    /// mean to lose.
    pub test_db_copy: bool,

    /// Whether the home page's restart link may restart glpi-inv.service.
    /// Its own flag, per the rule that every write path gets one: it stops
    /// this process. Status and journal only read, and need none.
    pub service_restart: bool,

    /// The Nix file the nginx page writes, or None when none is configured.
    ///
    /// Must be a path the system config IMPORTS, and - because /etc/nixos is
    /// a git repo here and a flake only copies tracked files - one that has
    /// been `git add`ed once. An untracked file is invisible to
    /// nixos-rebuild and the import fails with "file not found", which reads
    /// like a typo rather than like git.
    pub nginx_tuning: Option<String>,

    /// Whether the nginx page may write that file at all.
    ///
    /// Flagged, unlike the history sampler, because this one writes SYSTEM
    /// configuration. It still applies nothing - a rebuild does - but a file
    /// that changes what nginx is on the next rebuild is a different thing
    /// from a table of readings.
    pub nginx_writes: bool,

    /// Seconds between PHP timing samples, or None to take none.
    ///
    /// The ONE thing this app does that adds load to what it measures, which
    /// is why it is the one sampler with a dial. Two unauthenticated GETs
    /// per interval against GLPI - status.php and index.php - so at the
    /// default that is 2880 requests a day against a local install. Set
    /// GLPI_INV_PHP_SAMPLE_SECONDS=0 to stop sampling; the history page then
    /// says nothing is being recorded rather than showing an empty chart.
    pub php_sample_seconds: Option<u64>,

    /// Optional read of two of GLPI's own log files, for the Logs page.
    ///
    /// Absent by default and the page says so rather than showing empty
    /// panes. Set to GLPI's GLPI_LOG_DIR, which on this deployment is
    /// /var/lib/glpi/files/_log - and note that directory is 0750 glpi:glpi,
    /// so this process also needs read access granted to it. Only
    /// access-errors.log and api.log are ever opened; see logs::ALLOWED.
    pub log_dir: Option<String>,

    /// Whether the InnoDB panel may write. Off unless GLPI_INV_INNODB_WRITES
    /// is set, and off is the right state for an install nobody is sitting
    /// at: every other request this backend makes is a read, and this is the
    /// one that changes how the server GLPI runs on behaves.
    ///
    /// It gates the endpoint, not just the button. A page is a thing anyone
    /// who can reach the port can forge a request against, so the check that
    /// matters is the one in the handler.
    ///
    /// Not the only way in since 2026-11-20: `variable_writes` reaches every
    /// dynamic variable, which strictly contains these, so the InnoDB routes
    /// accept either - see `AppState::innodb_writes_allowed`. This flag is
    /// still the narrow one and still the right thing to set alone.
    pub innodb_writes: bool,

    /// Whether the variables pages may write. Off unless
    /// GLPI_INV_VARIABLE_WRITES is set.
    ///
    /// Deliberately NOT the same flag as GLPI_INV_INNODB_WRITES, and not a
    /// widening of it. That one admits 106 settings belonging to one
    /// subsystem, each with help text the server itself supplies; this one
    /// admits 484, which is every dynamic variable the server has - the
    /// character set GLPI's tables are created with, the connection limit
    /// that locks everyone out, the buffer pool this host has not got the
    /// memory for. Reusing the InnoDB flag would have silently turned an
    /// already-granted permission into a much larger one.
    ///
    /// It gates the endpoint, not just the control, for the reason above.
    pub variable_writes: bool,

    /// The Nix file the logout tile writes, or None when none is configured.
    ///
    /// Same shape and same one-time setup as `nginx_tuning`: a path the
    /// system config IMPORTS, and - because /etc/nixos is a git repo here and
    /// a flake only copies tracked files - one that has been `git add`ed
    /// once. An untracked file is invisible to nixos-rebuild and the import
    /// fails with "file not found", which reads like a typo rather than like
    /// git.
    pub php_tuning: Option<String>,

    /// Whether the logout tile may write that file at all.
    ///
    /// Flagged for the same reason as `nginx_writes`: it writes SYSTEM
    /// configuration. It applies nothing - a rebuild does - but a file that
    /// changes when everyone gets logged out on the next rebuild is not a
    /// table of readings.
    pub php_writes: bool,

    /// Whether the PHP page may write any OTHER php.ini setting into that
    /// same file. Its own flag, not a widening of `php_writes`: turning on
    /// the Logout tile must not also allow memory_limit or disable_functions
    /// (docs/claude/writes.md). The file is shared; each writer refuses the
    /// other's keys.
    pub php_ini_writes: bool,

    /// Whether the Pools tile may override PHP-FPM pool settings
    /// (pm.max_children and the like) in that same file. Its own flag:
    /// these decide how many requests GLPI serves at once, which neither of
    /// the php.ini flags was granted (docs/claude/writes.md).
    pub fpm_writes: bool,

    /// Whether the report builder may save definitions.
    ///
    /// Its own flag, not folded into any existing one, for the reason the
    /// comment on `variable_writes` records: two flags written in separate
    /// sessions disagreed about what counted as consent, and reusing a flag
    /// silently widens what it permits.
    ///
    /// What it permits is narrower than the other write flags: rows in
    /// `glpi_plugin_swcat_reports`, a table the swcat plugin owns. GLPI keeps
    /// no history and derives no state from it, so this is not a write behind
    /// GLPI's back - see the module comment on `glpi::reports`. Flagged
    /// anyway, because a write into GLPI's schema should take a deliberate
    /// act to enable whatever the table is.
    pub report_writes: bool,

    /// Whether saved SQL reports may be created, changed or deleted.
    ///
    /// Its own flag, not GLPI_INV_REPORT_WRITES widened: that one admits
    /// structured definitions the plugin interprets; this one admits a query
    /// the plugin RUNS, as GLPI's database account. Both write only the swcat
    /// plugin's own tables, and the query is held to one read-only SELECT on
    /// both sides (glpi::sql_reports, swcat inc/sql_report.php) - but saving
    /// SQL is a different act of consent from saving a "group by" choice.
    /// Previewing needs no flag: it writes nothing.
    pub sql_report_writes: bool,

    /// Whether the rule runner may apply its rules - the first write path
    /// that changes GLPI's own asset data rather than a table this app or
    /// its plugin owns. Through the v2.3 API only (`Glpi::patch`), never SQL.
    /// Its own flag; the dry run needs none. See docs/claude/writes.md.
    pub rule_runner_writes: bool,

    /// Whether the swcat plugin's settings may be written - today the switch
    /// for its status-restore hook. Rows in glpi_plugin_swcat_settings, the
    /// plugin's own table; the hook it switches changes GLPI data through
    /// GLPI's own code. Its own flag: turning a hook on is a different act of
    /// consent from saving a report. See docs/claude/writes.md.
    pub swcat_settings_writes: bool,

    /// Whether the Trigger maker may write triggers: rows in the swcat
    /// plugin's own glpi_plugin_swcat_triggers, which its hooks then run
    /// inside GLPI. Its own flag. See docs/claude/writes.md.
    pub trigger_writes: bool,

    /// Whether the Trigger maker may test a trigger: the plugin's test page
    /// adds, changes and purges one test item in GLPI with GLPI's own classes.
    /// A different act of consent from saving a trigger, so its own flag.
    pub trigger_tests: bool,

    /// The status (`glpi_states.id`) the stale-agent rule sets. Unset means
    /// the rule has nowhere to go and cannot be applied, flag or not - this
    /// app does not invent a status in GLPI's dropdown.
    pub stale_agent_state: Option<i64>,

    /// Days of silence before the stale-agent rule matches. Default 7: well
    /// past the 26 hours the Agents page calls stale, so a machine that is
    /// off for a long weekend is not relabelled.
    pub stale_agent_days: i64,

    /// The file MariaDB replays at startup, when one is configured.
    ///
    /// Absent by default, and the panel then says a change lasts until the
    /// next restart - which is the truth, and a better one than a Persist
    /// button that writes a file nothing reads.
    ///
    /// Making it take effect is a one-time root step this app cannot do:
    /// `settings.mysqld.init-file` in the NixOS config, pointing here, plus
    /// a directory this service can write. It cannot live under /home - the
    /// mysql unit runs with ProtectHome=true, so the server cannot see it
    /// there.
    pub init_file: Option<String>,

    /// This app's own login, against LDAP. See auth.rs. Unset URL means no
    /// login at all, which is how this app ran until 2026-12-08.
    pub ldap_url: Option<String>,
    /// The DN to bind as, `{}` standing for the name typed in.
    pub ldap_user_dn: String,
    /// When set, only members of this group may sign in.
    pub ldap_group: Option<String>,

    /// Extra CA(s) to trust for GLPI's HTTPS (GLPI_CA_FILE), PEM. The HTTP
    /// clients use rustls with webpki's bundled roots, NOT the OS store, so
    /// a self-signed GLPI is unreachable without this on every OS - adding
    /// the cert to /etc or the Windows store changes nothing here.
    ///
    /// It must be a real CA, or a self-signed cert with CA:FALSE. The cert
    /// glpi.nix generates today is CA:TRUE AND the server's own cert, which
    /// webpki rejects as `CaUsedAsEndEntity` (verified 2026-12-09; curl and
    /// the agents accept it). So this does not yet reach this laptop's
    /// https://nixos.local - see ~/docs/gl-installer-plan.md, phase 2.
    pub ca_file: Option<String>,

    /// The history sampler (GLPI_INV_SAMPLER): schema `glpi_inv`, its EVENT,
    /// `SET GLOBAL event_scheduler=ON`, and the PHP timing task. Off by
    /// default since 2026-12-09 (installer plan 2.6) - until then it was the
    /// one write with no flag, which against a production MariaDB is a
    /// surprise nobody consented to.
    pub sampler: bool,

    /// PEM CA for MariaDB's certificate (GLPI_DB_CA_FILE). Setting it turns
    /// TLS on for a TCP GLPI_DB_URL. See glpi::refused::DbLink.
    pub db_ca_file: Option<String>,

    /// GLPI_INV_DB_INSECURE: accept a non-loopback TCP GLPI_DB_URL without
    /// TLS. Without it such a URL is refused at startup.
    pub db_insecure: bool,
}

/// Whether a flag that permits a write is set, by one rule for all of them.
///
/// `1`, `true`, `yes` or `on` - case and surrounding space ignored - and
/// nothing else. Anything unrecognised is OFF, which matters more than it
/// looks: these two flags used to disagree, because they were written in
/// separate sessions. GLPI_INV_INNODB_WRITES read any non-empty value as
/// consent, so `GLPI_INV_INNODB_WRITES=no` ENABLED writes, while
/// `GLPI_INV_DB_RESTART=no` did not. Two conventions in one env file is a
/// trap whichever way each one leans, and for a flag that permits a write
/// the safe default is to need the word.
fn enabled(name: &str) -> bool {
    permits(var(name).as_deref())
}

/// The rule itself, split from the lookup so it can be tested without
/// setting a process-wide environment variable from a test.
fn permits(value: Option<&str>) -> bool {
    matches!(
        value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("1") | Some("true") | Some("yes") | Some("on")
    )
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            bind: var("GLPI_INV_BIND").unwrap_or_else(|| "127.0.0.1:3200".into()),
            glpi_url: var("GLPI_URL").unwrap_or_else(|| "http://localhost:8080".into()),
            client_id: var("GLPI_CLIENT_ID")
                .context("GLPI_CLIENT_ID is not set - create an OAuth client in GLPI first")?,
            client_secret: var("GLPI_CLIENT_SECRET").context("GLPI_CLIENT_SECRET is not set")?,
            username: var("GLPI_USERNAME")
                .context("GLPI_USERNAME is not set - the API authorises per user")?,
            password: var("GLPI_PASSWORD").context("GLPI_PASSWORD is not set")?,
            db_url: var("GLPI_DB_URL").filter(|s| !s.trim().is_empty()),
            db_restart: enabled("GLPI_INV_DB_RESTART"),
            test_db_copy: enabled("GLPI_INV_TEST_DB_COPY"),
            service_restart: enabled("GLPI_INV_SERVICE_RESTART"),
            nginx_tuning: var("GLPI_INV_NGINX_TUNING").filter(|v| !v.trim().is_empty()),
            nginx_writes: enabled("GLPI_INV_NGINX_WRITES"),
            php_tuning: var("GLPI_INV_PHP_TUNING").filter(|v| !v.trim().is_empty()),
            php_writes: enabled("GLPI_INV_PHP_WRITES"),
            php_ini_writes: enabled("GLPI_INV_PHP_INI_WRITES"),
            fpm_writes: enabled("GLPI_INV_FPM_WRITES"),
            // Default on, unlike the write flags: this records into this
            // app's own schema and the page it feeds is useless without it.
            // Clamped at the bottom because a one-second interval would be
            // a load generator rather than a sampler.
            php_sample_seconds: match var("GLPI_INV_PHP_SAMPLE_SECONDS") {
                Some(v) => match v.trim().parse::<u64>() {
                    Ok(0) => None,
                    Ok(n) => Some(n.max(10)),
                    Err(_) => Some(60),
                },
                None => Some(60),
            },
            log_dir: var("GLPI_INV_LOG_DIR").filter(|s| !s.trim().is_empty()),
            init_file: var("GLPI_INV_INIT_FILE").filter(|s| !s.trim().is_empty()),
            ldap_url: var("GLPI_INV_LDAP_URL").filter(|s| !s.trim().is_empty()),
            // The layout of /etc/nixos/openldap.nix's tree.
            ldap_user_dn: var("GLPI_INV_LDAP_USER_DN")
                .filter(|s| s.contains("{}"))
                .unwrap_or_else(|| "uid={},ou=people,dc=example,dc=local".into()),
            ldap_group: var("GLPI_INV_LDAP_GROUP").filter(|s| !s.trim().is_empty()),
            report_writes: enabled("GLPI_INV_REPORT_WRITES"),
            sql_report_writes: enabled("GLPI_INV_SQL_REPORT_WRITES"),
            rule_runner_writes: enabled("GLPI_INV_RULE_RUNNER_WRITES"),
            swcat_settings_writes: enabled("GLPI_INV_SWCAT_SETTINGS_WRITES"),
            trigger_writes: enabled("GLPI_INV_TRIGGER_WRITES"),
            trigger_tests: enabled("GLPI_INV_TRIGGER_TESTS"),
            stale_agent_state: var("GLPI_INV_RULE_STALE_AGENT_STATE")
                .and_then(|v| v.trim().parse().ok())
                .filter(|id: &i64| *id > 0),
            stale_agent_days: var("GLPI_INV_RULE_STALE_AGENT_DAYS")
                .and_then(|v| v.trim().parse().ok())
                .filter(|d: &i64| *d > 0)
                .unwrap_or(7),
            ca_file: var("GLPI_CA_FILE").filter(|s| !s.trim().is_empty()),
            sampler: enabled("GLPI_INV_SAMPLER"),
            db_ca_file: var("GLPI_DB_CA_FILE").filter(|s| !s.trim().is_empty()),
            db_insecure: enabled("GLPI_INV_DB_INSECURE"),
            innodb_writes: enabled("GLPI_INV_INNODB_WRITES"),
            variable_writes: enabled("GLPI_INV_VARIABLE_WRITES"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::permits;

    #[test]
    fn the_four_words_permit() {
        for v in ["1", "true", "yes", "on", "TRUE", " Yes ", "ON"] {
            assert!(permits(Some(v)), "{v:?} should permit");
        }
    }

    /// The regression this rule exists for. GLPI_INV_INNODB_WRITES used to
    /// read any non-empty value as consent, so a reader who wrote the
    /// obvious thing turned the write ON.
    #[test]
    fn a_word_that_means_no_does_not_permit() {
        for v in ["no", "No", "off", "false", "0", "disabled", "", " "] {
            assert!(!permits(Some(v)), "{v:?} must not permit");
        }
    }

    #[test]
    fn anything_unrecognised_is_off() {
        for v in ["maybe", "2", "yes please", "true-ish"] {
            assert!(!permits(Some(v)), "{v:?} must not permit");
        }
    }

    #[test]
    fn unset_is_off() {
        assert!(!permits(None));
    }
}
