//! Calls and response types for agents. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// Mirrors the backend's AgentStatus.
///
/// Deliberately duplicated rather than shared through a fourth crate: the
/// layout here follows RERAG, which has no shared crate. The cost is that
/// this struct and backend/src/glpi/agents.rs must be changed together -
/// every field is Option so a backend that adds or drops one degrades to a
/// blank cell instead of a failed parse.
// PartialEq is required, not cosmetic: Dioxus 0.7 memoizes components by
// comparing props, so a prop type without it fails to compile with
// "binary operation `==` cannot be applied" pointing at the component
// rather than at the struct.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AgentStatus {
    pub name: Option<String>,
    pub deviceid: Option<String>,
    pub last_contact: Option<String>,
    pub version: Option<String>,
    pub tag: Option<String>,
    pub remote_address: Option<String>,
    pub hours_since_contact: Option<i64>,
    pub stale: bool,

    /// Reporting, but nothing it sends is being stored. Defaults to false so
    /// a backend that predates this field degrades to the old two states
    /// rather than failing to parse.
    #[serde(default)]
    pub not_landing: bool,

    /// The linked Computer's name ("nixos"), shown in place of the deviceid
    /// the agent is named after. Option, so an older backend gives a blank.
    #[serde(default)]
    pub computer_name: Option<String>,
}

pub async fn fetch_agents() -> Result<Vec<AgentStatus>, ApiError> {
    get_json::<Vec<AgentStatus>>("/api/agents").await
}

/// One entity this account may read. Mirrors the backend's Entity.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Entity {
    pub id: i64,
    pub name: Option<String>,
    pub completename: Option<String>,
}

impl Entity {
    /// What to show for this entity.
    ///
    /// The full path first: once entities nest, two sites can each hold a
    /// "Workstations" and the bare name identifies neither. Falling back to
    /// the id rather than an empty string keeps a malformed row visible - a
    /// scope line with a blank in it is worse than one admitting "entity 7".
    pub fn label(&self) -> String {
        self.completename
            .clone()
            .or_else(|| self.name.clone())
            .unwrap_or_else(|| format!("entity {}", self.id))
    }
}

/// The entities this account can read. Everything else the app shows is
/// filtered to these, invisibly - see components/scope_note.rs.
pub async fn fetch_entities() -> Result<Vec<Entity>, ApiError> {
    get_json::<Vec<Entity>>("/api/entities").await
}

/// One group this account may read. Mirrors the backend's Group.
///
/// Every field is `Option` for the reason the whole api module is: a backend
/// that drops a field degrades this to a blank rather than a failed parse.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Group {
    pub id: i64,
    pub name: Option<String>,
    pub completename: Option<String>,
    pub comment: Option<String>,
}

impl Group {
    /// What to show for this group.
    ///
    /// The tree path first, for the reason `Entity::label` prefers it: groups
    /// nest, so two branches can each hold a "Support" and the bare name
    /// identifies neither.
    pub fn label(&self) -> String {
        self.completename
            .clone()
            .or_else(|| self.name.clone())
            .unwrap_or_else(|| format!("group {}", self.id))
    }
}

/// The groups this account can read, filtered to its profile and entities
/// like every other collection here.
pub async fn fetch_groups() -> Result<Vec<Group>, ApiError> {
    get_json::<Vec<Group>>("/api/groups").await
}

/// GLPI returns related records as objects, not strings.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Named {
    pub name: Option<String>,
}

impl Named {
    /// The name, or an empty string. Used in table cells, where a missing
    /// relation should leave a blank rather than the word "None".
    pub fn label(v: &Option<Named>) -> String {
        v.as_ref().and_then(|n| n.name.clone()).unwrap_or_default()
    }
}

/// Mirrors the backend's ComputerStatus.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ComputerStatus {
    pub id: i64,
    pub name: Option<String>,
    pub serial: Option<String>,
    pub last_inventory_update: Option<String>,
    pub hours_since_inventory: Option<i64>,
    pub is_dynamic: Option<bool>,
    pub manufacturer: Option<Named>,
    pub model: Option<Named>,
    #[serde(rename = "type")]
    pub kind: Option<Named>,
    pub entity: Option<Named>,

    /// No agent reports for this machine, so nothing will ever update it.
    pub orphaned: bool,
}

/// Mirrors the backend's ComputerReport.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ComputerReport {
    pub computers: Vec<ComputerStatus>,
    /// Soft-deleted machines GLPI was asked to leave out. `None` means the
    /// count could not be established, which is NOT the same as zero - the
    /// page says so rather than implying nothing was hidden.
    pub deleted_excluded: Option<usize>,
}

/// Every live computer, orphans first, with a count of what was left out.
///
/// Soft-deleted machines are excluded by GLPI rather than here. They used to
/// come through: GLPI applies no default `is_deleted` restriction, and a
/// deleted machine has no agent reporting for it, so it arrived flagged as
/// orphaned - the one state this page exists to raise.
pub async fn fetch_computers() -> Result<ComputerReport, ApiError> {
    get_json::<ComputerReport>("/api/computers").await
}
