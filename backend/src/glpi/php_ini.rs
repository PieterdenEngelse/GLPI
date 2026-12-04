//! Every php.ini setting of the GLPI pool, read live, and which of them this
//! app may change.
//!
//! READ BY RUNNING THE POOL'S OWN PHP. `systemctl show phpfpm-<POOL>` gives
//! the php-fpm binary and the `-c` ini it was started with; the `php` CLI
//! beside that binary, pointed at the same ini, scans the same directory and
//! loads the same extensions, so `ini_get_all()` there is what the pool sees.
//! Two exceptions, both handled below:
//!
//! - **The CLI forces six settings** (`CLI_FORCED`) over every ini file, so
//!   for those the value is read out of the ini files instead, falling back
//!   to PHP's built-in default.
//! - **Pool-level `php_value` / `php_admin_value`** would not show up. No
//!   pool here uses them: glpi.nix sets php.ini content, not pool directives.
//!
//! WHO OWNS A SETTING, decided live rather than hardcoded:
//! - set in the SCANNED ini (`php.buildEnv { extraConfig }` in glpi.nix):
//!   loaded after the tuning file and wins, so not writable here - see
//!   docs/claude/php-tuning.md for the measurement;
//! - one of the Logout tile's settings: written there, under its own flag;
//! - `PHP_INI_USER` only (access 1): php.ini cannot set it at all;
//! - anything else: writable into the tuning file, under
//!   `GLPI_INV_PHP_INI_WRITES`, applied by `nixos-rebuild switch`.
use anyhow::{anyhow, Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Duration;

/// Settings the CLI SAPI forces over php.ini (`HARDCODED_INI` in
/// sapi/cli/php_cli.c), with PHP's built-in default - what PHP-FPM uses when
/// no ini file sets them.
const CLI_FORCED: &[(&str, &str)] = &[
    ("html_errors", "1"),
    ("register_argc_argv", "1"),
    ("implicit_flush", "0"),
    ("output_buffering", "0"),
    ("max_execution_time", "30"),
    ("max_input_time", "-1"),
];

const SYSTEMCTL: &str = "/run/current-system/sw/bin/systemctl";

#[derive(Debug, Serialize, Clone)]
pub struct IniSetting {
    pub name: String,
    /// PHP's access bitmask: 1 USER, 2 PERDIR, 4 SYSTEM, 7 ALL.
    pub access: u8,
    /// What the pool uses now.
    pub value: String,
    /// True for the six the CLI forces: `value` came from the ini files or
    /// PHP's default, not from `ini_get_all()`.
    pub from_files: bool,
    /// "pool" (writable here), "package", "logout" or "user-only".
    pub owner: &'static str,
    /// What the tuning file asks for, when it sets this. Differs from
    /// `value` until the next rebuild.
    pub wanted: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct IniReport {
    pub php_version: Option<String>,
    pub loaded_ini: Option<String>,
    pub scanned_ini: Vec<String>,
    pub settings: Vec<IniSetting>,
}

/// The pool's php-fpm binary and `-c` ini, from its unit's ExecStart.
fn locate() -> Result<(String, String)> {
    let out = std::process::Command::new(SYSTEMCTL)
        .args([
            "show",
            &format!("phpfpm-{}.service", super::logout::POOL),
            "-p",
            "ExecStart",
            "--value",
        ])
        .output()
        .context("running systemctl show")?;
    let text = String::from_utf8_lossy(&out.stdout);
    parse_exec_start(&text).ok_or_else(|| anyhow!("no php-fpm ExecStart with -c in: {text}"))
}

fn parse_exec_start(text: &str) -> Option<(String, String)> {
    let argv = text.split("argv[]=").nth(1)?.split(" ;").next()?;
    let mut parts = argv.split_whitespace();
    let fpm = parts.next()?.to_string();
    let args: Vec<&str> = parts.collect();
    let ini = args
        .iter()
        .position(|a| *a == "-c")
        .and_then(|i| args.get(i + 1))?
        .to_string();
    Some((fpm, ini))
}

/// Last `key = value` for `key` in php.ini text, quotes stripped.
fn ini_value(text: &str, key: &str) -> Option<String> {
    let mut found = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(v);
            found = Some(v.to_string());
        }
    }
    found
}

/// Keys a php.ini text assigns, `extension` lines left out.
fn ini_keys(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with(';') && !l.starts_with('['))
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim().to_string()))
        .filter(|k| !k.is_empty() && k != "extension" && k != "zend_extension")
        .collect()
}

#[derive(serde::Deserialize)]
struct PhpOut {
    version: String,
    loaded: String,
    scanned: String,
    all: BTreeMap<String, PhpEntry>,
}

#[derive(serde::Deserialize)]
struct PhpEntry {
    local_value: Option<String>,
    access: u8,
}

pub async fn read(wanted: &[(String, String)]) -> Result<IniReport> {
    let (fpm, ini) = tokio::task::spawn_blocking(locate)
        .await
        .context("locating php-fpm")??;
    let php = fpm
        .strip_suffix("-fpm")
        .ok_or_else(|| anyhow!("{fpm} does not end in php-fpm"))?
        .to_string();

    let script =
        "echo json_encode(['version'=>PHP_VERSION,'loaded'=>(string)php_ini_loaded_file(),\
                  'scanned'=>(string)php_ini_scanned_files(),'all'=>ini_get_all(null,true)]);";
    let out = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::process::Command::new(&php)
            .args(["-c", &ini, "-r", script])
            .output(),
    )
    .await
    .context("php did not answer in 10s")?
    .with_context(|| format!("running {php}"))?;
    let parsed: PhpOut = serde_json::from_slice(&out.stdout).with_context(|| {
        format!(
            "php's output was not the expected JSON: {}",
            String::from_utf8_lossy(&out.stdout)
                .chars()
                .take(300)
                .collect::<String>()
        )
    })?;

    let scanned: Vec<String> = parsed
        .scanned
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let loaded_text = std::fs::read_to_string(&parsed.loaded).unwrap_or_default();
    let scanned_texts: Vec<String> = scanned
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap_or_default())
        .collect();
    let package_keys: Vec<String> = scanned_texts.iter().flat_map(|t| ini_keys(t)).collect();

    let logout_keys: Vec<&str> = super::logout::SETTINGS.iter().map(|s| s.name).collect();

    let settings = parsed
        .all
        .into_iter()
        .map(|(name, e)| {
            let forced = CLI_FORCED.iter().find(|(k, _)| *k == name);
            let value = match forced {
                Some((k, default)) => std::iter::once(loaded_text.as_str())
                    .chain(scanned_texts.iter().map(String::as_str))
                    .filter_map(|t| ini_value(t, k))
                    .next_back()
                    .unwrap_or_else(|| default.to_string()),
                None => e.local_value.unwrap_or_default(),
            };
            let owner = if e.access == 1 {
                "user-only"
            } else if logout_keys.contains(&name.as_str()) {
                "logout"
            } else if package_keys.contains(&name) {
                "package"
            } else {
                "pool"
            };
            IniSetting {
                wanted: wanted
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| v.clone()),
                from_files: forced.is_some(),
                access: e.access,
                owner,
                value,
                name,
            }
        })
        .collect();

    Ok(IniReport {
        php_version: Some(parsed.version),
        loaded_ini: Some(parsed.loaded),
        scanned_ini: scanned,
        settings,
    })
}

/// Whether a value may go into the tuning file, canonicalised (trimmed).
///
/// It lands inside a Nix indented string and then in a php.ini line that
/// PHP-FPM parses, so the refusals are about those two grammars, not about
/// what the setting means - PHP itself rejects a bad value at startup, and
/// says so in the journal:
/// - control characters, including newlines: a second line would be a
///   second setting;
/// - `''` ends the Nix string, and `${` starts an interpolation;
/// - `;` starts a php.ini comment unless the whole value is double-quoted.
pub fn check_value(value: &str) -> Result<String, String> {
    let v = value.trim();
    if v.is_empty() {
        return Err("A value is needed. To remove the setting, clear it instead.".into());
    }
    if v.len() > 255 {
        return Err("Longer than 255 characters.".into());
    }
    if v.chars().any(char::is_control) {
        return Err("Control characters, including line breaks, are not allowed.".into());
    }
    if v.contains("''") || v.contains("${") {
        return Err("'' and ${ are not allowed: they would break the Nix file.".into());
    }
    let quoted = v.len() >= 2 && v.starts_with('"') && v.ends_with('"');
    if v.contains(';') && !quoted {
        return Err("A ; starts a php.ini comment. Put the whole value in double quotes.".into());
    }
    if quoted && v[1..v.len() - 1].contains('"') {
        return Err("A double quote inside a quoted value is not allowed.".into());
    }
    Ok(v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_start_gives_binary_and_ini() {
        let t = "{ path=/nix/store/a/bin/php-fpm ; argv[]=/nix/store/a/bin/php-fpm -y \
                 /nix/store/b-phpfpm-glpi.conf -c /nix/store/c-php.ini ; ignore_errors=no }";
        assert_eq!(
            parse_exec_start(t),
            Some((
                "/nix/store/a/bin/php-fpm".to_string(),
                "/nix/store/c-php.ini".to_string()
            ))
        );
    }

    #[test]
    fn last_assignment_wins_and_comments_are_skipped() {
        let t = "max_execution_time = 30\n;max_execution_time = 5\nmax_execution_time = 600\n";
        assert_eq!(ini_value(t, "max_execution_time").as_deref(), Some("600"));
        assert_eq!(
            ini_keys("extension=a.so\nmemory_limit = 1G\n; x = 1\n"),
            vec!["memory_limit"]
        );
    }

    #[test]
    fn values_that_would_break_the_files_are_refused() {
        assert_eq!(check_value(" 512M ").unwrap(), "512M");
        assert!(check_value("1\nmemory_limit = 9G").is_err());
        assert!(check_value("a''b").is_err());
        assert!(check_value("${x}").is_err());
        assert!(check_value("a;b").is_err());
        assert_eq!(check_value("\"N;/tmp\"").unwrap(), "\"N;/tmp\"");
        assert!(check_value("\"a\"b\"").is_err());
        assert!(check_value("").is_err());
    }
}
