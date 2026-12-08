//! This app's own login, checked against the OpenLDAP directory.
//!
//! OFF unless `GLPI_INV_LDAP_URL` is set: without it every /api path is open,
//! as it always was. With it, every /api path except the four in `OPEN`
//! needs a session cookie, which `POST /api/login` hands out after a
//! successful LDAP bind.
//!
//! HOW A LOGIN IS CHECKED. A simple bind as the user's own DN
//! (`GLPI_INV_LDAP_USER_DN`, `{}` replaced by the name). No service account:
//! the directory's only one, svc-glpi, belongs to GLPI and its password is
//! kept nowhere this app can read. When `GLPI_INV_LDAP_GROUP` is set, the
//! user must also be in that group, read as `memberOf` from their own
//! entry: the directory's ACL lets an entry read itself and nothing else,
//! and the memberof overlay keeps the attribute in step
//! (/etc/nixos/openldap.nix).
//!
//! WHAT IT GUARDS AGAINST, AND WHAT NOT.
//! - An empty password is refused here, before LDAP: a simple bind with an
//!   empty password is an "unauthenticated bind" (RFC 4513 5.1.2), which a
//!   server may answer with success. That would log anyone in as anyone.
//! - The name is restricted to [A-Za-z0-9._-], so it cannot change the DN
//!   it is put into (no commas, equals signs or escapes to get wrong).
//! - A failed login waits FAIL_DELAY before answering. Neither OpenLDAP here
//!   (no ppolicy) nor GLPI has a lockout, so this is the only brake on
//!   guessing.
//! - Sessions live in memory: a restart signs everyone out. They are not
//!   shared between two backends on different ports.
//! - The cookie is not `Secure`, because this listens on plain HTTP on
//!   loopback. Put TLS in front before binding it anywhere wider.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use axum::http::HeaderMap;

pub const COOKIE: &str = "glpi_inv_session";
/// How long a session lasts from login. Not sliding: a working day, then
/// log in again.
pub const TTL: Duration = Duration::from_secs(8 * 3600);
const FAIL_DELAY: Duration = Duration::from_secs(2);
/// Paths that answer without a session: the login itself, the check the
/// frontend makes to decide whether to show the login page, and the health
/// probe the global error bar polls - which must keep telling "backend
/// down" apart from "signed out".
pub const OPEN: [&str; 4] = ["/api/health", "/api/login", "/api/logout", "/api/me"];

pub struct LdapAuth {
    url: String,
    user_dn: String,
    group: Option<String>,
    sessions: Mutex<HashMap<String, (String, Instant)>>,
}

/// Why a login failed, split so the page can say which.
pub enum LoginError {
    /// Wrong name or password, not a member of the group, or a malformed
    /// name. One message for all of them, so the answer does not tell a
    /// guesser which names exist.
    Refused,
    /// The directory could not be asked: down, unreachable, or answering
    /// with something other than success or "invalid credentials".
    Unavailable(anyhow::Error),
}

impl LdapAuth {
    /// None when `url` is None: the login is off.
    pub fn new(url: Option<String>, user_dn: String, group: Option<String>) -> Option<Self> {
        Some(Self {
            url: url?,
            user_dn,
            group,
            sessions: Mutex::new(HashMap::new()),
        })
    }

    pub fn describe(&self) -> String {
        match &self.group {
            Some(g) => format!("{} as {}, member of {g}", self.url, self.user_dn),
            None => format!("{} as {}", self.url, self.user_dn),
        }
    }

    pub async fn check(&self, username: &str, password: &str) -> Result<(), LoginError> {
        let r = self.check_inner(username, password).await;
        if !matches!(r, Ok(())) {
            tokio::time::sleep(FAIL_DELAY).await;
        }
        r
    }

    async fn check_inner(&self, username: &str, password: &str) -> Result<(), LoginError> {
        if !valid_name(username) || password.is_empty() {
            return Err(LoginError::Refused);
        }
        let dn = self.user_dn.replace("{}", username);

        let settings = ldap3::LdapConnSettings::new().set_conn_timeout(Duration::from_secs(5));
        let (conn, mut ldap) = ldap3::LdapConnAsync::with_settings(settings, &self.url)
            .await
            .with_context(|| format!("connecting to {}", self.url))
            .map_err(LoginError::Unavailable)?;
        ldap3::drive!(conn);

        let bind = ldap
            .simple_bind(&dn, password)
            .await
            .context("LDAP bind")
            .map_err(LoginError::Unavailable)?;
        match bind.rc {
            0 => {}
            // invalidCredentials: wrong password, or no such entry.
            49 => return Err(LoginError::Refused),
            rc => {
                return Err(LoginError::Unavailable(anyhow::anyhow!(
                    "LDAP bind answered {rc}: {}",
                    bind.text
                )))
            }
        }

        if let Some(group) = &self.group {
            let (entries, _) = ldap
                .search(&dn, ldap3::Scope::Base, "(objectClass=*)", vec!["memberOf"])
                .await
                .and_then(|r| r.success())
                .context("reading memberOf")
                .map_err(LoginError::Unavailable)?;
            let member = entries.into_iter().any(|e| {
                ldap3::SearchEntry::construct(e)
                    .attrs
                    .iter()
                    .filter(|(k, _)| k.eq_ignore_ascii_case("memberOf"))
                    .flat_map(|(_, v)| v)
                    .any(|g| same_dn(g, group))
            });
            if !member {
                let _ = ldap.unbind().await;
                return Err(LoginError::Refused);
            }
        }
        let _ = ldap.unbind().await;
        Ok(())
    }

    /// A new session for `username`; the token goes into the cookie.
    pub fn start(&self, username: &str) -> Result<String> {
        let mut bytes = [0u8; 32];
        use std::io::Read;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut bytes))
            .context("reading /dev/urandom")?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let mut s = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        s.retain(|_, (_, exp)| *exp > now);
        s.insert(token.clone(), (username.to_string(), now + TTL));
        Ok(token)
    }

    /// The signed-in user for this request, if its cookie names a live session.
    pub fn user(&self, headers: &HeaderMap) -> Option<String> {
        let token = cookie(headers)?;
        let s = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
        s.get(&token)
            .filter(|(_, exp)| *exp > Instant::now())
            .map(|(u, _)| u.clone())
    }

    pub fn end(&self, headers: &HeaderMap) {
        if let Some(token) = cookie(headers) {
            self.sessions
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&token);
        }
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// DNs compared without case or spaces after commas, which is how the same
/// group can come back from the directory and be written in the env file.
fn same_dn(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.split(',')
            .map(|p| p.trim().to_ascii_lowercase())
            .collect::<Vec<_>>()
    };
    norm(a) == norm(b)
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
}

/// The Set-Cookie value for a new session, and for signing out.
pub fn set_cookie(token: &str) -> String {
    format!(
        "{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}",
        TTL.as_secs()
    )
}

pub fn clear_cookie() -> String {
    format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_could_reshape_a_dn_are_refused() {
        assert!(valid_name("pde"));
        assert!(valid_name("j.doe-2_x"));
        for bad in ["", "a,ou=x", "a=b", "a\\2c", "a b", "*", "a)(uid=*"] {
            assert!(!valid_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn dn_comparison_ignores_case_and_spaces() {
        assert!(same_dn(
            "cn=glpi-techs,ou=groups,dc=example,dc=local",
            "CN=glpi-techs, OU=groups, DC=example, DC=local"
        ));
        assert!(!same_dn(
            "cn=glpi-users,ou=groups,dc=example,dc=local",
            "cn=glpi-techs,ou=groups,dc=example,dc=local"
        ));
    }

    #[test]
    fn cookie_is_found_among_others() {
        let mut h = HeaderMap::new();
        h.insert(
            axum::http::header::COOKIE,
            "theme=dark; glpi_inv_session=abc123; x=y".parse().unwrap(),
        );
        assert_eq!(cookie(&h).as_deref(), Some("abc123"));
    }

    #[tokio::test]
    async fn empty_password_never_reaches_ldap() {
        // An unreachable URL: if the check tried to connect, this would be
        // Unavailable, not Refused.
        let a =
            LdapAuth::new(Some("ldap://127.0.0.1:1".into()), "uid={},o=x".into(), None).unwrap();
        assert!(matches!(
            a.check_inner("pde", "").await,
            Err(LoginError::Refused)
        ));
    }
}
