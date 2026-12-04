//! PHP-FPM's pools, as the RUNNING master was configured.
//!
//! Read from /proc and the config file the master was started with, the
//! same way `nginx::process_facts` finds nginx's: the master rewrites its
//! title to `php-fpm: master process (<config>)`, which is world readable
//! where the process itself is not. Not from `glpi.nix`: the repo says what
//! the next rebuild will deploy, and this page is about what is running - a
//! setting in the repo that is missing here has not been deployed yet.
//!
//! WHAT IT CANNOT SEE. Busy versus idle workers, the listen queue and "max
//! children reached" come only from FPM's status page (`pm.status_path`),
//! which no pool here enables. Without it the worker count below is every
//! worker process, busy or idle. Each pool's `env[...]` values are counted
//! and never returned: they can carry credentials.
use serde::Serialize;

/// Settings shown for every pool even when absent, because their absence
/// is the finding.
const WATCHED: &[&str] = &[
    "request_terminate_timeout",
    "pm.max_requests",
    "pm.status_path",
    "request_slowlog_timeout",
];

#[derive(Debug, Serialize, Default)]
pub struct Pools {
    /// Whether a php-fpm master process exists.
    pub running: bool,
    /// The config file the master was started with.
    pub config_path: Option<String>,
    /// Why the config could not be read, when it could not.
    pub config_error: Option<String>,
    pub pools: Vec<Pool>,
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct Pool {
    pub name: String,
    /// Directives in file order, `env[...]` left out.
    pub settings: Vec<(String, String)>,
    /// Directives from `WATCHED` that the pool does not set.
    pub unset: Vec<String>,
    /// How many `env[...]` lines the pool has. Values are not read out.
    pub env_count: usize,
    /// Worker processes right now, busy and idle together.
    pub workers: usize,
    /// Overrides the tuning file asks for, pending the next rebuild until
    /// they match the live value.
    pub wanted: Vec<(String, String)>,
    /// Which settings the Pools tile may change.
    pub editable: Vec<&'static str>,
}

/// The config path out of a master's rewritten title.
fn config_from_title(title: &str) -> Option<String> {
    let rest = title.strip_prefix("php-fpm: master process (")?;
    let path = rest.strip_suffix(')').unwrap_or(rest).trim();
    (!path.is_empty()).then(|| path.to_string())
}

/// Parses FPM's ini-style config into pools. `[global]` is not a pool.
fn parse(text: &str) -> Vec<Pool> {
    let mut pools: Vec<Pool> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if name != "global" {
                pools.push(Pool {
                    name: name.to_string(),
                    ..Default::default()
                });
            } else {
                // Lines after [global] belong to no pool until the next one.
                pools.push(Pool {
                    name: String::new(),
                    ..Default::default()
                });
            }
            continue;
        }
        let Some(pool) = pools.last_mut() else {
            continue;
        };
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        if k.starts_with("env[") {
            pool.env_count += 1;
        } else {
            pool.settings.push((k.to_string(), v.to_string()));
        }
    }
    pools.retain(|p| !p.name.is_empty());
    for p in &mut pools {
        p.unset = WATCHED
            .iter()
            .filter(|w| !p.settings.iter().any(|(k, _)| k == *w))
            .map(|w| w.to_string())
            .collect();
    }
    pools
}

/// One pass over /proc: the master's config path, and workers per pool
/// (their title is `php-fpm: pool <name>`).
fn scan_proc() -> (bool, Option<String>, Vec<(String, usize)>) {
    let mut running = false;
    let mut config = None;
    let mut workers: Vec<(String, usize)> = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return (false, None, workers);
    };
    for entry in entries.flatten() {
        let Ok(raw) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let title = String::from_utf8_lossy(&raw).replace('\0', " ");
        let title = title.trim();
        if title.starts_with("php-fpm: master process") {
            running = true;
            config = config_from_title(title);
        } else if let Some(name) = title.strip_prefix("php-fpm: pool ") {
            let name = name.trim().to_string();
            match workers.iter_mut().find(|(n, _)| *n == name) {
                Some((_, c)) => *c += 1,
                None => workers.push((name, 1)),
            }
        }
    }
    (running, config, workers)
}

pub fn read(wanted: &[(String, String)]) -> Pools {
    let (running, config_path, workers) = scan_proc();
    let mut out = Pools {
        running,
        config_path: config_path.clone(),
        ..Default::default()
    };
    if let Some(path) = config_path {
        match std::fs::read_to_string(&path) {
            Ok(text) => out.pools = parse(&text),
            Err(e) => out.config_error = Some(format!("{path}: {e}")),
        }
    }
    for p in &mut out.pools {
        // Only the pool the tuning file is written for.
        if p.name == super::logout::POOL {
            p.wanted = wanted.to_vec();
            p.editable = EDITABLE.iter().map(|(k, _)| *k).collect();
        }
        p.workers = workers
            .iter()
            .find(|(n, _)| *n == p.name)
            .map(|(_, c)| *c)
            .unwrap_or(0);
    }
    out
}

/// What an editable pool setting accepts.
#[derive(Clone, Copy)]
enum Kind {
    /// A whole number, at least the given minimum.
    Count(u64),
    /// A duration: a whole number with an optional s, m, h or d.
    Duration,
    /// One of a fixed set of words.
    Word(&'static [&'static str]),
    /// An absolute path or URL path of plain characters.
    Path,
}

/// The pool settings the Pools tile may change: process management and
/// request limits. Deliberately NOT user, group, listen or listen.*: a
/// change there cuts nginx off from PHP, and the fix needs a shell.
const EDITABLE: &[(&str, Kind)] = &[
    ("pm", Kind::Word(&["static", "dynamic", "ondemand"])),
    ("pm.max_children", Kind::Count(1)),
    ("pm.start_servers", Kind::Count(1)),
    ("pm.min_spare_servers", Kind::Count(1)),
    ("pm.max_spare_servers", Kind::Count(1)),
    ("pm.max_spawn_rate", Kind::Count(1)),
    ("pm.process_idle_timeout", Kind::Duration),
    ("pm.max_requests", Kind::Count(0)),
    ("pm.status_path", Kind::Path),
    ("request_terminate_timeout", Kind::Duration),
    ("request_slowlog_timeout", Kind::Duration),
    ("slowlog", Kind::Path),
    ("catch_workers_output", Kind::Word(&["yes", "no"])),
];

pub fn editable(name: &str) -> bool {
    EDITABLE.iter().any(|(k, _)| *k == name)
}

/// Checks one value, canonicalised (trimmed).
fn check_value(name: &str, value: &str) -> Result<String, String> {
    let Some((_, kind)) = EDITABLE.iter().find(|(k, _)| *k == name) else {
        return Err(format!(
            "{name} cannot be changed from here. Only process management and request limits \
             can: changing user, group or listen would cut nginx off from PHP."
        ));
    };
    let v = value.trim();
    let ok = match kind {
        Kind::Count(min) => {
            v.parse::<u64>().is_ok_and(|n| n >= *min) && v.bytes().all(|b| b.is_ascii_digit())
        }
        Kind::Duration => {
            let digits = v.trim_end_matches(['s', 'm', 'h', 'd']);
            !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && v.len() - digits.len() <= 1
        }
        Kind::Word(words) => words.contains(&v),
        Kind::Path => {
            v.starts_with('/')
                && v.len() <= 200
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        }
    };
    if ok {
        Ok(v.to_string())
    } else {
        Err(match kind {
            Kind::Count(min) => format!("{name} takes a whole number of at least {min}."),
            Kind::Duration => format!(
                "{name} takes a number of seconds, or a number with s, m, h or d, such as 3600s."
            ),
            Kind::Word(words) => format!("{name} takes one of: {}.", words.join(", ")),
            Kind::Path => {
                format!("{name} takes a path starting with /, of letters, digits and / . _ -.")
            }
        })
    }
}

/// Checks a change against PHP-FPM's own startup rules (fpm_conf.c), on the
/// pool as it would be after the rebuild: `live` overlaid with `wanted`
/// overlaid with this one change. A combination FPM refuses would leave the
/// pool - and GLPI - down after the rebuild, so it is refused here instead.
/// Returns the canonical value.
pub fn check(
    name: &str,
    value: &str,
    live: &[(String, String)],
    wanted: &[(String, String)],
) -> Result<String, String> {
    let v = check_value(name, value)?;
    let mut eff: std::collections::BTreeMap<String, String> = live.iter().cloned().collect();
    eff.extend(wanted.iter().cloned());
    eff.insert(name.to_string(), v.clone());
    let num = |k: &str| eff.get(k).and_then(|x| x.parse::<u64>().ok());
    let pm = eff.get("pm").map(String::as_str).unwrap_or("dynamic");
    let max = num("pm.max_children").unwrap_or(0);
    if max == 0 {
        return Err("pm.max_children must be at least 1.".into());
    }
    if pm == "dynamic" {
        let (Some(min_s), Some(max_s)) = (num("pm.min_spare_servers"), num("pm.max_spare_servers"))
        else {
            return Err("With pm = dynamic, pm.min_spare_servers and pm.max_spare_servers must both be set.".into());
        };
        if min_s > max_s {
            return Err(format!(
                "pm.min_spare_servers ({min_s}) must not be above pm.max_spare_servers ({max_s})."
            ));
        }
        if max_s > max {
            return Err(format!(
                "pm.max_spare_servers ({max_s}) must not be above pm.max_children ({max})."
            ));
        }
        if let Some(start) = num("pm.start_servers") {
            if start < min_s || start > max_s {
                return Err(format!(
                    "pm.start_servers ({start}) must be between pm.min_spare_servers ({min_s}) and \
                     pm.max_spare_servers ({max_s})."
                ));
            }
        }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live() -> Vec<(String, String)> {
        [
            ("pm", "dynamic"),
            ("pm.max_children", "32"),
            ("pm.start_servers", "2"),
            ("pm.min_spare_servers", "2"),
            ("pm.max_spare_servers", "4"),
            ("user", "glpi"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
    }

    #[test]
    fn values_and_combinations_fpm_would_refuse_are_refused() {
        assert_eq!(
            check("pm.max_children", " 40 ", &live(), &[]).unwrap(),
            "40"
        );
        assert_eq!(
            check("request_terminate_timeout", "3600s", &live(), &[]).unwrap(),
            "3600s"
        );
        assert!(check("user", "root", &live(), &[]).is_err());
        assert!(check("pm.max_children", "0", &live(), &[]).is_err());
        assert!(
            check("pm.max_children", "3", &live(), &[]).is_err(),
            "below max_spare 4"
        );
        assert!(
            check("pm.start_servers", "9", &live(), &[]).is_err(),
            "above max_spare 4"
        );
        assert!(check("pm", "lazy", &live(), &[]).is_err());
        assert!(check("pm.status_path", "/status\"; x", &live(), &[]).is_err());
        assert!(check("request_terminate_timeout", "1h30m", &live(), &[]).is_err());
        // A pending change counts: max_spare already raised to 10 in the file.
        let wanted = vec![("pm.max_spare_servers".to_string(), "10".to_string())];
        assert!(check("pm.start_servers", "8", &live(), &wanted).is_ok());
        assert_eq!(check("pm", "static", &live(), &[]).unwrap(), "static");
    }

    #[test]
    fn title_gives_the_config_path() {
        assert_eq!(
            config_from_title("php-fpm: master process (/nix/store/x-phpfpm-glpi.conf)"),
            Some("/nix/store/x-phpfpm-glpi.conf".to_string())
        );
        assert_eq!(config_from_title("php-fpm: pool glpi"), None);
    }

    // The shape NixOS generates, env values included so the test proves
    // they are not returned.
    #[test]
    fn parses_pools_and_hides_env() {
        let text = "[global]\ndaemonize = no\n\n[glpi]\nenv[SECRET] = hunter2\n\
                    pm = dynamic\npm.max_children = 32\nrequest_terminate_timeout = 3600s\n";
        let pools = parse(text);
        assert_eq!(pools.len(), 1);
        let p = &pools[0];
        assert_eq!(p.name, "glpi");
        assert_eq!(p.env_count, 1);
        assert!(p
            .settings
            .iter()
            .all(|(k, v)| !k.starts_with("env[") && v != "hunter2"));
        assert!(p
            .settings
            .contains(&("pm.max_children".into(), "32".into())));
        assert!(!p.unset.contains(&"request_terminate_timeout".to_string()));
        assert!(p.unset.contains(&"pm.status_path".to_string()));
        assert!(!p.settings.iter().any(|(k, _)| k == "daemonize"));
    }
}
