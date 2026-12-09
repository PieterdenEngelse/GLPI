//! What this host can do, decided once at startup.
//!
//! Most of glpi-inv talks to GLPI and MariaDB over the network and runs
//! anywhere. A handful of features reach into the machine instead: they run
//! `systemctl`, read `/proc`, or write `.nix` files `/etc/nixos` imports.
//! Those were written for one NixOS laptop, and on any other host they used
//! to fail as whatever the missing piece happened to produce - a 500 naming
//! `systemctl`, or an empty list because `/proc` had nothing to iterate.
//!
//! An empty list is the wrong answer for the same reason an unreachable GLPI
//! must never render as one (CLAUDE.md): "nothing there" and "cannot look
//! here" are opposite news. So every host-coupled route asks this module
//! first, and a missing capability answers **501** with
//! `{"error": <sentence>, "unavailable": <capability>}`, which the frontend
//! renders as its own "not on this platform" state.
//!
//! Detection is a handful of `stat` calls, made once. Nothing here runs a
//! command: probing by running `systemctl` would itself be the host coupling
//! this exists to contain.
use std::path::Path;

use axum::{http::StatusCode, response::IntoResponse, Json};
use serde::Serialize;

/// One thing a route may need from the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// A systemd user manager this process can reach: `systemctl --user`,
    /// `journalctl --user`, `systemd-run --user`. Today's install runs as a
    /// user unit, so the Service page and the HeidiSQL launcher need this.
    SystemdUser,
    /// systemd as PID 1. The db-restart and db-copy scripts restart system
    /// units through polkit.
    Systemd,
    /// NixOS: `/run/current-system` holds the PHP-FPM unit's `systemctl`,
    /// and the tuning files are `.nix` modules imported from `/etc/nixos`.
    NixOs,
    /// A Linux `/proc`, where nginx and php-fpm are found by their process
    /// titles.
    Procfs,
}

impl Capability {
    /// Why a host without this capability cannot serve the route - the
    /// sentence the page shows, so it has to make sense on its own.
    fn missing(self) -> &'static str {
        match self {
            Capability::SystemdUser => {
                "This needs a systemd user session (systemctl --user), and this \
                 backend is not running under one."
            }
            Capability::Systemd => "This needs a Linux host running systemd.",
            Capability::NixOs => {
                "This reads or writes the NixOS system configuration, and this \
                 host is not NixOS."
            }
            Capability::Procfs => {
                "This finds nginx and PHP-FPM through Linux's /proc, which this \
                 host does not have."
            }
        }
    }
}

/// The host, as detected at startup. Serialised into `/api/health` so the
/// frontend can leave out links that cannot work here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Platform {
    /// `std::env::consts::OS`: "linux", "windows", ...
    pub os: &'static str,
    pub systemd_user: bool,
    pub systemd: bool,
    pub nixos: bool,
    pub procfs: bool,
}

/// What detection looks at, separated from the looking so tests can state a
/// host instead of needing one.
#[derive(Debug, Default, Clone, Copy)]
pub struct Facts {
    pub linux: bool,
    /// `/run/systemd/system` is a directory: sd_booted(3)'s own test.
    pub run_systemd_system: bool,
    /// `$XDG_RUNTIME_DIR/systemd` exists: a user manager is running for us.
    /// A system service has no XDG_RUNTIME_DIR, which is the point.
    pub user_manager: bool,
    /// `/etc/NIXOS` exists. Both it and `/run/current-system` are required;
    /// a NixOS container image can carry the marker without a system.
    pub etc_nixos_marker: bool,
    pub run_current_system: bool,
    /// `/proc/self` exists.
    pub proc_self: bool,
}

impl Facts {
    fn gather() -> Self {
        let user_manager = std::env::var_os("XDG_RUNTIME_DIR")
            .map(|d| Path::new(&d).join("systemd").is_dir())
            .unwrap_or(false);
        Facts {
            linux: cfg!(target_os = "linux"),
            run_systemd_system: Path::new("/run/systemd/system").is_dir(),
            user_manager,
            etc_nixos_marker: Path::new("/etc/NIXOS").exists(),
            run_current_system: Path::new("/run/current-system").exists(),
            proc_self: Path::new("/proc/self").exists(),
        }
    }
}

impl Platform {
    pub fn detect() -> Self {
        Self::from_facts(std::env::consts::OS, Facts::gather())
    }

    /// Every capability is Linux-only today, so off Linux all are false
    /// whatever the paths say - a Windows path like `\proc\self` existing
    /// by accident must not switch the /proc readers on.
    pub fn from_facts(os: &'static str, f: Facts) -> Self {
        let systemd = f.linux && f.run_systemd_system;
        Platform {
            os,
            systemd,
            systemd_user: systemd && f.user_manager,
            nixos: f.linux && f.etc_nixos_marker && f.run_current_system,
            procfs: f.linux && f.proc_self,
        }
    }

    pub fn has(&self, c: Capability) -> bool {
        match c {
            Capability::SystemdUser => self.systemd_user,
            Capability::Systemd => self.systemd,
            Capability::NixOs => self.nixos,
            Capability::Procfs => self.procfs,
        }
    }

    /// `Ok` when the host has `c`; otherwise the 501 to return as-is.
    pub fn require(&self, c: Capability) -> Result<(), Unavailable> {
        if self.has(c) {
            Ok(())
        } else {
            Err(Unavailable(c))
        }
    }

    /// The capabilities this host lacks, for the startup log line.
    pub fn missing(&self) -> Vec<Capability> {
        [
            Capability::SystemdUser,
            Capability::Systemd,
            Capability::NixOs,
            Capability::Procfs,
        ]
        .into_iter()
        .filter(|c| !self.has(*c))
        .collect()
    }
}

/// A route this host cannot serve. 501, not 500 or 404: the server is
/// working and the path exists, the host simply cannot do it.
#[derive(Debug)]
pub struct Unavailable(pub Capability);

impl IntoResponse for Unavailable {
    fn into_response(self) -> axum::response::Response {
        (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({
                "error": self.0.missing(),
                "unavailable": self.0,
            })),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn this_laptop() -> Facts {
        Facts {
            linux: true,
            run_systemd_system: true,
            user_manager: true,
            etc_nixos_marker: true,
            run_current_system: true,
            proc_self: true,
        }
    }

    #[test]
    fn this_laptop_has_everything() {
        let p = Platform::from_facts("linux", this_laptop());
        assert!(p.missing().is_empty(), "{:?}", p.missing());
    }

    #[test]
    fn a_debian_system_service_has_systemd_but_no_user_manager_or_nixos() {
        let p = Platform::from_facts(
            "linux",
            Facts {
                user_manager: false,
                etc_nixos_marker: false,
                run_current_system: false,
                ..this_laptop()
            },
        );
        assert!(p.systemd && p.procfs);
        assert_eq!(
            p.missing(),
            vec![Capability::SystemdUser, Capability::NixOs]
        );
    }

    #[test]
    fn a_user_manager_without_systemd_as_init_does_not_count() {
        let p = Platform::from_facts(
            "linux",
            Facts {
                run_systemd_system: false,
                ..this_laptop()
            },
        );
        assert!(!p.systemd_user);
    }

    #[test]
    fn windows_has_nothing_even_if_paths_happen_to_exist() {
        let p = Platform::from_facts(
            "windows",
            Facts {
                linux: false,
                ..this_laptop()
            },
        );
        assert_eq!(p.missing().len(), 4);
    }

    #[test]
    fn the_nixos_marker_alone_is_not_nixos() {
        let p = Platform::from_facts(
            "linux",
            Facts {
                run_current_system: false,
                ..this_laptop()
            },
        );
        assert!(!p.nixos);
    }

    #[tokio::test]
    async fn a_missing_capability_answers_501_with_its_name() {
        let r = Unavailable(Capability::NixOs).into_response();
        assert_eq!(r.status(), StatusCode::NOT_IMPLEMENTED);
        let body = axum::body::to_bytes(r.into_body(), 4096).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["unavailable"], "nix_os");
        assert!(v["error"].as_str().unwrap().contains("not NixOS"));
    }
}
