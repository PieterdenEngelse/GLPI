//! Calls and response types for inv. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// One dropdown type and how many entries this account can see in it.
///
/// Duplicates backend `glpi::dropdowns::Dropdown`; change the two together.
/// Every field is `Option` like the rest of this module, with one cost worth
/// knowing: `total` is ALSO `None` when GLPI refused the type (403), so a
/// backend that stopped sending it would read as every type refused. That
/// fails loud - a tile claiming nothing is readable - rather than quietly
/// reporting empty lists, which is the direction this module prefers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Dropdown {
    pub itemtype: Option<String>,
    pub name: Option<String>,
    pub href: Option<String>,
    pub total: Option<i64>,
}

impl Dropdown {
    /// GLPI's display name, falling back to the class name.
    pub fn label(&self) -> String {
        self.name
            .clone()
            .or_else(|| self.itemtype.clone())
            .unwrap_or_else(|| "unnamed type".to_string())
    }
}

/// Every dropdown type GLPI's v2.3 index names, in GLPI's order, each with
/// how many entries this account can see.
pub async fn fetch_dropdowns() -> Result<Vec<Dropdown>, ApiError> {
    get_json::<Vec<Dropdown>>("/api/dropdowns").await
}

/// One field the API's schema promised that the response did not carry, or
/// carried without promising. Mirrors the backend's `schema_check::FieldGap`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FieldGap {
    pub field: String,
    /// "suppressed" or "undeclared". A string for the same reason
    /// `Finding::state` is: a kind this build does not know should render as
    /// itself, not fail the page.
    pub kind: String,
}

/// One audited endpoint's comparison of declared fields against received
/// ones. Mirrors the backend's `schema_check::SchemaReport`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SchemaReport {
    pub schema: String,
    pub state: String,
    pub declared: usize,
    pub readable: usize,
    pub received: usize,
    pub gaps: Vec<FieldGap>,
    pub write_only: Vec<String>,
    pub cannot_check: String,
}

/// One schema in GLPI's document, counted rather than compared. Mirrors the
/// backend's `schema_check::SchemaSummary`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SchemaSummary {
    pub schema: String,
    pub declared: usize,
    pub readable: usize,
    pub write_only: usize,
    pub audited: bool,
}

/// How far RSQL filtering reaches. Mirrors the backend's
/// `schema_check::FilterReach`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct FilterReach {
    pub operations: usize,
    pub operations_total: usize,
    pub paths: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FieldGapReport {
    /// False means GLPI served no usable schema document, so nothing could be
    /// compared. Distinct from "compared and found nothing".
    pub doc_available: bool,
    pub reports: Vec<SchemaReport>,
    /// Every schema the document declares. Empty when `doc_available` is
    /// false, and `#[serde(default)]` so a backend that predates the field
    /// degrades to an empty catalogue rather than a failed parse - the same
    /// rule the rest of this file follows.
    #[serde(default)]
    pub catalogue: Vec<SchemaSummary>,
    /// Zeroed, not absent, when the document could not be read - the RSQL tab
    /// shows its reference either way and only withholds the counts.
    #[serde(default)]
    pub filter_reach: FilterReach,
}

/// Fields GLPI's own schema declares that this account does not receive.
///
/// Slow by nature - the backend fetches GLPI's whole OpenAPI document, about
/// 4.6 MB on 12.0.1 - so this is fetched on demand from the Api tab rather
/// than with the rest of the page.
pub async fn fetch_field_gaps() -> Result<FieldGapReport, ApiError> {
    get_json::<FieldGapReport>("/api/field-gaps").await
}

/// One submission GLPI refused.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Refused {
    pub id: i64,
    pub name: Option<String>,
    pub itemtype: Option<String>,
    pub serial: Option<String>,
    pub uuid: Option<String>,
    pub ip: Option<String>,
    pub mac: Option<String>,
    pub method: Option<String>,
    /// The rule that refused it - the actionable field.
    pub rules_id: Option<i64>,
    pub agents_id: Option<i64>,
    pub entities_id: Option<i64>,
    pub date_creation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RefusedReport {
    /// False when no database access is configured. "No refusals" and
    /// "cannot look" are opposite answers and the page renders them
    /// differently.
    pub configured: bool,
    pub entities: Vec<i64>,
    pub rows: Vec<Refused>,
}

/// Submissions GLPI refused - the one thing neither API exposes.
pub async fn fetch_refused() -> Result<RefusedReport, ApiError> {
    get_json::<RefusedReport>("/api/refused").await
}

// --------------------------------------------------------------- inventory
//
// The three fleet-wide inventory views. Each mirrors a backend struct in
// glpi/inventory.rs, with the same deliberate duplication and the same rule:
// every field that GLPI can leave unrecorded is an Option, so a backend that
// gains or drops one degrades to a blank cell rather than failing the parse.

/// One processor in a machine.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Processor {
    pub designation: Option<String>,
    pub nbcores: Option<i64>,
    pub nbthreads: Option<i64>,
    /// MHz, as GLPI stores it.
    pub frequency: Option<i64>,
}

/// One memory module.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MemoryModule {
    pub designation: Option<String>,
    /// MB, as GLPI stores it.
    pub size: Option<i64>,
}

/// One filesystem the agent found mounted.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Disk {
    pub name: Option<String>,
    pub device: Option<String>,
    pub mountpoint: Option<String>,
    pub filesystem: Option<String>,
    /// MB, as GLPI stores it.
    pub totalsize: Option<i64>,
    pub freesize: Option<i64>,
    pub encryption_status: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OperatingSystem {
    pub name: Option<String>,
    pub kernel_version: Option<String>,
    pub architecture: Option<String>,
}

/// One machine's hardware. Mirrors the backend's HardwareRow.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct HardwareRow {
    pub items_id: i64,
    pub computer: Option<String>,
    #[serde(default)]
    pub processors: Vec<Processor>,
    #[serde(default)]
    pub memory: Vec<MemoryModule>,
    #[serde(default)]
    pub memory_mb: i64,
    #[serde(default)]
    pub disks: Vec<Disk>,
    pub operatingsystem: Option<OperatingSystem>,
    /// Nothing was collected for this machine at all - the row worth looking
    /// at, and not the same as a machine whose disks were not reported.
    #[serde(default)]
    pub empty: bool,
}

/// What the agents found inside each machine, fleet-wide.
pub async fn fetch_hardware() -> Result<Vec<HardwareRow>, ApiError> {
    get_json::<Vec<HardwareRow>>("/api/hardware").await
}

/// One software title and how widely it is installed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SoftwareRow {
    pub softwares_id: i64,
    pub name: Option<String>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub installs: i64,
    #[serde(default)]
    pub computers: i64,
}

impl SoftwareRow {
    /// What to show for this title.
    ///
    /// Falling back to the id rather than a blank keeps an unnamed title
    /// findable: GLPI holds the row, so "software 473" is something that can
    /// be looked up, where an empty cell is not.
    pub fn label(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("software {}", self.softwares_id))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SoftwareReport {
    #[serde(default)]
    pub rows: Vec<SoftwareRow>,
    #[serde(default)]
    pub computers_covered: i64,
    #[serde(default)]
    pub installs: i64,
}

/// Every software title installed across the fleet, most widely first.
pub async fn fetch_software() -> Result<SoftwareReport, ApiError> {
    get_json::<SoftwareReport>("/api/software").await
}

/// One network port on a machine.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Port {
    pub id: i64,
    pub name: Option<String>,
    pub mac: Option<String>,
    pub instantiation_type: Option<String>,
    pub logical_number: Option<i64>,
    #[serde(default)]
    pub ips: Vec<String>,
    #[serde(default)]
    pub is_dynamic: bool,
}

impl Port {
    /// GLPI's instantiation_type without its "NetworkPort" prefix - Wifi
    /// rather than NetworkPortWifi. The prefix is on every value, so it
    /// distinguishes nothing and costs the column its width.
    pub fn kind(&self) -> String {
        self.instantiation_type
            .as_deref()
            .map(|t| t.strip_prefix("NetworkPort").unwrap_or(t).to_string())
            .unwrap_or_default()
    }
}

/// One machine's network ports. Mirrors the backend's NetworkRow.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NetworkRow {
    pub items_id: i64,
    pub computer: Option<String>,
    #[serde(default)]
    pub ports: Vec<Port>,
    #[serde(default)]
    pub empty: bool,
}

/// Every machine's network ports and addresses.
pub async fn fetch_network() -> Result<Vec<NetworkRow>, ApiError> {
    get_json::<Vec<NetworkRow>>("/api/network").await
}

// -------------------------------------------------------------------- logs
//
// Two of GLPI's own log files, read off disk by the backend. Only
// access-errors.log and api.log; the backend holds the allowlist and this
// side never constructs a path.
