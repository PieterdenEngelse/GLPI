//! Calls and response types for tuning. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// GLPI's own response times, in the same shape as the MariaDB counters so
/// the two pages share every chart component between them.
/// One nginx directive as the running config has it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxSetting {
    #[serde(default)]
    pub name: String,
    /// None where the directive is absent, which is a reading rather than a
    /// gap: nginx then uses its own default.
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub note: String,
}

/// One timing taken through nginx.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxProbe {
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub median_ms: Option<f64>,
    #[serde(default)]
    pub best_ms: Option<f64>,
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default)]
    pub error: Option<String>,
    /// What the server said it was sending, read rather than inferred from
    /// the path.
    #[serde(default)]
    pub content_type: Option<String>,
    /// `Content-Encoding` for a request made with `Accept-Encoding: gzip`.
    /// None means it was sent whole.
    #[serde(default)]
    pub encoding: Option<String>,
    #[serde(default)]
    pub bytes: Option<usize>,
}

/// nginx's own counters, when a stub_status location exists.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxStatus {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub active: Option<u64>,
    #[serde(default)]
    pub accepts: Option<u64>,
    #[serde(default)]
    pub handled: Option<u64>,
    #[serde(default)]
    pub requests: Option<u64>,
    /// accepts - handled: connections nginx dropped. The finding this
    /// endpoint exists for.
    #[serde(default)]
    pub dropped: Option<u64>,
    /// Requests per connection. At 1, keepalive is buying nothing.
    #[serde(default)]
    pub per_connection: Option<f64>,
    #[serde(default)]
    pub reading: Option<u64>,
    #[serde(default)]
    pub writing: Option<u64>,
    #[serde(default)]
    pub waiting: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
}

/// The connection ceiling, computed by the backend.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxCapacity {
    #[serde(default)]
    pub workers: usize,
    #[serde(default)]
    pub workers_auto: bool,
    /// Inputs that came from nginx's defaults rather than from the config.
    #[serde(default)]
    pub defaults_used: Vec<String>,
    #[serde(default)]
    pub connections_per_worker: Option<usize>,
    #[serde(default)]
    pub connections: Option<usize>,
    #[serde(default)]
    pub concurrent_requests: Option<usize>,
    #[serde(default)]
    pub somaxconn: Option<usize>,
}

/// One build-time module, and whether this nginx has it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxModule {
    #[serde(default)]
    pub flag: String,
    #[serde(default)]
    pub present: bool,
    #[serde(default)]
    pub note: String,
}

/// One nginx setting, and whether this page can change it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxTunable {
    #[serde(default)]
    pub name: String,
    /// "append", "option" or "generated". Only the first two get a field.
    #[serde(default)]
    pub group: String,
    /// The NixOS attribute it sets, or the recommended* flag that already
    /// emits it.
    #[serde(default)]
    pub via: String,
    /// What the tuning file currently asks for, if anything.
    #[serde(default)]
    pub wanted: Option<String>,
    #[serde(default)]
    pub accepts: String,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxTuningReport {
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub writable: bool,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub settings: Vec<NginxTunable>,
}

/// The web server in front of GLPI, as far as it can be read.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxReport {
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub config_path: Option<String>,
    #[serde(default)]
    pub config_readable: bool,
    #[serde(default)]
    pub workers: usize,
    /// Whether a stub_status location exists. The difference between this
    /// page having live counters and having none.
    #[serde(default)]
    pub stub_status: bool,
    #[serde(default)]
    pub settings: Vec<NginxSetting>,
    #[serde(default)]
    pub probes: Vec<NginxProbe>,
    /// Empty when the binary could not be run, which is not the same as every
    /// module being absent.
    #[serde(default)]
    pub modules: Vec<NginxModule>,
    #[serde(default)]
    pub binary: Option<String>,
    #[serde(default)]
    pub capacity: Option<NginxCapacity>,
    /// None when the config has no stub_status location, which is the usual
    /// case and is why the page reports its absence separately.
    #[serde(default)]
    pub status: Option<NginxStatus>,
}

impl NginxReport {
    /// One probe by the name the backend gave it. By name rather than by
    /// position: the probe list grew once already, and an index would have
    /// silently pointed the comparison at a different reading.
    pub fn probe(&self, what: &str) -> Option<&NginxProbe> {
        self.probes.iter().find(|p| p.what == what)
    }
}

pub async fn fetch_nginx() -> Result<NginxReport, ApiError> {
    get_json::<NginxReport>("/api/nginx").await
}

/// One directive that hands a request to something other than the filesystem.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxPass {
    #[serde(default)]
    pub directive: String,
    #[serde(default)]
    pub target: String,
    /// `http` or `stream`: an HTTP request handed on, or a TCP connection
    /// forwarded. The two answer different questions and the page keeps them
    /// apart.
    #[serde(default)]
    pub context: String,
    /// Whether the target is built from a variable, which is the shape a
    /// forward proxy has and not proof of one.
    #[serde(default)]
    pub dynamic: bool,
    #[serde(default)]
    pub note: String,
}

/// A piece of config that does nothing unless something is proxied.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxProxySupport {
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub present: bool,
    #[serde(default)]
    pub used: bool,
    #[serde(default)]
    pub note: String,
}

/// What the running config says about proxying. Mirrors the backend's
/// ProxyReport; every field defaults so a drifting backend leaves a figure
/// blank rather than failing the whole page.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct NginxProxyReport {
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub config_path: Option<String>,
    /// False means the counts below are not a reading of anything. The page
    /// says so rather than reporting an absence it did not establish.
    #[serde(default)]
    pub config_readable: bool,
    #[serde(default)]
    pub passes: Vec<NginxPass>,
    #[serde(default)]
    pub reverse: usize,
    #[serde(default)]
    pub forward: usize,
    #[serde(default)]
    pub stream: usize,
    #[serde(default)]
    pub gateways: usize,
    #[serde(default)]
    pub upstreams: Vec<String>,
    #[serde(default)]
    pub resolver: Option<String>,
    /// None when the binary could not be run, which is not the same as the
    /// module being absent - the page renders the two differently.
    #[serde(default)]
    pub proxy_module: Option<bool>,
    #[serde(default)]
    pub stream_module: Option<bool>,
    #[serde(default)]
    pub connect_module: Option<bool>,
    #[serde(default)]
    pub support: Vec<NginxProxySupport>,
    /// `include` lines the backend did not follow, so a zero count is read
    /// as covering only the file it read.
    #[serde(default)]
    pub includes: Vec<String>,
}

pub async fn fetch_nginx_proxy() -> Result<NginxProxyReport, ApiError> {
    get_json::<NginxProxyReport>("/api/nginx/proxy").await
}

pub async fn fetch_nginx_tuning() -> Result<NginxTuningReport, ApiError> {
    get_json::<NginxTuningReport>("/api/nginx/tuning").await
}

/// Writes one nginx setting into the tuning file, or clears it with None.
///
/// Applies nothing - a rebuild does, and the page says so. Same shape as
/// persist_variable above, including lifting the backend's own `error` out
/// of the body: a refusal here explains itself (which recommended* flag
/// already sets the directive, or what the value should look like) and a
/// bare status code would throw that away.
pub async fn set_nginx_tuning(name: &str, value: Option<&str>) -> Result<(), String> {
    let req = reqwest::Client::new().post(api_url(&format!("/api/nginx/tuning/{name}")));
    let req = match value {
        Some(v) => req.json(&serde_json::json!({ "value": v })),
        None => req,
    };

    let r = req.send().await.map_err(|e| e.to_string())?;
    if r.status().is_success() {
        return Ok(());
    }
    let status = r.status();
    match r.json::<serde_json::Value>().await {
        Ok(v) => Err(v
            .get("error")
            .and_then(|e| e.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| status.to_string())),
        Err(_) => Err(status.to_string()),
    }
}

/// One logout setting, and whether this app can change it.
///
/// Duplicates the backend's `LogoutSetting` deliberately, like every other
/// shape here: no shared crate, every field defaulted, so a drifting backend
/// leaves a blank cell rather than failing the whole parse.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct LogoutSetting {
    #[serde(default)]
    pub name: String,
    /// "pool", "package" or "glpi" - who owns the value. Only "pool" gets a
    /// field; the other two get a destination.
    #[serde(default)]
    pub owner: String,
    /// The file or screen that owns it.
    #[serde(default)]
    pub via: String,
    #[serde(default)]
    pub editable: bool,
    /// What the tuning file currently asks for, if anything.
    #[serde(default)]
    pub wanted: Option<String>,
    /// PHP's or GLPI's documented default. Shown as a default and never as a
    /// reading - this app does not run `ini_get`.
    #[serde(default)]
    pub default: String,
    /// GLPI's own value, for the one row GLPI owns.
    #[serde(default)]
    pub live: Option<i64>,
    #[serde(default)]
    pub glpi_path: Option<String>,
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub min: u64,
    #[serde(default)]
    pub max: u64,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct LogoutReport {
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub writable: bool,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub pool: String,
    /// Why GLPI's own value is missing, when it is. Carried rather than
    /// thrown: four of the five settings are PHP's and readable without
    /// GLPI, so a GLPI that is down must not blank the whole tile.
    #[serde(default)]
    pub remember_error: Option<String>,
    #[serde(default)]
    pub settings: Vec<LogoutSetting>,
}

pub async fn fetch_logout() -> Result<LogoutReport, ApiError> {
    get_json::<LogoutReport>("/api/logout").await
}

/// Writes one session setting into the tuning file, or clears it with None.
///
/// Applies nothing - a rebuild does, and the tile says so. The backend's own
/// `error` is lifted out of the body for the same reason as the nginx one:
/// the refusal is where the useful part is, and here it is more useful still,
/// because two of the five settings are refused on the grounds that the file
/// this would write is not the file PHP reads last.
pub async fn set_logout_setting(name: &str, value: Option<&str>) -> Result<(), String> {
    let req = reqwest::Client::new().post(api_url(&format!("/api/logout/{name}")));
    let req = match value {
        Some(v) => req.json(&serde_json::json!({ "value": v })),
        None => req,
    };

    let r = req.send().await.map_err(|e| e.to_string())?;
    if r.status().is_success() {
        return Ok(());
    }
    let status = r.status();
    match r.json::<serde_json::Value>().await {
        Ok(v) => Err(v
            .get("error")
            .and_then(|e| e.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| status.to_string())),
        Err(_) => Err(status.to_string()),
    }
}

// ----------------------------------------------------------- report builder

/// Mirrors the backend's `fpm::Pools`. Every field defaulted, like the rest
/// of this file, so a drifting backend blanks a cell rather than failing.
#[derive(serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct FpmPools {
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub config_path: Option<String>,
    #[serde(default)]
    pub config_error: Option<String>,
    #[serde(default)]
    pub pools: Vec<FpmPool>,
    #[serde(default)]
    pub configured: bool,
    /// GLPI_INV_FPM_WRITES is on and a tuning file is configured.
    #[serde(default)]
    pub writable: bool,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct FpmPool {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub settings: Vec<(String, String)>,
    #[serde(default)]
    pub unset: Vec<String>,
    #[serde(default)]
    pub env_count: usize,
    #[serde(default)]
    pub workers: usize,
    /// Overrides in the tuning file, applied by the next rebuild.
    #[serde(default)]
    pub wanted: Vec<(String, String)>,
    /// Settings the Pools tile may change.
    #[serde(default)]
    pub editable: Vec<String>,
}

pub async fn fetch_fpm_pools() -> Result<FpmPools, ApiError> {
    get_json::<FpmPools>("/api/php/pools").await
}

/// Overrides one pool setting in the tuning file, or removes the override
/// with None. Applies nothing: a nixos-rebuild switch does.
pub async fn set_fpm_setting(name: &str, value: Option<&str>) -> Result<(), String> {
    let req = reqwest::Client::new().post(api_url(&format!("/api/php/pools/{name}")));
    let req = match value {
        Some(v) => req.json(&serde_json::json!({ "value": v })),
        None => req,
    };
    let r = req.send().await.map_err(|e| e.to_string())?;
    api_result(r).await
}

// ----------------------------------------------------------- php.ini settings

/// Mirrors the backend's `php_ini::IniSetting`.
#[derive(serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct IniSetting {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub access: u8,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub from_files: bool,
    /// "pool", "package", "logout" or "user-only".
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub wanted: Option<String>,
}

#[derive(serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct IniReport {
    #[serde(default)]
    pub php_version: Option<String>,
    #[serde(default)]
    pub loaded_ini: Option<String>,
    #[serde(default)]
    pub scanned_ini: Vec<String>,
    #[serde(default)]
    pub settings: Vec<IniSetting>,
}

#[derive(serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct IniResponse {
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub writable: bool,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub report: Option<IniReport>,
    #[serde(default)]
    pub error: Option<String>,
}

pub async fn fetch_php_ini() -> Result<IniResponse, ApiError> {
    get_json::<IniResponse>("/api/php/ini").await
}

/// Writes one php.ini setting into the tuning file, or clears it with None.
/// Applies nothing: a nixos-rebuild switch does.
pub async fn set_php_ini(name: &str, value: Option<&str>) -> Result<(), String> {
    let req = reqwest::Client::new().post(api_url(&format!("/api/php/ini/{name}")));
    let req = match value {
        Some(v) => req.json(&serde_json::json!({ "value": v })),
        None => req,
    };
    let r = req.send().await.map_err(|e| e.to_string())?;
    api_result(r).await
}
