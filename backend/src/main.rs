use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use glpi_inv_backend::{api, check, cli, cli::Cmd, config::Config, glpi, logs, platform, settings};

#[cfg(windows)]
mod winsvc;

/// Version plus the commit, when the build was given one (`just
/// build-deploy` passes GLPI_INV_GIT_REV; a plain cargo build has none).
fn version() -> String {
    match option_env!("GLPI_INV_GIT_REV") {
        Some(rev) if !rev.is_empty() => format!("{} ({rev})", env!("CARGO_PKG_VERSION")),
        _ => env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// Not `#[tokio::main]`: a Windows service's thread belongs to the Service
/// Control Manager first, and it builds its own runtime (winsvc.rs).
fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match cli::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    match cmd {
        Cmd::RunService | Cmd::InstallService | Cmd::UninstallService | Cmd::SecureConfig => {
            windows_only(cmd)
        }
        other => tokio::runtime::Runtime::new()
            .context("starting the runtime")?
            .block_on(async_main(other)),
    }
}

#[cfg(windows)]
fn windows_only(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::RunService => winsvc::run(),
        Cmd::InstallService => winsvc::install(),
        Cmd::UninstallService => winsvc::uninstall(),
        Cmd::SecureConfig => winsvc::secure_config(),
        _ => unreachable!("main routes only the service commands here"),
    }
}

#[cfg(not(windows))]
fn windows_only(_: Cmd) -> Result<()> {
    anyhow::bail!(
        "that command is for Windows. On Linux the service is a systemd unit: \
         see the package's message, or install.sh --help"
    )
}

/// Where `serve` logs: the console, or (the Windows service) a directory of
/// daily files.
pub(crate) enum LogTo {
    Stdout,
    #[cfg_attr(not(windows), allow(dead_code))]
    Dir(PathBuf),
}

async fn async_main(cmd: Cmd) -> Result<()> {
    // The three that need no settings at all.
    let (config_path, mode) = match cmd {
        Cmd::Version => {
            println!("glpi-inv-backend {}", version());
            return Ok(());
        }
        Cmd::Template { windows } => {
            print!("{}", settings::template(windows));
            return Ok(());
        }
        Cmd::DbSql(a) => {
            print!("{}", cli::db_sql(&a));
            return Ok(());
        }
        Cmd::Serve { config } => (config, Mode::Serve),
        Cmd::CheckConfig { config } => (config, Mode::Check),
        Cmd::Migrate { config } => (config, Mode::Migrate),
        Cmd::RunService | Cmd::InstallService | Cmd::UninstallService | Cmd::SecureConfig => {
            unreachable!("main routes the service commands before the runtime")
        }
    };

    // Before logging: RUST_LOG itself may be in the file. Its warnings are
    // held and logged once tracing is up.
    let loaded = settings::load(config_path.as_deref())?;

    match mode {
        Mode::Serve => {}
        Mode::Check => {
            let ok = check::run(&loaded, find_static_dir(), &platform::Platform::detect()).await;
            std::process::exit(if ok { 0 } else { 1 });
        }
        Mode::Migrate => {
            for w in &loaded.warnings {
                eprintln!("note: {w}");
            }
            let cfg = Config::from_env()?;
            let url = cfg
                .db_url
                .as_deref()
                .context("GLPI_DB_URL is not set: there is no database to migrate")?;
            let db = glpi::refused::Db::new(url, cfg.db_ca_file.as_deref(), cfg.db_insecure)?;
            let m = db.migrate().await?;
            if m.applied.is_empty() {
                println!(
                    "glpi_inv is at version {}, the latest this binary knows; nothing to do",
                    m.after
                );
            } else {
                println!(
                    "glpi_inv migrated from version {} to {} (applied {:?})",
                    m.before, m.after, m.applied
                );
            }
            return Ok(());
        }
    }

    // Console mode: Ctrl-C stops it cleanly, letting in-flight requests end.
    serve(loaded, LogTo::Stdout, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}

/// The service itself, until `shutdown` completes. Called by the console
/// (`glpi-inv`) and by the Windows service (`run-service`) with its own
/// stop signal and log directory.
pub(crate) async fn serve(
    loaded: settings::Loaded,
    log_to: LogTo,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let filter = || {
        settings::var("RUST_LOG")
            .and_then(|f| tracing_subscriber::EnvFilter::try_new(f).ok())
            .unwrap_or_else(|| "glpi_inv_backend=info,tower_http=warn".into())
    };
    // Held to the end of `serve`: dropping it flushes the file writer.
    let _log_guard = match log_to {
        LogTo::Stdout => {
            tracing_subscriber::fmt().with_env_filter(filter()).init();
            None
        }
        LogTo::Dir(dir) => Some(log_to_dir(&dir, filter())?),
    };

    tracing::info!("glpi-inv-backend {}", version());
    match &loaded.path {
        Some(p) => tracing::info!("settings from {} (environment overrides it)", p.display()),
        None => tracing::info!("no env file found; settings from the environment only"),
    }
    for w in &loaded.warnings {
        tracing::warn!("{w}");
    }

    let cfg = Config::from_env()?;
    tracing::info!("GLPI at {}", cfg.glpi_url);
    if let Some(ca) = cfg.ca_file.as_deref() {
        let n = glpi::trust_ca_file(ca)?;
        tracing::info!("trusting {n} extra CA certificate(s) for GLPI from {ca}");
    }

    // Serve the dx bundle if it has been built. dx writes under
    // target/dx/<crate>/<profile>/web/public - overridable because that path
    // is a dx implementation detail, not a promise.
    let static_dir = find_static_dir();

    match &static_dir {
        Some(d) => tracing::info!("serving web bundle from {}", d.display()),
        None if api::ui_embedded() => {
            tracing::info!("serving the web bundle embedded in this binary")
        }
        None => {
            tracing::info!("no web bundle found; API only (build it with `just build-frontend`)")
        }
    }

    // Before the state: the two GLPI clients take a handle too, to say why
    // a login was refused (glpi::account).
    let db = cfg.db_url.as_deref().and_then(|u| {
        match glpi::refused::Db::new(u, cfg.db_ca_file.as_deref(), cfg.db_insecure) {
            Ok(db) => {
                tracing::info!(
                    "GLPI database configured: login {:?}, transport {:?}",
                    db.link.login,
                    db.link.transport
                );
                Some(db)
            }
            Err(e) => {
                tracing::warn!("GLPI_DB_URL unusable, Refused page disabled: {e:#}");
                None
            }
        }
    });
    let platform = platform::Platform::detect();
    match platform.missing().as_slice() {
        [] => tracing::info!("platform {}: every host feature available", platform.os),
        m => tracing::info!(
            "platform {}: host features unavailable here, their pages answer 501: {m:?}",
            platform.os
        ),
    }
    let state = Arc::new(api::AppState {
        platform,
        sampler: cfg.sampler,
        timings: Default::default(),
        nginx_tuning: cfg
            .nginx_tuning
            .as_deref()
            .map(crate::glpi::nginx_tuning::TuningFile::new),
        nginx_writes: cfg.nginx_writes,
        php_tuning: cfg
            .php_tuning
            .as_deref()
            .map(crate::glpi::logout::TuningFile::new),
        php_writes: cfg.php_writes,
        php_ini_writes: cfg.php_ini_writes,
        fpm_writes: cfg.fpm_writes,
        started: std::time::Instant::now(),
        static_dir,
        innodb_writes: cfg.innodb_writes,
        variable_writes: cfg.variable_writes,
        report_writes: cfg.report_writes,
        sql_report_writes: cfg.sql_report_writes,
        rule_runner_writes: cfg.rule_runner_writes,
        swcat_settings_writes: cfg.swcat_settings_writes,
        trigger_writes: cfg.trigger_writes,
        trigger_tests: cfg.trigger_tests,
        stale_agent_state: cfg.stale_agent_state,
        stale_agent_days: cfg.stale_agent_days,
        db_restart: cfg.db_restart,
        test_db_copy: cfg.test_db_copy,
        service_restart: cfg.service_restart,
        // A path, not an open file: it is read and rewritten per request,
        // because it is also whatever someone edited on the server since.
        init: cfg.init_file.as_deref().map(glpi::init_file::InitFile::new),
        auth: {
            let a = glpi_inv_backend::auth::LdapAuth::new(
                cfg.ldap_url.clone(),
                cfg.ldap_user_dn.clone(),
                cfg.ldap_group.clone(),
            );
            match &a {
                Some(a) => tracing::info!("login required: LDAP bind at {}", a.describe()),
                None => tracing::warn!("GLPI_INV_LDAP_URL unset: no login, every page is open"),
            }
            a
        },
        glpi_url: cfg.glpi_url.clone(),
        bind: cfg.bind.clone(),
        // A bad URL disables the feature with a warning rather than refusing
        // to start: the other five pages do not need it.
        db: db.clone(),
        legacy: glpi::legacy::Legacy::new(
            &cfg.glpi_url,
            cfg.username.clone(),
            cfg.password.clone(),
            db.clone(),
        ),
        glpi: glpi::Client::new(
            &cfg.glpi_url,
            cfg.client_id,
            cfg.client_secret,
            cfg.username,
            cfg.password,
            db,
        ),
        stale_after_hours: 26,
        // Configured by path only; whether the files are actually readable is
        // discovered per request and reported, not probed at startup. The
        // directory is 0750 glpi:glpi, so a deployment can be correctly
        // configured here and still be refused by the kernel - and that is
        // the case the Logs page most needs to state plainly.
        logs: cfg.log_dir.as_deref().map(|d| {
            tracing::info!("GLPI log directory configured for the Logs page: {d}");
            logs::LogDir::new(d)
        }),
    });

    // The app's own storage, created before it serves: the history panels
    // read a schema that exists only because this ran. Deliberately NOT
    // fatal - the account may not hold CREATE, or this may be a server the
    // app only reads, and six of the seven pages do not care. The panel has
    // a truthful "nothing is sampling" state for exactly this.
    //
    // Touches `glpi_inv` and nothing in `glpi`. See glpi::sampler.
    // GLPI_INV_SAMPLER, off by default (installer plan 2.6): with it off,
    // nothing below runs, so no schema, no EVENT, no event_scheduler change
    // and no PHP timing task.
    if !cfg.sampler {
        tracing::info!(
            "history sampler off (GLPI_INV_SAMPLER unset): no glpi_inv schema, EVENT or PHP timings"
        );
    } else if let Some(db) = state.db.as_ref() {
        match db.ensure_sampler().await {
            Ok(()) => tracing::info!(
                "history sampler ready: {}.status_samples, one sample a minute",
                glpi::sampler::SCHEMA
            ),
            Err(e) => tracing::warn!("history sampler unavailable, perf history disabled: {e:#}"),
        }
    }

    // After ensure_sampler, which creates the table it writes into. Spawned
    // only when there is both a database to record to and an interval
    // configured - with neither, the PHP history page says nothing is being
    // sampled, which is true and is a state it renders.
    match (state.db.as_ref(), cfg.php_sample_seconds) {
        _ if !cfg.sampler => {}
        (Some(db), Some(secs)) => glpi::php_sampler::spawn(
            db.clone(),
            cfg.glpi_url.clone(),
            std::time::Duration::from_secs(secs),
        ),
        (None, Some(_)) => {
            tracing::warn!("no database, so PHP timings are measured but cannot be kept")
        }
        (_, None) => tracing::info!("PHP sampling is off (GLPI_INV_PHP_SAMPLE_SECONDS=0)"),
    }

    let app = api::router(state).layer(tower_http::trace::TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&cfg.bind)
        .await
        .with_context(|| format!("binding {}", cfg.bind))?;
    tracing::info!("listening on http://{}", cfg.bind);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .context("serving")?;
    tracing::info!("stopped");
    Ok(())
}

#[cfg(windows)]
fn log_to_dir(
    dir: &Path,
    filter: tracing_subscriber::EnvFilter,
) -> Result<tracing_appender::non_blocking::WorkerGuard> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let (writer, guard) =
        tracing_appender::non_blocking(tracing_appender::rolling::daily(dir, "glpi-inv.log"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(writer)
        .init();
    Ok(guard)
}

#[cfg(not(windows))]
fn log_to_dir(_: &Path, _: tracing_subscriber::EnvFilter) -> Result<()> {
    unreachable!("only the Windows service logs to a directory")
}

enum Mode {
    Serve,
    Check,
    Migrate,
}

/// GLPI_INV_STATIC_DIR, else the first bundle found beside the binary.
fn find_static_dir() -> Option<PathBuf> {
    settings::var("GLPI_INV_STATIC_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|exe| bundle_candidates(&exe))
                .unwrap_or_default()
                .into_iter()
                .find(|d| d.join("index.html").is_file())
        })
}

/// Candidate bundle directories, in preference order, for a backend binary
/// living at `exe`.
///
/// Derived from the binary's own path, not the process working directory.
/// The working directory is the wrong thing to ask: it is the project root
/// under `just run` and $HOME under a systemd user unit, which has no
/// WorkingDirectory and no reason to need one. The old CWD-relative guess
/// therefore worked in development and silently failed in deployment,
/// looking for ~/target/dx/... , finding nothing, and serving the API with
/// no page - a 404 that reads as a broken frontend build rather than as a
/// path that was never going to resolve.
///
/// Both profiles are offered because the pairing can legitimately differ.
/// The profile of the running binary comes first: a release backend normally
/// ships with a release bundle. The other profile follows rather than being
/// rejected, because a debug bundle left over from `just build-frontend` is
/// a working dashboard, and refusing it would serve nothing out of tidiness.
fn bundle_candidates(exe: &Path) -> Vec<PathBuf> {
    // <root>/target/<profile>/glpi-inv-backend -> <root>/target
    let Some(target) = exe.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    let profile = exe
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("debug");
    let fallback = if profile == "release" {
        "debug"
    } else {
        "release"
    };

    [profile, fallback]
        .iter()
        .map(|p| {
            target
                .join("dx/glpi-inv-frontend")
                .join(p)
                .join("web/public")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::bundle_candidates;
    use std::path::{Path, PathBuf};

    fn candidates(exe: &str) -> Vec<PathBuf> {
        bundle_candidates(Path::new(exe))
    }

    /// The deployment case: the unit runs the release binary, so the release
    /// bundle has to be looked for first - and looked for at all, which the
    /// CWD-relative guess never did.
    #[test]
    fn a_release_binary_prefers_the_release_bundle() {
        let got = candidates("/home/pde/Projects/glpi-inv/target/release/glpi-inv-backend");
        assert_eq!(
            got[0],
            PathBuf::from(
                "/home/pde/Projects/glpi-inv/target/dx/glpi-inv-frontend/release/web/public"
            )
        );
        assert!(got[1].ends_with("dx/glpi-inv-frontend/debug/web/public"));
    }

    #[test]
    fn a_debug_binary_prefers_the_debug_bundle() {
        let got = candidates("/home/pde/Projects/glpi-inv/target/debug/glpi-inv-backend");
        assert!(got[0].ends_with("dx/glpi-inv-frontend/debug/web/public"));
        assert!(got[1].ends_with("dx/glpi-inv-frontend/release/web/public"));
    }

    /// Paths are absolute here, so the candidates must be too - a relative
    /// result would reintroduce the dependency on the working directory that
    /// this function exists to remove.
    #[test]
    fn candidates_are_absolute_when_the_binary_path_is() {
        assert!(candidates("/opt/glpi-inv/target/release/glpi-inv-backend")
            .iter()
            .all(|p| p.is_absolute()));
    }

    /// A binary with nothing above it yields nothing, rather than a path
    /// rooted somewhere arbitrary.
    #[test]
    fn a_binary_with_no_grandparent_yields_nothing() {
        assert!(candidates("glpi-inv-backend").is_empty());
    }
}
