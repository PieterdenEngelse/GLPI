//! glpi-inv as a Windows service (installer plan 4.5). Windows only.
//!
//! The MSI registers the service itself (WiX ServiceInstall) and runs
//! `secure-config` as a custom action; a zip install does both with
//! `glpi-inv install-service`. Either way the service is:
//!
//!   name glpi-inv, account NT AUTHORITY\LocalService, manual start,
//!   command `glpi-inv.exe run-service`
//!
//! Manual start, like the Linux packages leaving the unit disabled: it cannot
//! work until %ProgramData%\glpi-inv\env holds credentials.
//!
//! LOGS go to %ProgramData%\glpi-inv\logs\glpi-inv.log.<date>, rotated daily -
//! there is no journal. A failure before logging is set up (no env file, a
//! bad setting) is written to logs\service-error.log instead, because a
//! service has nowhere else to say it.
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use windows_service::{
    define_windows_service,
    service::{
        ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
        ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
    service_manager::{ServiceManager, ServiceManagerAccess},
};

use glpi_inv_backend::settings;

pub const NAME: &str = "glpi-inv";
const ACCOUNT: &str = r"NT AUTHORITY\LocalService";

/// %ProgramData%\glpi-inv - the env file and the logs.
pub fn data_dir() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
        .join("glpi-inv")
}

pub fn log_dir() -> PathBuf {
    data_dir().join("logs")
}

define_windows_service!(ffi_service_main, service_main);

/// `run-service`: hand the thread to the SCM. Fails at once when a person
/// runs it from a console, which is the useful thing to say then.
pub fn run() -> Result<()> {
    service_dispatcher::start(NAME, ffi_service_main).context(
        "run-service is for the Windows service itself and must be started by the \
         Service Control Manager. To run in this console, use: glpi-inv",
    )
}

fn service_main(_args: Vec<OsString>) {
    if let Err(e) = run_service() {
        let _ = std::fs::create_dir_all(log_dir());
        let _ = std::fs::write(
            log_dir().join("service-error.log"),
            format!("glpi-inv service failed: {e:#}\r\n"),
        );
    }
}

fn run_service() -> Result<()> {
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let tx = Mutex::new(Some(tx));
    let handler = move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                let _ = tx.send(());
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let status = service_control_handler::register(NAME, handler)
        .context("registering the service control handler")?;
    // Win32(0) unless failing: a ServiceSpecific code, even 0, shows as
    // error 1066 in `sc query` while the service is perfectly well.
    let set = |state, exit: u32| {
        status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
            } else {
                ServiceControlAccept::empty()
            },
            exit_code: if exit == 0 {
                ServiceExitCode::Win32(0)
            } else {
                ServiceExitCode::ServiceSpecific(exit)
            },
            checkpoint: 0,
            wait_hint: Duration::from_secs(10),
            process_id: None,
        })
    };
    set(ServiceState::Running, 0).context("reporting Running")?;

    let result = (|| -> Result<()> {
        // The service account's environment is not the admin's: the env
        // file is the configuration, found at %ProgramData%\glpi-inv\env.
        let loaded = settings::load(None)?;
        let rt = tokio::runtime::Runtime::new().context("starting the runtime")?;
        rt.block_on(crate::serve(
            loaded,
            crate::LogTo::Dir(log_dir()),
            async move {
                let _ = rx.await;
            },
        ))
    })();

    let _ = set(ServiceState::Stopped, u32::from(result.is_err()));
    result
}

/// `install-service`: what the MSI does, for a zip install.
pub fn install() -> Result<()> {
    let exe = std::env::current_exe().context("finding this executable")?;
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .context("opening the Service Control Manager - run this as Administrator")?;
    let info = ServiceInfo {
        name: NAME.into(),
        display_name: "glpi-inv".into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::OnDemand,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe.clone(),
        launch_arguments: vec!["run-service".into()],
        dependencies: vec![],
        account_name: Some(ACCOUNT.into()),
        account_password: None,
    };
    let service = manager
        .create_service(&info, ServiceAccess::CHANGE_CONFIG)
        .context("creating the glpi-inv service")?;
    service
        .set_description("glpi-inv - which GLPI inventory agents stopped reporting")
        .context("setting the description")?;
    secure_config()?;
    println!(
        "Service glpi-inv registered ({}, manual start, as LocalService).\n\
         1. Fill in {}\n\
         2. Check it:  \"{}\" check-config\n\
         3. Start it:  sc start glpi-inv     (or Services > glpi-inv)",
        exe.display(),
        data_dir().join("env").display(),
        exe.display()
    );
    Ok(())
}

/// `uninstall-service`: stop if running, then delete. Leaves %ProgramData%.
pub fn uninstall() -> Result<()> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .context("opening the Service Control Manager - run this as Administrator")?;
    let service = manager
        .open_service(
            NAME,
            ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
        )
        .context("opening the glpi-inv service - is it installed?")?;
    if service.query_status()?.current_state != ServiceState::Stopped {
        service.stop().context("stopping the service")?;
        for _ in 0..30 {
            if service.query_status()?.current_state == ServiceState::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    service.delete().context("deleting the service")?;
    println!(
        "Service glpi-inv removed. {} is kept: your settings and the logs.",
        data_dir().display()
    );
    Ok(())
}

/// `secure-config`: the env file holds credentials, and %ProgramData%'s
/// default ACL lets every local user READ what is below it. Replace the
/// inherited ACL on %ProgramData%\glpi-inv with: SYSTEM and Administrators
/// full control, the service account read - plus modify on logs\, which the
/// service writes. SIDs, not names: group names are localised.
///   S-1-5-18 SYSTEM, S-1-5-32-544 Administrators, S-1-5-19 LOCAL SERVICE
///
/// It also creates the env file from the template - only when absent. The
/// MSI deliberately does NOT ship that file: Windows Installer decides
/// whether to replace an unversioned file by comparing its created and
/// modified times, and an editor that saves by writing a new file (most
/// do) makes an edited file look untouched - so a major upgrade replaced a
/// configured env file in the Wine test. A file the MSI never owned cannot
/// be replaced or removed by it.
pub fn secure_config() -> Result<()> {
    let data = data_dir();
    let logs = log_dir();
    std::fs::create_dir_all(&logs).with_context(|| format!("creating {}", logs.display()))?;
    let env = data.join("env");
    if !env.exists() {
        let template = settings::template(true).replace('\n', "\r\n");
        std::fs::write(&env, template).with_context(|| format!("writing {}", env.display()))?;
        println!("{} created from the template.", env.display());
    }
    icacls(&[
        data.as_os_str(),
        "/inheritance:r".as_ref(),
        "/grant:r".as_ref(),
        "*S-1-5-18:(OI)(CI)F".as_ref(),
        "*S-1-5-32-544:(OI)(CI)F".as_ref(),
        "*S-1-5-19:(OI)(CI)RX".as_ref(),
    ])?;
    // Then what is already below it (an env file from an earlier install)
    // takes the new ACL: /reset on the CONTENTS only - on the folder itself
    // it would restore the inherited ACL just removed.
    let contents = data.join("*");
    icacls(&[
        contents.as_os_str(),
        "/reset".as_ref(),
        "/T".as_ref(),
        "/C".as_ref(),
    ])?;
    // Last, because the /reset above would remove it: the service writes logs.
    icacls(&[
        logs.as_os_str(),
        "/grant".as_ref(),
        "*S-1-5-19:(OI)(CI)M".as_ref(),
    ])?;
    println!(
        "{} now: SYSTEM and Administrators full control, LocalService read (logs: modify). \
         Other users cannot read the env file.",
        data.display()
    );
    Ok(())
}

fn icacls(args: &[&std::ffi::OsStr]) -> Result<()> {
    let out = std::process::Command::new("icacls")
        .args(args)
        .output()
        .context("running icacls")?;
    if !out.status.success() {
        bail!(
            "icacls {:?} failed: {}{}",
            args,
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}
