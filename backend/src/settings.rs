//! Every setting this backend reads, in one table, and where values come from.
//!
//! Installer plan 2.7a (`~/docs/gl-installer-plan.md`). Two jobs:
//!
//! 1. **The registry.** `SETTINGS` names every `GLPI_*` variable the backend
//!    reads, with its default, a one-line description, whether it is a
//!    secret, and which hosts it means anything on. The env-file template
//!    every installer ships is rendered from it (`print-env-template`), so a
//!    new flag reaches every installer by being added here. A test fails if
//!    any `env::var("GLPI_...")` appears outside this file, and if an entry
//!    here is read nowhere.
//!
//! 2. **The env file.** A Windows service has no `EnvironmentFile=`, so the
//!    binary reads the file itself (plan 2.2). Real environment variables win
//!    over the file, so the systemd unit's `EnvironmentFile=` - which loads
//!    the same file into the environment - changes nothing about what wins.
//!
//! Secrets stay where CLAUDE.md puts them: in the environment or in this file
//! outside the repo and the store. Nothing here ever logs a value.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};

/// Which hosts a setting means anything on. Used to leave Linux-only keys
/// out of the Windows template; reading one on the wrong host is harmless,
/// the route it feeds answers 501 there (platform.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    /// Linux with systemd: scripts, systemctl.
    Linux,
    /// NixOS only: writes `.nix` files `/etc/nixos` imports.
    NixOs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Must be set; the template carries it uncommented and empty.
    Required,
    /// A write permission. Off unless `1/true/yes/on` (config::permits).
    Flag,
    /// Anything else, optional.
    Value,
}

#[derive(Debug)]
pub struct Setting {
    pub name: &'static str,
    pub kind: Kind,
    /// What the backend uses when unset, as the template shows it.
    pub default: Option<&'static str>,
    pub secret: bool,
    pub scope: Scope,
    pub help: &'static str,
    /// An older name still accepted, with a warning, for one release.
    pub renamed_from: Option<&'static str>,
}

const fn s(
    name: &'static str,
    kind: Kind,
    default: Option<&'static str>,
    scope: Scope,
    help: &'static str,
) -> Setting {
    Setting {
        name,
        kind,
        default,
        secret: false,
        scope,
        help,
        renamed_from: None,
    }
}

const fn secret(name: &'static str, help: &'static str) -> Setting {
    Setting {
        name,
        kind: Kind::Required,
        default: None,
        secret: true,
        scope: Scope::All,
        help,
        renamed_from: None,
    }
}

use Kind::*;
use Scope::*;

/// The registry. Grouped as the template prints it.
pub static SETTINGS: &[Setting] = &[
    // --- GLPI connection
    s("GLPI_URL", Value, Some("http://localhost:8080"), All,
      "GLPI's base URL, without /api.php."),
    s("GLPI_CA_FILE", Value, None, All,
      "PEM file of extra trusted CA(s) for GLPI's HTTPS, e.g. a self-signed GLPI's cert.pem."),
    secret("GLPI_CLIENT_ID", "OAuth client created in GLPI (Setup > OAuth clients)."),
    secret("GLPI_CLIENT_SECRET", "That client's secret."),
    secret("GLPI_USERNAME", "GLPI user the API acts as; use a read-only service account."),
    secret("GLPI_PASSWORD", "That user's password."),
    // --- GLPI's database (optional)
    Setting { secret: true, ..s("GLPI_DB_URL", Value, None, All,
      "Direct read of GLPI's MariaDB. mysql://user@localhost/glpi?socket=/run/mysqld/mysqld.sock (socket login) or mysql://user:pass@host:3306/glpi?require_ssl=true (TCP).") },
    s("GLPI_DB_CA_FILE", Value, None, All,
      "PEM CA for MariaDB's TLS certificate; turns TLS on for a TCP GLPI_DB_URL."),
    s("GLPI_INV_DB_INSECURE", Flag, None, All,
      "Allow a non-loopback TCP GLPI_DB_URL without TLS. Password and rows cross the network in clear."),
    s("GLPI_INV_SAMPLER", Flag, None, All,
      "History sampler. On: creates schema glpi_inv, one EVENT, runs SET GLOBAL event_scheduler=ON, and records PHP timings."),
    s("GLPI_INV_PHP_SAMPLE_SECONDS", Value, Some("60"), All,
      "Seconds between PHP timing samples (min 10, 0 = off). Needs GLPI_INV_SAMPLER."),
    s("GLPI_INV_INIT_FILE", Value, None, All,
      "File MariaDB replays at startup (init-file), for Persist on the variables pages."),
    s("GLPI_INV_LOG_DIR", Value, None, All,
      "GLPI's log directory (GLPI_LOG_DIR), for the Logs page."),
    // --- this service
    s("GLPI_INV_BIND", Value, Some("127.0.0.1:3200"), All,
      "Listen address. Keep loopback unless TLS is in front: the session cookie is not Secure."),
    s("GLPI_INV_STATIC_DIR", Value, None, All,
      "Web bundle directory. Default: found beside the binary."),
    s("RUST_LOG", Value, Some("glpi_inv_backend=info,tower_http=warn"), All,
      "Log filter (tracing EnvFilter syntax)."),
    s("GLPI_INV_LDAP_URL", Value, None, All,
      "This app's own login against LDAP, e.g. ldap://127.0.0.1:389. Unset = no login."),
    s("GLPI_INV_LDAP_USER_DN", Value, Some("uid={},ou=people,dc=example,dc=local"), All,
      "DN to bind as; {} is the typed name."),
    s("GLPI_INV_LDAP_GROUP", Value, None, All,
      "Only members of this group may sign in."),
    // --- rules
    s("GLPI_INV_RULE_STALE_AGENT_STATE", Value, None, All,
      "glpi_states.id the stale-agent rule sets. Unset = the rule cannot be applied."),
    s("GLPI_INV_RULE_STALE_AGENT_DAYS", Value, Some("7"), All,
      "Days of silence before the stale-agent rule matches."),
    // --- write flags, all off by default (docs/claude/writes.md)
    s("GLPI_INV_INNODB_WRITES", Flag, None, All, "InnoDB panel may SET GLOBAL."),
    s("GLPI_INV_VARIABLE_WRITES", Flag, None, All, "Variables pages may SET GLOBAL any dynamic variable."),
    s("GLPI_INV_REPORT_WRITES", Flag, None, All, "Report builder may save definitions (swcat plugin table)."),
    s("GLPI_INV_SQL_REPORT_WRITES", Flag, None, All, "Saved SQL reports may be created, changed, deleted."),
    s("GLPI_INV_RULE_RUNNER_WRITES", Flag, None, All, "Rule runner may change GLPI asset data through the API."),
    s("GLPI_INV_SWCAT_SETTINGS_WRITES", Flag, None, All, "swcat plugin settings (status-restore hook) may be written."),
    s("GLPI_INV_TRIGGER_WRITES", Flag, None, All, "Trigger maker may create, switch and delete triggers (swcat plugin rows)."),
    s("GLPI_INV_TRIGGER_TESTS", Flag, None, All, "Trigger maker may test a trigger: adds, changes and purges a test item in GLPI."),
    s("GLPI_INV_SERVICE_RESTART", Flag, None, Linux, "Home page may restart glpi-inv.service."),
    s("GLPI_INV_DB_RESTART", Flag, None, Linux, "Maria page may run db-restart.sh (asks polkit)."),
    s("GLPI_INV_TEST_DB_COPY", Flag, None, Linux, "Copy GLPI's database to the test server (port 3307)."),
    s("GLPI_INV_DB_SCRIPT", Value, None, Linux, "db-restart.sh location. Default: beside the binary."),
    s("GLPI_INV_COPY_SCRIPT", Value, None, Linux, "db-copy-test.sh location. Default: beside the binary."),
    // --- NixOS tuning files
    s("GLPI_INV_NGINX_TUNING", Value, None, NixOs, ".nix file the nginx page writes; must be imported by /etc/nixos and git-added."),
    s("GLPI_INV_NGINX_WRITES", Flag, None, NixOs, "nginx page may write that file."),
    s("GLPI_INV_PHP_TUNING", Value, None, NixOs, ".nix file the Logout tile and PHP pages write."),
    s("GLPI_INV_PHP_WRITES", Flag, None, NixOs, "Logout tile may write session settings."),
    s("GLPI_INV_PHP_INI_WRITES", Flag, None, NixOs, "PHP page may write other php.ini settings."),
    s("GLPI_INV_FPM_WRITES", Flag, None, NixOs, "Pools tile may override PHP-FPM pool settings."),
];

/// Read before anything else and from the environment only: it says where
/// the file is, so it cannot come from the file.
pub const ENV_FILE_VAR: &str = "GLPI_INV_ENV_FILE";

static FILE: OnceLock<EnvFile> = OnceLock::new();

#[derive(Debug, Default)]
struct EnvFile {
    path: Option<PathBuf>,
    values: HashMap<String, String>,
}

pub fn lookup(name: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|s| s.name == name)
}

/// The value of a registered setting: the environment, then the env file,
/// then a `renamed_from` name in either. Empty counts as set; callers that
/// treat blank as unset already filter it.
///
/// Reading a name not in `SETTINGS` is a bug, caught in debug builds and by
/// the registry tests.
pub fn var(name: &str) -> Option<String> {
    let setting = lookup(name);
    debug_assert!(setting.is_some(), "{name} is not in settings::SETTINGS");
    raw(name).or_else(|| setting.and_then(|s| s.renamed_from).and_then(raw))
}

fn raw(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .or_else(|| FILE.get().and_then(|f| f.values.get(name).cloned()))
}

/// What `load` found, for main to log once tracing is up. Logging cannot
/// happen here: RUST_LOG itself may come from the file.
#[derive(Debug, Default)]
pub struct Loaded {
    pub path: Option<PathBuf>,
    pub warnings: Vec<String>,
}

/// Find and read the env file, once, before anything reads a setting.
///
/// `explicit` is `--config`. It, or `GLPI_INV_ENV_FILE`, must exist when
/// given; the default locations are only tried. No file at all is fine: the
/// environment alone is how the systemd unit has always run this.
pub fn load(explicit: Option<&Path>) -> Result<Loaded> {
    let named = explicit
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os(ENV_FILE_VAR).map(PathBuf::from));
    let path = match named {
        Some(p) => {
            if !p.is_file() {
                bail!("config file {} does not exist", p.display());
            }
            Some(p)
        }
        None => default_locations().into_iter().find(|p| p.is_file()),
    };

    let mut loaded = Loaded {
        path: path.clone(),
        warnings: Vec::new(),
    };
    let mut values = HashMap::new();
    if let Some(p) = &path {
        refuse_world_readable(p)?;
        let text =
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
        let (v, w) = parse(&text);
        values = v;
        loaded
            .warnings
            .extend(w.into_iter().map(|m| format!("{}: {m}", p.display())));
    }
    loaded.warnings.extend(unknown_keys(
        values.keys().map(String::as_str),
        std::env::vars().map(|(k, _)| k),
    ));
    loaded.warnings.extend(renamed_in_use(|n| {
        std::env::var_os(n).is_some() || values.contains_key(n)
    }));
    let _ = FILE.set(EnvFile { path, values });
    Ok(loaded)
}

/// The file in use, if any, for the Status page and `check-config`.
pub fn file_path() -> Option<&'static Path> {
    FILE.get().and_then(|f| f.path.as_deref())
}

/// System first, then the user's, then Windows'. A system service has no
/// HOME worth trusting, and on this laptop only the user file exists.
fn default_locations() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if cfg!(unix) {
        v.push(PathBuf::from("/etc/glpi-inv/env"));
        let xdg = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")));
        if let Some(d) = xdg {
            v.push(d.join("glpi-inv/env"));
        }
    }
    if cfg!(windows) {
        if let Some(d) = std::env::var_os("ProgramData") {
            v.push(Path::new(&d).join("glpi-inv").join("env"));
        }
    }
    v
}

/// The file holds credentials. Group-readable is allowed - packages ship it
/// 0640 root:glpi-inv - world-readable is not.
#[cfg(unix)]
fn refuse_world_readable(p: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(p)
        .with_context(|| format!("reading the mode of {}", p.display()))?
        .permissions()
        .mode();
    if mode & 0o004 != 0 {
        bail!(
            "{} is readable by every user on this machine and holds credentials. \
             Run: chmod o-rwx {}",
            p.display(),
            p.display()
        );
    }
    Ok(())
}

#[cfg(not(unix))]
fn refuse_world_readable(_: &Path) -> Result<()> {
    // Windows: the MSI sets the ACL; a mode bit check has nothing to check.
    Ok(())
}

/// `KEY=VALUE` lines, as systemd's EnvironmentFile= reads them closely
/// enough for this file: `#` comments, blank lines, an optional `export `,
/// one pair of matching outer quotes stripped. No `$` expansion - a value is
/// taken literally, which is what a password needs.
///
/// A malformed line is a warning naming its NUMBER only: the line may be a
/// password with the `=` forgotten.
fn parse(text: &str) -> (HashMap<String, String>, Vec<String>) {
    let mut values = HashMap::new();
    let mut warnings = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else {
            warnings.push(format!("line {}: not KEY=VALUE, ignored", i + 1));
            continue;
        };
        let k = k.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            warnings.push(format!("line {}: not a variable name, ignored", i + 1));
            continue;
        }
        let v = v.trim();
        let v = ['"', '\'']
            .iter()
            .find_map(|q| {
                v.strip_prefix(*q)
                    .and_then(|r| r.strip_suffix(*q))
                    .filter(|_| v.len() >= 2)
            })
            .unwrap_or(v);
        values.insert(k.to_string(), v.to_string());
    }
    (values, warnings)
}

/// Keys that look like ours but are not in the registry: a typo, or a
/// setting removed since. Only `GLPI_` names from the environment - it holds
/// everything else on the machine too - but every key in the file.
fn unknown_keys<'a>(
    file: impl Iterator<Item = &'a str>,
    env: impl Iterator<Item = String>,
) -> Vec<String> {
    let known = |k: &str| {
        k == ENV_FILE_VAR
            || SETTINGS
                .iter()
                .any(|s| s.name == k || s.renamed_from == Some(k))
    };
    let mut out: Vec<String> = file
        .map(str::to_string)
        .chain(env.filter(|k| k.starts_with("GLPI_")))
        .filter(|k| !known(k))
        .collect();
    out.sort();
    out.dedup();
    out.into_iter()
        .map(|k| format!("{k} is not a setting this version reads - a typo, or removed. Ignored."))
        .collect()
}

fn renamed_in_use(is_set: impl Fn(&str) -> bool) -> Vec<String> {
    SETTINGS
        .iter()
        .filter_map(|s| s.renamed_from.map(|old| (old, s.name)))
        .filter(|(old, new)| is_set(old) && !is_set(new))
        .map(|(old, new)| {
            format!("{old} is now called {new}; the old name still works for this release.")
        })
        .collect()
}

/// The env file every installer ships (`print-env-template`). Secrets and
/// required keys uncommented and empty; everything else commented out at
/// its default, so the file documents itself and sets nothing.
pub fn template(windows: bool) -> String {
    let mut out = String::from(
        "# glpi-inv settings. Generated by `glpi-inv-backend print-env-template`.\n\
         # Real environment variables override this file. Keep it private:\n\
         # it holds credentials (Linux refuses to start if it is world-readable).\n",
    );
    let mut last_scope = None;
    for s in SETTINGS {
        if windows && s.scope != All {
            continue;
        }
        if last_scope != Some(s.scope) {
            match s.scope {
                Linux => out.push_str("\n# --- Linux (systemd) only\n"),
                NixOs => out.push_str("\n# --- NixOS only\n"),
                All => {}
            }
            last_scope = Some(s.scope);
        }
        out.push('\n');
        out.push_str(&format!("# {}\n", s.help));
        match (s.kind, s.default) {
            (Required, _) => out.push_str(&format!("{}=\n", s.name)),
            (Flag, _) => out.push_str(&format!("#{}=1\n", s.name)),
            (Value, Some(d)) => out.push_str(&format!("#{}={d}\n", s.name)),
            (Value, None) => out.push_str(&format!("#{}=\n", s.name)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> Vec<(PathBuf, String)> {
        fn walk(d: &Path, out: &mut Vec<(PathBuf, String)>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push((p.clone(), std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        let mut v = Vec::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut v);
        v
    }

    /// Plan 2.7a's gate: a setting read behind the registry's back never
    /// reaches the template, so no installer would ever mention it.
    #[test]
    fn settings_registry_is_complete() {
        let mut stray = Vec::new();
        for (p, text) in sources() {
            if p.ends_with("settings.rs") {
                continue;
            }
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if code.contains("env::var(\"GLPI") || code.contains("env::var_os(\"GLPI") {
                    stray.push(format!("{}:{}", p.display(), i + 1));
                }
            }
        }
        assert!(
            stray.is_empty(),
            "read through settings::var, and register in SETTINGS: {stray:?}"
        );
    }

    /// The other direction: an entry nothing reads is a template line that
    /// configures nothing.
    #[test]
    fn every_registered_setting_is_read_somewhere() {
        let all: String = sources()
            .into_iter()
            .filter(|(p, _)| !p.ends_with("settings.rs"))
            .map(|(_, t)| t)
            .collect();
        let unread: Vec<_> = SETTINGS
            .iter()
            .filter(|s| {
                !all.contains(&format!("var(\"{}\")", s.name))
                    && !all.contains(&format!("enabled(\"{}\")", s.name))
            })
            .map(|s| s.name)
            .collect();
        assert!(unread.is_empty(), "registered but never read: {unread:?}");
    }

    #[test]
    fn names_are_unique() {
        let mut names: Vec<_> = SETTINGS.iter().map(|s| s.name).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(n, names.len());
    }

    #[test]
    fn the_file_parses_like_systemd_reads_it() {
        let (v, w) = parse(
            "# comment\n\nGLPI_URL=http://x\nexport GLPI_USERNAME = inv \n\
             GLPI_PASSWORD=\"p#a$s=s\"\nGLPI_CLIENT_ID='id'\nGLPI_CLIENT_SECRET=\"\n",
        );
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(v["GLPI_URL"], "http://x");
        assert_eq!(v["GLPI_USERNAME"], "inv");
        assert_eq!(v["GLPI_PASSWORD"], "p#a$s=s");
        assert_eq!(v["GLPI_CLIENT_ID"], "id");
        // A lone quote is a value, not an empty pair of quotes.
        assert_eq!(v["GLPI_CLIENT_SECRET"], "\"");
    }

    /// A line without `=` may be a password; the warning must not echo it.
    #[test]
    fn a_malformed_line_is_reported_by_number_only() {
        let (v, w) = parse("GLPI_URL=x\nhunter2\n");
        assert_eq!(v.len(), 1);
        assert_eq!(w, vec!["line 2: not KEY=VALUE, ignored".to_string()]);
    }

    #[test]
    fn unknown_keys_are_named_and_known_ones_are_not() {
        let w = unknown_keys(
            ["GLPI_URL", "GLPI_INV_SAMPLR", "SOMETHING"].into_iter(),
            [
                "GLPI_INV_BIND".to_string(),
                "HOME".to_string(),
                "GLPI_OLD".to_string(),
            ]
            .into_iter(),
        );
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w.iter().any(|m| m.starts_with("GLPI_INV_SAMPLR ")));
        assert!(w.iter().any(|m| m.starts_with("SOMETHING ")));
        assert!(w.iter().any(|m| m.starts_with("GLPI_OLD ")));
    }

    #[test]
    fn the_windows_template_leaves_out_host_specific_keys() {
        let w = template(true);
        let l = template(false);
        assert!(!w.contains("GLPI_INV_DB_RESTART"));
        assert!(!w.contains("GLPI_INV_PHP_TUNING"));
        assert!(l.contains("#GLPI_INV_DB_RESTART=1"));
        assert!(l.contains("#GLPI_INV_PHP_TUNING="));
    }

    /// Secrets are required and empty; nothing in the template switches a
    /// write on or carries a value that could be a credential.
    #[test]
    fn the_template_sets_nothing_but_empty_required_keys() {
        for line in template(false).lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line.split_once('=').unwrap();
            assert_eq!(v, "", "{k} has a value in the template");
            assert_eq!(lookup(k).unwrap().kind, Required, "{k}");
        }
    }

    #[test]
    fn every_flag_is_off_in_the_template() {
        for s in SETTINGS.iter().filter(|s| s.kind == Flag) {
            assert!(
                template(false).contains(&format!("#{}=1", s.name)),
                "{}",
                s.name
            );
        }
    }
}
