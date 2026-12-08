//! Why GLPI refused this app's own login, read from GLPI's database.
//!
//! WHY IT EXISTS. When the token endpoint (or the legacy initSession) says
//! "invalid_grant: The user credentials were incorrect", GLPI does not say
//! which of several causes it is, and the API cannot be asked: it is the
//! login itself that failed. On 2026-12-08 the cause was the service account
//! `inv` being switched to an LDAP directory, which GLPI 12 never falls back
//! from - `Auth::connection_db` only matches `authtype = DB_GLPI`
//! (Auth.php:446), and switching clears the local password. Every page then
//! showed the bare OAuth error.
//!
//! WHAT IT READS. One `glpi_users` row by login name, the directory's name
//! from `glpi_authldaps`, and the newest simple-message history row on that
//! user (`linked_action = 12`, Log::HISTORY_LOG_SIMPLE_MESSAGE), which is
//! where GLPI records "Update authentification method to: ...". That text
//! is GLPI's, in GLPI's language, and is shown verbatim rather than parsed.
//! Read-only, no flag needed: see docs/claude/db-access.md. Not entity-
//! scoped, and nothing here is presented as though it were.
use super::refused::Db;
use anyhow::{Context, Result};
use mysql_async::prelude::*;

/// Auth.php:102-118.
fn method_name(authtype: i64) -> &'static str {
    match authtype {
        1 => "GLPI internal database",
        2 => "a mail server",
        3 => "an LDAP directory",
        4 => "external authentication",
        5 => "CAS",
        6 => "an x509 certificate",
        7 => "the API",
        8 => "a cookie",
        9 => "OAuth",
        _ => "an unknown method",
    }
}

/// password is nullable, but the SELECT turns it into a 0/1 test.
type UserRow = (
    i64,
    i64,
    i64,
    i64,
    i64,
    Option<i64>,
    Option<String>,
    Option<String>,
);

impl Db {
    /// A sentence saying why GLPI refused `name`'s password. Called only
    /// after GLPI answered "invalid_grant" or a legacy login error, so a
    /// wrong client id or secret (\"invalid_client\") never reaches it.
    pub async fn login_diagnosis(&self, name: &str) -> Result<String> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .context("connecting to GLPI's database")?;

        let user: Option<UserRow> = conn
            .exec_first(
                "SELECT u.id, u.authtype, u.auths_id, u.is_active, u.is_deleted, \
                        u.password IS NOT NULL AND u.password <> '', a.name, u.user_dn \
                 FROM glpi_users u \
                 LEFT JOIN glpi_authldaps a ON u.authtype = 3 AND a.id = u.auths_id \
                 WHERE u.name = ?",
                (name,),
            )
            .await
            .context("reading glpi_users")?;

        let Some((
            id,
            authtype,
            _auths_id,
            is_active,
            is_deleted,
            has_password,
            ldap_name,
            user_dn,
        )) = user
        else {
            return Ok(format!(
                "GLPI has no user named \u{201c}{name}\u{201d}; GLPI_USERNAME must name an existing account."
            ));
        };

        // DATE_FORMAT: date_mod is a DATETIME, which mysql_async will not
        // turn into a String - it panics in FromRow. Text columns may be NULL.
        let note: Option<(String, Option<String>, Option<String>)> = conn
            .exec_first(
                "SELECT DATE_FORMAT(date_mod, '%Y-%m-%d %H:%i'), user_name, new_value \
                 FROM glpi_logs \
                 WHERE itemtype = 'User' AND items_id = ? AND linked_action = 12 \
                 ORDER BY id DESC LIMIT 1",
                (id,),
            )
            .await
            .context("reading glpi_logs")?;
        let note = note
            .map(|(when, who, what)| {
                format!(
                    " GLPI's history: {when}, {}: \u{201c}{}\u{201d}.",
                    who.unwrap_or_default(),
                    what.unwrap_or_default()
                )
            })
            .unwrap_or_default();

        let msg = if is_deleted != 0 {
            format!("GLPI user \u{201c}{name}\u{201d} is in the trash. Restore it in Administration > Users.")
        } else if is_active == 0 {
            format!("GLPI user \u{201c}{name}\u{201d} is disabled. Set Active to Yes in Administration > Users.")
        } else if let (3, Some(dir)) = (authtype, ldap_name.as_deref()) {
            // The intended setup since 2026-12-08 (~/docs/gl-ldap-plan.md,
            // step 12): the account lives in the directory, so the directory
            // password is the one to bring in line. Root may set it over
            // ldapi without a password (/etc/nixos/openldap.nix).
            let dn = user_dn.unwrap_or_else(|| format!("the DN of {name}"));
            format!(
                "GLPI user \u{201c}{name}\u{201d} logs in through the LDAP directory \u{201c}{dir}\u{201d} \
                 as {dn}, and the directory refuses the password in GLPI_PASSWORD. GLPI does not fall \
                 back to a local password for an LDAP account.{note} To fix, set the directory password \
                 to the one in GLPI_PASSWORD: sudo ldappasswd -Q -Y EXTERNAL -H ldapi:/// -T <file with \
                 that password> '{dn}'. Or put the directory password in GLPI_PASSWORD and restart \
                 glpi-inv."
            )
        } else if authtype != 1 {
            let how = match (authtype, ldap_name) {
                (3, Some(dir)) => format!("the LDAP directory \u{201c}{dir}\u{201d}"),
                _ => method_name(authtype).to_string(),
            };
            format!(
                "GLPI user \u{201c}{name}\u{201d} authenticates on {how}, not on GLPI's own database, \
                 and GLPI never falls back to a local password for it: the password in GLPI_PASSWORD \
                 is not accepted there.{note} To fix: Administration > Users, tick {name}, Actions > \
                 Change the authentication method > GLPI internal database, then set its password \
                 to the one in GLPI_PASSWORD."
            )
        } else if has_password.unwrap_or(0) == 0 {
            format!(
                "GLPI user \u{201c}{name}\u{201d} is a local account with no password set.{note} \
                 Set its password to the one in GLPI_PASSWORD."
            )
        } else {
            format!(
                "GLPI user \u{201c}{name}\u{201d} is an active local account, so the password in \
                 GLPI_PASSWORD is what does not match.{note} Set either one to the other."
            )
        };
        Ok(msg)
    }
}

/// " Why: ..." to append to a refused-login error, or "" when there is no
/// database to ask. A failure to read is reported in place of the reason, not
/// swallowed: it is the difference between "no idea" and "could not look".
pub async fn explain(db: Option<&Db>, name: &str) -> String {
    match db {
        None => String::new(),
        Some(db) => match db.login_diagnosis(name).await {
            Ok(why) => format!(" Why: {why}"),
            Err(e) => format!(" (Could not read the account from GLPI's database: {e:#}.)"),
        },
    }
}
