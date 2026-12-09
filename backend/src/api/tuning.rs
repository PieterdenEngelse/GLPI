//! HTTP handlers for tuning - split out of api/mod.rs on 2026-12-04.
use super::*;

/// One nginx setting as the page needs it: where it goes, what it is now,
/// and whether it can be changed at all.
#[derive(Serialize)]
pub(super) struct NginxTunable {
    name: &'static str,
    /// "append", "option" or "generated" - which of the three groups this is
    /// in, and the only thing deciding whether the page draws a field.
    group: &'static str,
    /// For append and option, the NixOS attribute it sets. For generated,
    /// the `recommended*` flag that already emits it.
    via: &'static str,
    /// What the tuning file currently asks for, if anything.
    wanted: Option<String>,
    /// What a value has to look like, for the field's own help.
    accepts: &'static str,
}

#[derive(Serialize)]
pub(super) struct NginxTuningReport {
    /// False when GLPI_INV_NGINX_TUNING names no file - the one-time root
    /// step has not been done, so there is nowhere to write.
    configured: bool,
    /// False when the backend may read the file but not write it.
    writable: bool,
    path: Option<String>,
    settings: Vec<NginxTunable>,
}

pub(super) fn describe(wanted: &[(String, String)]) -> Vec<NginxTunable> {
    use crate::glpi::nginx_tuning::{Kind, Route, TUNABLES};
    TUNABLES
        .iter()
        .map(|t| {
            let (group, via) = match t.route {
                Route::Append(o) => ("append", o),
                Route::Option_(o) => ("option", o),
                Route::Generated(f) => ("generated", f),
            };
            NginxTunable {
                name: t.name,
                group,
                via,
                wanted: wanted
                    .iter()
                    .find(|(n, _)| n == t.name)
                    .map(|(_, v)| v.clone()),
                accepts: match t.kind {
                    Kind::Count => "a whole number, or auto",
                    Kind::Size => "a number with an optional k, m or g",
                    Kind::Toggle => "on or off",
                    Kind::Duration => "a number with an optional s, m or h",
                    Kind::FileCache => "off, or max=N with an optional inactive=<time>",
                    Kind::TlsProtocols => "TLSv1.2 and TLSv1.3, space separated",
                    Kind::Resolver => "IP addresses, with optional valid=<time> and ipv6=on|off",
                },
            }
        })
        .collect()
}

pub(super) async fn nginx_tuning(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let wanted = state
        .nginx_tuning
        .as_ref()
        .map(|f| f.current())
        .unwrap_or_default();

    Json(NginxTuningReport {
        configured: state.nginx_tuning.is_some(),
        writable: state.nginx_tuning.is_some() && state.nginx_writes,
        path: state
            .nginx_tuning
            .as_ref()
            .map(|f| f.path().display().to_string()),
        settings: describe(&wanted),
    })
}

/// Writes one setting into the tuning file. Applies nothing.
///
/// A rebuild is what makes this real, and the page says so - there is no
/// endpoint here that runs one. That is not caution about the command; it is
/// that `nixos-rebuild switch` needs root, rebuilds the whole system closure,
/// and restarts whatever changed, none of which belongs behind a dashboard
/// field.
pub(super) async fn set_nginx_tuning(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    body: Option<Json<VariableWrite>>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::NixOs) {
        return u.into_response();
    }
    let Some(file) = state.nginx_tuning.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No tuning file is configured, so there is nowhere to keep this. \
                          Set GLPI_INV_NGINX_TUNING, import the same path from the system \
                          config, and git add it - /etc/nixos is a git repo and a flake \
                          cannot see an untracked file.",
            })),
        )
            .into_response();
    };

    if !state.nginx_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "nginx settings are read-only in this backend. Start it with \
                          GLPI_INV_NGINX_WRITES=1 to allow changes.",
            })),
        )
            .into_response();
    }

    // No body clears the setting, exactly as the variables endpoint does.
    let value = body.map(|Json(b)| b.value);
    match file.set(&name, value.as_deref()) {
        Ok(set) => {
            tracing::info!("nginx tuning: {name} -> {value:?} ({} set)", set.len());
            // What is IN THE FILE, not what was submitted. check() returns a
            // canonical form assembled from the parts that matched, so the
            // two can legitimately differ - `resolver` reorders its flags,
            // and a size or duration loses the case of its suffix. Echoing
            // the submission would have this endpoint report a value that
            // was never written, which is the one thing the rebuild-not-echo
            // rule exists to prevent.
            let stored = set.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone());
            Json(serde_json::json!({
                "name": name,
                "wanted": stored,
                "note": "Written. A nixos-rebuild switch is what applies it.",
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

/// One logout setting, as the tile renders it.
#[derive(Serialize)]
pub(super) struct LogoutSetting {
    name: &'static str,
    /// Where the value has to be changed: `pool`, `package` or `glpi`. The
    /// tile offers a field for the first and a destination for the other two.
    owner: &'static str,
    /// The file or screen that owns it, for the row's own explanation.
    via: &'static str,
    /// True only for the keys this app can actually change. Not the same as
    /// the report's `writable`, which is about the file and the flag: a key
    /// the php package owns is never editable however the backend is started.
    editable: bool,
    /// What the tuning file currently asks for, if anything.
    wanted: Option<String>,
    /// PHP's or GLPI's documented default, shown when nothing sets it.
    ///
    /// Labelled a default in the UI, never a reading. This app does not run
    /// `ini_get`, and reporting a default as the live value is the one thing
    /// the whole tile must not do.
    default: &'static str,
    /// GLPI's own value for the rows GLPI owns, read over v1. None means the
    /// read failed or the key was absent - the tile says which.
    live: Option<i64>,
    /// Where to go for a row this app will not write, as a path under GLPI.
    glpi_path: Option<&'static str>,
    what: &'static str,
    min: u64,
    max: u64,
}

#[derive(Serialize)]
pub(super) struct LogoutReport {
    /// False when GLPI_INV_PHP_TUNING names no file - the one-time root step
    /// has not been done, so there is nowhere to write.
    configured: bool,
    /// False when the backend may read the file but not write it.
    writable: bool,
    path: Option<String>,
    /// The phpfpm pool the file configures. Reported because a deployment
    /// whose pool is not named this gets a file that rebuilds and changes
    /// nothing, and that should be visible rather than silent.
    pool: &'static str,
    /// Why `login_remember_time` has no value, when it has none.
    remember_error: Option<String>,
    settings: Vec<LogoutSetting>,
}

/// The settings that decide when a GLPI session ends, and what owns each.
///
/// One v1 call, for the single row GLPI owns. Its failure is NOT this
/// endpoint's failure: four of the five settings are PHP's and are readable
/// from a file, so a GLPI that is down or refusing still leaves most of the
/// tile truthful. The error is carried instead of thrown, and the row says
/// "unknown" rather than showing a default as though it had been read.
pub(super) async fn logout_settings(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    use crate::glpi::logout::{self, Owner, SETTINGS};

    let wanted = state
        .php_tuning
        .as_ref()
        .map(|f| f.current())
        .unwrap_or_default();

    let legacy = &state.legacy;
    let remember = with_v1(&state, |session| async move {
        let out = legacy.get(&session, "getGlpiConfig", None).await;
        (session, out)
    })
    .await;

    let (remember_time, remember_error) = match remember {
        Ok(cfg) => match logout::remember_time(&cfg) {
            Some(n) => (Some(n), None),
            None => (
                None,
                Some("GLPI's getGlpiConfig did not include login_remember_time.".to_string()),
            ),
        },
        Err(e) => (None, Some(format!("{e:#}"))),
    };

    Json(LogoutReport {
        configured: state.php_tuning.is_some(),
        writable: state.php_tuning.is_some() && state.php_writes,
        path: state
            .php_tuning
            .as_ref()
            .map(|f| f.path().display().to_string()),
        pool: logout::POOL,
        remember_error,
        settings: SETTINGS
            .iter()
            .map(|s| {
                let (owner, via, editable, glpi_path) = match s.owner {
                    Owner::Pool => ("pool", "services.phpfpm.pools.glpi.phpOptions", true, None),
                    Owner::Package => ("package", logout::PACKAGE_INI_SOURCE, false, None),
                    Owner::Glpi { path } => (
                        "glpi",
                        "GLPI: Setup > General > Auto Login",
                        false,
                        Some(path),
                    ),
                };
                LogoutSetting {
                    name: s.name,
                    owner,
                    via,
                    editable,
                    wanted: wanted
                        .iter()
                        .find(|(n, _)| n == s.name)
                        .map(|(_, v)| v.clone()),
                    default: s.default,
                    live: matches!(s.owner, Owner::Glpi { .. })
                        .then_some(remember_time)
                        .flatten(),
                    glpi_path,
                    what: s.what,
                    min: s.min,
                    max: s.max,
                }
            })
            .collect(),
    })
}

/// Writes one PHP session setting into the tuning file. Applies nothing.
///
/// The same three refusals as the nginx endpoint, in the same order - no
/// file, no flag, then the value itself - plus one this page has and that one
/// does not: a key the php package's own ini already sets is refused by
/// `TuningFile::set` rather than written, because PHP loads that file last
/// and the write would report a success that changed nothing.
pub(super) async fn set_logout_setting(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    body: Option<Json<VariableWrite>>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::NixOs) {
        return u.into_response();
    }
    let Some(file) = state.php_tuning.as_ref() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "No tuning file is configured, so there is nowhere to keep this. \
                          Set GLPI_INV_PHP_TUNING, import the same path from the system \
                          config, and git add it - /etc/nixos is a git repo and a flake \
                          cannot see an untracked file.",
            })),
        )
            .into_response();
    };

    if !state.php_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "Session settings are read-only in this backend. Start it with \
                          GLPI_INV_PHP_WRITES=1 to allow changes.",
            })),
        )
            .into_response();
    }

    // No body clears the setting, exactly as the nginx and variables
    // endpoints do.
    let value = body.map(|Json(b)| b.value);
    match file.set(&name, value.as_deref()) {
        Ok(set) => {
            tracing::info!("logout setting: {name} -> {value:?} ({} set)", set.len());
            // What is IN THE FILE, not what was submitted: `check` returns a
            // canonical form, so ` 03600 ` is stored as `3600` and echoing
            // the submission would report a value that was never written.
            let stored = set.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone());
            Json(serde_json::json!({
                "name": name,
                "wanted": stored,
                "note": "Written. A nixos-rebuild switch is what applies it.",
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

/// The web server in front of GLPI.
///
/// Configuration and two timings rather than counters, because nginx has no
/// counters unless somebody added a stub_status location - see the module for
/// the reasoning. Takes a moment: the two probes are five requests each, and
/// one of them is a full GLPI bootstrap.
/// Every php.ini setting the GLPI pool runs with, read live, with who owns
/// each and what the tuning file asks for. A failure to run PHP is carried in
/// `error` rather than thrown, so the page can say why the list is missing.
pub(super) async fn php_ini_settings(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::platform::Unavailable> {
    // Reads the pool's php.ini through /run/current-system's systemctl.
    state.platform.require(Capability::NixOs)?;
    let wanted = state
        .php_tuning
        .as_ref()
        .map(|f| f.current())
        .unwrap_or_default();
    let (report, error) = match crate::glpi::php_ini::read(&wanted).await {
        Ok(r) => (Some(r), None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    Ok(Json(serde_json::json!({
        "configured": state.php_tuning.is_some(),
        "writable": state.php_tuning.is_some() && state.php_ini_writes,
        "path": state.php_tuning.as_ref().map(|f| f.path().display().to_string()),
        "report": report,
        "error": error,
    })))
}

/// Writes one php.ini setting into the tuning file. Applies nothing: a
/// nixos-rebuild switch does.
///
/// Refusals in order: no file, no flag, a setting this pool does not have,
/// one another place owns (read live, so a key glpi.nix starts setting is
/// refused from the next request on), then the value itself.
pub(super) async fn set_php_ini_setting(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    body: Option<Json<VariableWrite>>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::NixOs) {
        return u.into_response();
    }
    let refuse = |code: StatusCode, msg: String| {
        (code, Json(serde_json::json!({ "error": msg }))).into_response()
    };
    let Some(file) = state.php_tuning.as_ref() else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "No tuning file is configured (GLPI_INV_PHP_TUNING), so there is nowhere to \
             keep this."
                .into(),
        );
    };
    if !state.php_ini_writes {
        return refuse(
            StatusCode::FORBIDDEN,
            "php.ini settings are read-only in this backend. Start it with \
             GLPI_INV_PHP_INI_WRITES=1 to allow changes."
                .into(),
        );
    }
    let report = match crate::glpi::php_ini::read(&file.current()).await {
        Ok(r) => r,
        Err(e) => {
            return refuse(
                StatusCode::BAD_GATEWAY,
                format!("Could not read the pool's settings to check this one: {e:#}"),
            )
        }
    };
    let Some(current) = report.settings.iter().find(|s| s.name == name) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            format!("{name} is not a setting of this PHP."),
        );
    };
    // Clearing is always allowed: it only removes a line this app wrote.
    let value = body.map(|Json(b)| b.value);
    if value.is_some() {
        let why = match current.owner {
            "pool" => None,
            "package" => Some(format!(
                "{name} is set in glpi.nix (php.buildEnv extraConfig), which PHP loads after \
                 this file and which therefore wins. Writing it here would change nothing. \
                 Change it there."
            )),
            "logout" => Some(format!(
                "{name} is one of the Logout tile's settings. Change it there."
            )),
            _ => Some(format!(
                "{name} can only be set by a running script (ini_set), not in php.ini."
            )),
        };
        if let Some(why) = why {
            return refuse(StatusCode::BAD_REQUEST, why);
        }
    }
    match file.set_ini(&name, value.as_deref()) {
        Ok(set) => {
            tracing::info!("php.ini setting: {name} -> {value:?} ({} set)", set.len());
            let stored = set.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone());
            Json(serde_json::json!({
                "name": name,
                "wanted": stored,
                "note": "Written. A nixos-rebuild switch is what applies it.",
            }))
            .into_response()
        }
        Err(e) => refuse(StatusCode::BAD_REQUEST, e),
    }
}

/// PHP-FPM's pools as the running master was configured. Reads /proc and one
/// file; no GLPI or database call, so it cannot fail on either.
pub(super) async fn php_pools(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::platform::Unavailable> {
    // Without /proc, fpm::read finds no master and would report "no pools" -
    // the empty-list-for-cannot-look answer this check exists to prevent.
    state.platform.require(Capability::Procfs)?;
    let wanted = state
        .php_tuning
        .as_ref()
        .map(|f| f.fpm_current())
        .unwrap_or_default();
    let pools = crate::glpi::fpm::read(&wanted);
    let mut v = serde_json::to_value(pools).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.insert("configured".into(), state.php_tuning.is_some().into());
        o.insert(
            "writable".into(),
            (state.php_tuning.is_some() && state.fpm_writes).into(),
        );
        o.insert(
            "path".into(),
            state
                .php_tuning
                .as_ref()
                .map(|f| f.path().display().to_string())
                .into(),
        );
    }
    Ok(Json(v))
}

/// Overrides one setting of the GLPI pool in the tuning file. Applies
/// nothing: a nixos-rebuild switch does.
///
/// Refusals in order: no file, no flag, a key that is not editable, a value
/// of the wrong shape, then a combination PHP-FPM would refuse to start with
/// - checked against the live pool with every pending override applied.
pub(super) async fn set_fpm_setting(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    body: Option<Json<VariableWrite>>,
) -> axum::response::Response {
    if let Err(u) = state.platform.require(Capability::NixOs) {
        return u.into_response();
    }
    let refuse = |code: StatusCode, msg: String| {
        (code, Json(serde_json::json!({ "error": msg }))).into_response()
    };
    let Some(file) = state.php_tuning.as_ref() else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "No tuning file is configured (GLPI_INV_PHP_TUNING), so there is nowhere to \
             keep this."
                .into(),
        );
    };
    if !state.fpm_writes {
        return refuse(
            StatusCode::FORBIDDEN,
            "Pool settings are read-only in this backend. Start it with \
             GLPI_INV_FPM_WRITES=1 to allow changes."
                .into(),
        );
    }
    let wanted = file.fpm_current();
    let value = match body.map(|Json(b)| b.value) {
        None => None,
        Some(v) => {
            let live = crate::glpi::fpm::read(&[])
                .pools
                .into_iter()
                .find(|p| p.name == crate::glpi::logout::POOL)
                .map(|p| p.settings)
                .unwrap_or_default();
            let others: Vec<(String, String)> =
                wanted.iter().filter(|(n, _)| *n != name).cloned().collect();
            match crate::glpi::fpm::check(&name, &v, &live, &others) {
                Ok(v) => Some(v),
                Err(e) => return refuse(StatusCode::BAD_REQUEST, e),
            }
        }
    };
    if value.is_none() && !wanted.iter().any(|(n, _)| *n == name) {
        return refuse(
            StatusCode::BAD_REQUEST,
            format!("{name} is not overridden in the tuning file, so there is nothing to undo."),
        );
    }
    match file.set_fpm(&name, value.as_deref()) {
        Ok(set) => {
            tracing::info!("pool setting: {name} -> {value:?} ({} set)", set.len());
            Json(serde_json::json!({
                "name": name,
                "wanted": value,
                "note": "Written. A nixos-rebuild switch is what applies it.",
            }))
            .into_response()
        }
        Err(e) => refuse(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn nginx(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::platform::Unavailable> {
    // nginx::process_facts answers `running: false` when /proc cannot be
    // read, which would tell a Windows host that nginx is down. The GLPI
    // timing half would work, but a page that is half "cannot look" and
    // half measurement is not worth the confusion.
    state.platform.require(Capability::Procfs)?;
    Ok(Json(crate::glpi::nginx::report(&state.glpi_url).await))
}

/// Where a request goes after nginx, which is a config question.
///
/// Unlike the handler above this takes no measurable time and makes no
/// requests: it reads the config file the running master names and the
/// configure line of the binary running it. No state either - nothing here
/// depends on GLPI being reachable, which is the point of a page that can
/// still answer when the thing behind the proxy is down.
pub(super) async fn nginx_proxy(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, crate::platform::Unavailable> {
    // The running master is found through /proc.
    state.platform.require(Capability::Procfs)?;
    Ok(Json(crate::glpi::nginx_proxy::report()))
}
