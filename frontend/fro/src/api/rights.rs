//! Calls and response types for rights. Split out of api.rs on 2026-12-04;
//! the same areas as backend/src/api/.
use super::*;

/// Mirrors the backend's SessionInfo.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SessionInfo {
    pub profile_name: Option<String>,
    pub profile_interface: Option<String>,
    pub entity_name: Option<String>,
    pub entity_recursive: Option<bool>,
    pub right_agent: Option<i64>,
    pub right_entity: Option<i64>,
}

/// The GLPI identity this app is using.
pub async fn fetch_session() -> Result<SessionInfo, ApiError> {
    get_json::<SessionInfo>("/api/session").await
}

/// One permission bit of a right. Mirrors the backend's RightBit.
///
/// `writes` comes from the backend rather than being inferred from `name`
/// here. The two agree for every bit GLPI defines today, but only because the
/// write bits happen to be the ones not called READ*; deciding it locally
/// would let a badge's colour contradict the write-capable count the moment
/// that stopped holding.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RightBit {
    pub name: String,
    pub writes: bool,
}

/// One GLPI right. Mirrors the backend's RightEntry.
///
/// `value` is the authoritative figure and `bits` is a reading of it; both are
/// shown, because a decoded name is only as good as the constant table behind
/// it and the raw number is what GLPI's own form and source use.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RightEntry {
    pub name: String,
    pub value: i64,
    pub bits: Vec<RightBit>,

    /// Bits beyond GLPI's twelve global constants. Genuine permissions this
    /// app cannot name - modules define their own - so they are shown as a
    /// number rather than hidden. See backend/src/glpi/rights.rs.
    pub unnamed_bits: i64,
    pub writes: bool,

    /// GLPI stores a row for this right on this profile. False means there is
    /// no row - which denies exactly as a stored zero does, but is a different
    /// statement: a zero is a decision taken in the profile form, an absent
    /// row is a right that form never offered here.
    pub recorded: bool,

    /// Where this right sits in GLPI's profile form. None when the committed
    /// taxonomy does not cover it - either the dump has not been run, or the
    /// right genuinely has no row on the form.
    pub tab: Option<String>,
    pub group: Option<String>,
}

impl RightEntry {
    /// Granted at all. A right GLPI lists with a value of 0 is a right the
    /// profile does not have.
    pub fn granted(&self) -> bool {
        self.value != 0
    }
}

/// One profile's rights. Mirrors the backend's ProfileRights.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ProfileRights {
    pub id: i64,
    pub name: Option<String>,
    pub interface: Option<String>,
    pub is_default: bool,

    /// The profile this app's own session runs under - the one every other
    /// page is actually working through.
    pub is_active: bool,
    pub entries: Vec<RightEntry>,
}

impl ProfileRights {
    /// What to show for this profile. Falls back to the id rather than a blank:
    /// a selector with an empty entry in it is worse than one admitting
    /// "profile 7".
    pub fn label(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("profile {}", self.id))
    }

    pub fn granted(&self) -> usize {
        self.entries.iter().filter(|e| e.granted()).count()
    }

    pub fn writes(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.granted() && e.writes)
            .count()
    }
}

/// One right a call depends on. Mirrors the backend's CallRight.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CallRight {
    pub name: String,

    /// None when GLPI records no entry for this right on the profile - which
    /// denies, like a zero, but is not a value somebody set.
    pub value: Option<i64>,
    pub satisfied: bool,
}

/// One feature a call serves. Mirrors the backend's CallFeature.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CallFeature {
    pub name: String,

    /// What the call contributes, where it is not the whole feature.
    pub role: Option<String>,
}

/// One of this app's calls, judged against the active profile. Mirrors the
/// backend's CallStatus.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CallStatus {
    pub path: String,
    pub api: String,

    /// Every feature this call serves. A call appears under each of them, so
    /// one blocked right visibly breaks more than one page.
    pub features: Vec<CallFeature>,
    pub rights: Vec<CallRight>,
    pub satisfied: bool,
}

/// Mirrors the backend's RightsReport.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RightsReport {
    pub active_profile_id: Option<i64>,
    pub profiles: Vec<ProfileRights>,
    pub calls: Vec<CallStatus>,

    /// Right names the committed taxonomy covers. Zero means grouping is off
    /// and the flat list is shown.
    pub taxonomy_rights: usize,

    /// Rights GLPI's form offers that no profile records a value for. Not a
    /// fault: GLPI ships at least one, and an unrecorded right is simply
    /// denied.
    pub form_only_rights: Vec<String>,
}

/// Every right of every profile in GLPI.
pub async fn fetch_rights() -> Result<RightsReport, ApiError> {
    get_json::<RightsReport>("/api/rights").await
}

/// One authorization: a profile this account may use, on one entity.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Authorization {
    pub entity: String,
    pub profile: String,
    pub interface: String,
    pub is_recursive: bool,
    /// GLPI activates exactly one profile per session; this is that one.
    pub is_active: bool,
    pub right_agent: i64,
    pub right_entity: i64,
}

/// Every authorization the account holds, active one first.
pub async fn fetch_authorizations() -> Result<Vec<Authorization>, ApiError> {
    get_json::<Vec<Authorization>>("/api/authorizations").await
}

/// One observation inside a posture tile.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Finding {
    /// "ok", "attention" or "unknown". Kept as a string rather than an enum:
    /// a state this build does not recognise should render as unknown, not
    /// fail the whole page to a parse error.
    pub state: String,
    pub label: String,
    pub detail: String,
    /// Path into GLPI where this is changed, relative to its base URL.
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PostureTile {
    pub id: String,
    pub title: String,
    pub state: String,
    pub findings: Vec<Finding>,
    pub cannot_check: String,
}

/// The four posture tiles.
pub async fn fetch_posture() -> Result<Vec<PostureTile>, ApiError> {
    get_json::<Vec<PostureTile>>("/api/posture").await
}

/// One service in GLPI's own status check. Mirrors the backend's Service.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StatusService {
    pub name: String,
    /// "ok", "attention" or "unknown".
    pub state: String,
    /// GLPI's own word, carried unmapped so a value this build does not know
    /// still reaches the screen.
    pub raw: Option<String>,
}

/// GLPI's own health. Mirrors the backend's system_status::Report.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SystemStatus {
    /// The rollup across every service. Note this is GLPI's `glpi.status`,
    /// which is the global figure and NOT the GLPI service's own health.
    pub overall: String,
    /// GLPI's schema-version check - its actual health.
    pub schema_state: String,
    pub schema_defined: Option<String>,
    pub schema_installed: Option<String>,
    /// GLPI served the anonymous view, so the schema fields above mean
    /// nothing. A finding in itself: this app is reading with less authority
    /// than it should have.
    pub redacted: bool,
    pub stuck: Vec<String>,
    pub errored: Vec<String>,
    pub crontask_state: String,
    pub crontask_summary: Option<String>,
    pub services: Vec<StatusService>,
    pub cannot_check: String,
}

/// GLPI's own health, including automatic actions that stopped running.
pub async fn fetch_system_status() -> Result<SystemStatus, ApiError> {
    get_json::<SystemStatus>("/api/system-status").await
}

/// One login session. Mirrors the backend's sessions::LoginSession.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LoginSession {
    pub id: Option<i64>,
    pub login_session_uid: Option<String>,
    pub user: Option<String>,
    pub user_id: Option<i64>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub auth_type: Option<i64>,
    /// Decoded by the backend, so both halves cannot disagree about what 9
    /// means.
    pub auth_label: String,
    pub logged_in_at: Option<String>,
    pub logged_out_at: Option<String>,
    /// When the session was last used. More telling than the sign-in time for
    /// an API client, whose sign-in never changes while it keeps working.
    pub last_activity_at: Option<String>,
    pub logout_reason: Option<String>,
    pub revoker: Option<String>,
}

/// Mirrors the backend's sessions::Report.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LoginSessionReport {
    /// "fleet", "self_only" or "unknown" - how much of GLPI's session list
    /// this account was actually shown. A short list under "self_only" means
    /// nothing about who else is logged in.
    pub scope: String,
    pub sessions: Vec<LoginSession>,
    pub cannot_check: String,
}

/// Who is inside GLPI, with the scope the answer was given under.
pub async fn fetch_login_sessions() -> Result<LoginSessionReport, ApiError> {
    get_json::<LoginSessionReport>("/api/login-sessions").await
}

// No Infocom client here, deliberately. The backend serves
// /api/infocom/{itemtype}/{id}, but Infocom has no collection route in GLPI,
// so there is no fleet-wide view of it - and every page in this app is
// fleet-wide. Showing it would mean one request per machine, which is the
// shape CLAUDE.md rules out and the reason the inventory pages read v1
// collections instead. A per-asset panel needs a selected asset, and no page
// has a selection yet; adding one is a design change rather than wiring.
