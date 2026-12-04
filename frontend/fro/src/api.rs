//! Fetch helpers for every backend endpoint, as in RERAG's api.rs.
//!
//! Components never call reqwest themselves. One module knows the paths and
//! the response shapes, so a backend change lands in one file rather than in
//! whichever component happened to be fetching.
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};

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

/// Absolute URL for a backend path, resolved against the page's own origin.
///
/// reqwest compiled to wasm32 goes through the browser's fetch, but it still
/// parses the URL with `url::Url` first, and that REJECTS a relative path -
/// there is no base. The failure surfaces as the single phrase "builder
/// error", with no mention of the URL, so it reads like a misconfigured
/// client rather than a malformed address.
///
/// The backend serves this bundle, so its origin is always the right base and
/// nothing needs configuring. Same origin also means no CORS. RERAG's api.rs
/// guesses a port here because its frontend can run under `dx serve` on an
/// origin the backend does not own.
///
/// This app does have that split under `just dev-frontend`, and still does not
/// guess: Dioxus.toml proxies /api from the dev server to the backend, so the
/// page origin is the right base in both cases. Keeping the guess out of here
/// means there is one way URLs are built and no dev-only branch to be wrong
/// about - the difference is config in one file rather than a condition in
/// this one.
pub fn api_url(path: &str) -> String {
    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    format!("{origin}{path}")
}

/// Every registered agent with this app's staleness judgement, most overdue
/// first - the backend sorts, because the reason to open the page is to find
/// what stopped reporting.
///
/// The error is a String because the only thing the UI does with it is show
/// it. It carries GLPI's own message through the backend's 502, which is the
/// difference between "GLPI refused the token" and "no agents exist".
/// Every GET goes through here, so the three outcomes are decided once.
///
/// STATUS BEFORE BODY, and that order is the whole point. Calling `.json()`
/// straight on the response - which all 21 of these did until 2026-11-18 -
/// makes every non-2xx a decode failure, because an error envelope is never
/// the struct the caller wanted. That labelled two unrelated things as
/// version skew: a 404 for a path this build calls and the backend does not
/// have, which is roughly right, and a 502 because GLPI is down, which sends
/// the reader off to rebuild the wrong thing entirely.
async fn get_json<T: serde::de::DeserializeOwned>(path: &str) -> Result<T, ApiError> {
    let r = reqwest::get(api_url(path))
        .await
        .map_err(|e| ApiError::Unreachable(e.to_string()))?;

    let status = r.status();
    if !status.is_success() {
        let body = r.text().await.unwrap_or_default();
        return Err(ApiError::upstream(status, body));
    }

    let v = r.json::<T>().await.map_err(ApiError::unreadable)?;
    SKEW.store(false, Ordering::Relaxed);
    Ok(v)
}

/// Whether the LAST decode outcome was a failure. Set on one, cleared by any
/// success.
///
/// It latched until 2026-11-18 and the argument for that was wrong in one
/// direction: when the stale half is the deployed backend, a redeploy fixes
/// the mismatch under a page that is still open, and a latch goes on
/// accusing it for ever. Clearing on success makes the banner say what is
/// true now rather than what was ever true, and a skew that is still real
/// re-arms within a poll because the failing endpoint keeps failing.
///
/// Checking status before decoding (see `get_json`) is what makes this safe:
/// without it a 502 from GLPI being down also landed here, and flapping a
/// *wrong* label is worse than latching it.
static SKEW: AtomicBool = AtomicBool::new(false);

/// True once any fetch anywhere has failed to decode.
///
/// A plain atomic rather than a `GlobalSignal`, and that is not a style
/// choice: a signal write from inside a fetch future runs outside the Dioxus
/// runtime, which kills the task. The first attempt did exactly that and left
/// every page stuck on "Loading..." for ever - a worse failure than the one
/// being reported, and invisible to the type system.
///
/// The cost is that this is not reactive: a dot already on screen picks it up
/// on its next render rather than the instant it flips. That is enough. The
/// page whose own fetch failed re-renders immediately and says so itself, and
/// the status light re-renders on its 30-second poll and whenever its panel
/// is opened.
pub fn skew_seen() -> bool {
    SKEW.load(Ordering::Relaxed)
}

/// Why a fetch failed, because the two reasons are opposite news.
///
/// `Unreachable` is the backend: the request never got out, or nothing
/// answered it. `Unreadable` is THIS APP: the backend answered, the status
/// was accepted, and the body did not fit the struct waiting for it. That is
/// version skew between the bundle in the browser and the binary serving it -
/// every upstream is healthy.
///
/// WHICH OF THE TWO IS OLDER IS NOT KNOWABLE FROM HERE, and pretending
/// otherwise cost a wrong instruction on the day this was written: the text
/// told the reader to reload while the stale half was the deployed backend,
/// where reloading can never help. A backend older than the bundle answers a
/// path it does not have with the SPA fallback - index.html, 200 - and
/// parsing a web page as JSON lands here. So the wording names the
/// disagreement and gives both remedies rather than guessing a direction.
///
/// They were one `String` until 2026-11-18, and the cost was not cosmetic.
/// Every page rendered either as "Could not reach the backend", which is
/// false when the backend just answered with 200; and the status light
/// counted a decode failure as the DATABASE being degraded, so a stale
/// bundle presented as a fault in MariaDB and sent the reader to the wrong
/// system entirely. A skew is this app's fault and has to say so.
#[derive(Clone, PartialEq, Debug)]
pub enum ApiError {
    /// Nothing answered.
    Unreachable(String),
    /// It answered with a status this app did not ask for, and said why.
    /// Its own sentence, not a guess made from the number.
    Upstream(u16, String),
    /// It answered 2xx; this bundle could not read the reply.
    Unreadable(String),
}

impl ApiError {
    /// Build an `Unreadable` and record it app-wide.
    ///
    /// The recording is the point. The status light polls four endpoints of
    /// its own, so a skew met by any OTHER fetch - an agent list, a perf
    /// reading, the variables table - used to leave the dot green while the
    /// page under it said the bundle and the backend disagree. Same
    /// contradiction the two variants exist to end, one level up.
    fn unreadable<E: std::fmt::Display>(e: E) -> Self {
        SKEW.store(true, Ordering::Relaxed);
        ApiError::Unreadable(e.to_string())
    }

    /// Build an `Upstream`, preferring the backend's own words over the
    /// status number - "no such endpoint: /api/x" beats "404".
    ///
    /// Three fallbacks deep because a refusal can arrive with nothing in it:
    /// this server answers a GET on a POST-only route with 405 and a body of
    /// zero bytes, which would otherwise render as "405: " and say less than
    /// the number alone.
    fn upstream(status: reqwest::StatusCode, body: String) -> Self {
        let msg = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .filter(|m| !m.trim().is_empty())
            .or_else(|| {
                let t = body.trim();
                (!t.is_empty()).then(|| t.chars().take(200).collect())
            })
            .unwrap_or_else(|| {
                status
                    .canonical_reason()
                    .unwrap_or("no message")
                    .to_string()
            });
        ApiError::Upstream(status.as_u16(), msg)
    }

    /// True when the fault is this app's, not an upstream's.
    pub fn is_skew(&self) -> bool {
        matches!(self, ApiError::Unreadable(_))
    }

    /// True when the backend answered and refused.
    pub fn is_upstream(&self) -> bool {
        matches!(self, ApiError::Upstream(..))
    }
}

impl std::fmt::Display for ApiError {
    /// The bare message. Callers own the framing, because what to say about
    /// a skew depends on whether there is room to say "reload".
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unreachable(m) | ApiError::Unreadable(m) => write!(f, "{m}"),
            ApiError::Upstream(status, m) => write!(f, "{status}: {m}"),
        }
    }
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

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Health {
    pub status: String,
    pub version: String,
    /// Where GLPI itself lives, so info panels can link into its screens.
    pub glpi_url: String,
}

/// Liveness, plus the GLPI address.
///
/// The status dot and the error bar only care whether this succeeded; the
/// body matters just enough to build links, and every field is read through
/// serde so a shape change degrades rather than being treated as "down".
pub async fn fetch_health() -> Result<Health, ApiError> {
    get_json::<Health>("/api/health").await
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

/// Why a log has no lines. Mirrors `logs::State` in the backend, including
/// the tag/content shape, so the three "nothing to show" cases stay
/// distinguishable all the way to the screen - absent, empty and unreadable
/// lead to three different fixes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state", content = "detail")]
pub enum LogState {
    Ok,
    Absent,
    Empty,
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LogResponse {
    /// False when the backend has no GLPI_INV_LOG_DIR. Distinct from a
    /// configured directory the kernel refuses - see LogState::Unreadable.
    pub configured: bool,
    #[serde(flatten)]
    pub tail: Option<LogTail>,
    pub allowed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LogTail {
    pub file: String,
    #[serde(flatten)]
    pub state: LogState,
    pub lines: Vec<String>,
    pub bytes: u64,
    /// The file was longer than the window read, so earlier lines are absent.
    pub truncated: bool,
}

/// The tail of one of GLPI's logs.
pub async fn fetch_log(file: &str) -> Result<LogResponse, ApiError> {
    get_json::<LogResponse>(&format!("/api/logs/{file}")).await
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LogEntry {
    pub file: String,
    pub bytes: u64,
    /// Whether the backend will serve this file's contents. Comes from the
    /// backend's own allowlist, so this side keeps no copy of it.
    pub readable: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LogListResponse {
    pub configured: bool,
    pub entries: Vec<LogEntry>,
    /// Set when the directory could not be listed. An empty `entries` with no
    /// error is an empty directory, which is a different answer.
    pub error: Option<String>,
}

/// What logs GLPI's directory actually holds.
pub async fn fetch_logs() -> Result<LogListResponse, ApiError> {
    get_json::<LogListResponse>("/api/logs").await
}

/// What the MariaDB instance behind GLPI reports about itself.
///
/// Every field is `Option` or defaulted for the reason the whole file is: a
/// backend one version ahead must degrade to a blank cell, not a parse
/// failure that blanks the page.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct ServerFacts {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub flavour: String,
    #[serde(default)]
    pub uptime_seconds: u64,
    #[serde(default)]
    pub variables: Vec<ServerSetting>,
    #[serde(default)]
    pub engines: Vec<(String, String)>,
    #[serde(default)]
    pub glpi_tables: u64,
    #[serde(default)]
    pub glpi_bytes: u64,
    #[serde(default)]
    pub glpi_other_engines: Vec<(String, String)>,
}

/// One of the ten settings on the server panel. Mirrors the backend's
/// ServerSetting - `origin` is the field the panel is really for, since a
/// value equal to its default says nothing about whether anyone chose it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct ServerSetting {
    pub name: String,
    pub value: String,
    /// None where the server publishes no default. Not a divergence - there
    /// is nothing on the other side to differ from.
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct MariadbReport {
    /// False when the app has no database URL. The page says so rather than
    /// rendering an empty table - "not configured" and "nothing found" are
    /// opposite answers.
    #[serde(default)]
    pub configured: bool,
    pub facts: Option<ServerFacts>,
}

/// One of GLPI's rule collections, counted.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RuleCollection {
    #[serde(default)]
    pub rule_type: String,
    /// GLPI's own label, translated by the install rather than by this app.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub active: usize,
    /// Rules that refuse an import rather than letting it through. Zero for
    /// every collection but the import one, where it is the whole point.
    #[serde(default)]
    pub denies: usize,
    /// Rules carrying GLPI's "Skip remaining rules" action. Structurally zero
    /// for a collection that already stops at the first match, which is why
    /// the import tile does not report it.
    #[serde(default)]
    pub stops: usize,
    /// The rules themselves, in GLPI's ranking order. Empty from a backend
    /// that does not send them yet, which renders as a link with nothing
    /// under it rather than as a failed page.
    #[serde(default)]
    pub rules: Vec<RuleSummary>,
}

/// One rule, as much of it as can be read without interpreting it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RuleSummary {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ranking: i64,
    #[serde(default)]
    pub is_active: bool,
    /// Sets `_ignore_import`: this one can refuse a submission outright.
    #[serde(default)]
    pub denies: bool,
    #[serde(default)]
    pub criteria: usize,
    #[serde(default)]
    pub actions: usize,
}

/// The rule collections the Rules page tiles.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RulesReport {
    /// False when GLPI served no rule collections at all. Not the same as
    /// empty collections, which is an answer.
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub collections: Vec<RuleCollection>,
    /// Rule types GLPI declined to serve - a 403, meaning the account's
    /// profile lacks READ on them. Their rules exist and are not in the counts
    /// above, which is why this is rendered rather than ignored.
    #[serde(default)]
    pub refused: Vec<String>,
}

impl RulesReport {
    /// One collection by GLPI's identifier. The tiles ask by name rather than
    /// by position: the order is GLPI's and is not promised to anyone.
    pub fn collection(&self, rule_type: &str) -> Option<&RuleCollection> {
        self.collections.iter().find(|c| c.rule_type == rule_type)
    }
}

/// One plugin as the server describes it. Every field defaulted, like the
/// rest of this module: a backend that stops sending one degrades to a blank
/// cell instead of failing the whole panel.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Plugin {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub maturity: String,
    /// None for a plugin compiled into the server binary, which is all of
    /// them on this install.
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub load_option: String,
    #[serde(default)]
    pub description: String,
}

/// The plugins of one type, grouped and ordered by the backend.
///
/// The page does not sort these: largest group first is the backend's
/// decision and re-sorting here would be two orders of the same list.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct PluginType {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub plugins: Vec<Plugin>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct PluginsReport {
    /// False when the app has no database URL, exactly as MariadbReport uses
    /// it: six empty groups and "cannot look" are opposite answers.
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub types: Vec<PluginType>,
}

/// One plotted point.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusPoint {
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub value: f64,
}

/// One counter over the window, already a rate where it needed to become one.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusSeries {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub label: String,
    /// This app's explanation, for the panel's info button. None for a
    /// counter it has no note on.
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub gauge: bool,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub latest: f64,
    #[serde(default)]
    pub peak: f64,
    #[serde(default)]
    pub readings: usize,
    #[serde(default)]
    pub points: Vec<StatusPoint>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusHistory {
    #[serde(default)]
    pub hours: u32,
    /// The oldest sample found, which is not the window start: a sampler
    /// started an hour ago has an hour of history.
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub samples: usize,
    /// Seconds from the oldest sample to the newest. None with fewer than
    /// two samples.
    #[serde(default)]
    pub span_seconds: Option<u64>,
    /// Counters the backend expects that the sampler is not writing.
    #[serde(default)]
    pub missing: Vec<String>,
    #[serde(default)]
    pub series: Vec<StatusSeries>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct StatusHistoryReport {
    #[serde(default)]
    pub configured: bool,
    /// The window the backend actually served, by name. The page labels from
    /// this rather than from what it requested, so an unknown name in the URL
    /// shows as the day it was answered with.
    #[serde(default)]
    pub window: String,
    /// How many days the sampler keeps. Why a year-long window can hold two
    /// weeks of data, which is a fact about the sampler and not about the
    /// server having been quiet.
    #[serde(default)]
    pub kept_days: u32,
    /// False when nothing is sampling yet - no schema, no event, or the
    /// scheduler off. Not the same as a window with no samples in it.
    #[serde(default)]
    pub sampling: bool,
    #[serde(default)]
    pub history: Option<StatusHistory>,
}

/// One of this backend's own routes, and what it costs to answer.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RouteTiming {
    /// The matched route, so a parameterised path stays one row.
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub sampled: usize,
    #[serde(default)]
    pub median_ms: f64,
    #[serde(default)]
    pub p95_ms: f64,
    #[serde(default)]
    pub max_ms: f64,
    #[serde(default)]
    pub last_ms: f64,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SelfTimingReport {
    #[serde(default)]
    pub uptime_seconds: u64,
    #[serde(default)]
    pub routes: Vec<RouteTiming>,
}

/// Whether the slow query log is on and where it writes.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub threshold_seconds: f64,
    #[serde(default)]
    pub log_output: String,
    /// Readable over SQL. Without it there is nothing for the button to run.
    #[serde(default)]
    pub to_table: bool,
    #[serde(default)]
    pub to_file: bool,
    #[serde(default)]
    pub file: String,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogReport {
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub settings: Option<SlowLogSettings>,
}

/// One logged query. `rows_examined` against `rows_sent` is the field pair
/// worth reading - the duration says it was slow, the ratio says why.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowQuery {
    #[serde(default)]
    pub start_time: String,
    #[serde(default)]
    pub seconds: f64,
    #[serde(default)]
    pub lock_seconds: f64,
    #[serde(default)]
    pub rows_sent: u64,
    #[serde(default)]
    pub rows_examined: u64,
    #[serde(default)]
    pub db: String,
    #[serde(default)]
    pub sql_text: String,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogEntries {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub entries: Vec<SlowQuery>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct SlowLogEntriesReport {
    #[serde(default)]
    pub configured: bool,
    /// False when log_output omits TABLE: the table is then empty by design,
    /// which is not the same as nothing being slow.
    #[serde(default)]
    pub to_table: bool,
    #[serde(default)]
    pub limit: u32,
    #[serde(default)]
    pub entries: Option<SlowLogEntries>,
}

/// One attribute of a GLPI table, carrying each property a client shows for
/// it.
///
/// Duplicates the backend's struct deliberately, as every type here does, and
/// every field is `Option` or defaulted for the same reason: a backend that
/// drops a field should blank one cell rather than fail the whole page.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Attribute {
    #[serde(default)]
    pub position: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub datatype: String,
    /// None where the type takes no parenthesised part, as `timestamp` does.
    #[serde(default)]
    pub length_set: Option<String>,
    #[serde(default)]
    pub unsigned: bool,
    #[serde(default)]
    pub allow_null: bool,
    #[serde(default)]
    pub zerofill: bool,
    /// None is the designer's "No default" - nothing to fall back on, so the
    /// attribute must be given a value. Distinct from a default of NULL.
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub collation: Option<String>,
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub virtuality: Option<String>,
    #[serde(default)]
    pub invisible: bool,
    #[serde(default)]
    pub compressed: bool,
    /// PRI, MUL, UNI or empty - what the designer draws as key icons.
    #[serde(default)]
    pub key: String,
}

/// One property, as the backend sends it: heading, where its value is read
/// from, and what it means.
///
/// A tuple rather than a struct because that is the shape the backend's const
/// is in, and naming it twice would be two places to keep in step.
pub type AttributeProperty = (String, String, String);

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct AttributesReport {
    /// False when the app has no database URL. Applies to `attributes` only -
    /// `properties` is the app's own list and arrives either way.
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub table: String,
    /// How many tables the schema holds, so the page can say what this one is
    /// one of. None when the database cannot be read.
    #[serde(default)]
    pub tables_total: Option<usize>,
    #[serde(default)]
    pub attributes: Vec<Attribute>,
    #[serde(default)]
    pub properties: Vec<AttributeProperty>,
}

/// One group of InnoDB settings. The grouping is the backend's, and the
/// order of the groups is the order they are rendered in - the panel does
/// not sort them, because the order is a reading order rather than
/// alphabetical.
/// One setting, with the server's own description of it when the server has
/// one. `help` is None for the two this server reports but does not
/// document; the panel says that rather than showing an empty button.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbSetting {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub help: Option<String>,
    /// Startup-only on this server - 31 of 137. The row renders as text.
    #[serde(default)]
    pub read_only: bool,
    /// Every value the server will accept, for booleans and enums. Empty for
    /// everything else, which is what makes it the test for "does this row
    /// get a dropdown".
    #[serde(default)]
    pub options: Vec<String>,
    /// The server's own word: BOOLEAN, ENUM, BIGINT UNSIGNED, DOUBLE,
    /// VARCHAR and so on. Anything this app does not recognise falls back to
    /// a text box rather than to nothing.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub min: Option<String>,
    #[serde(default)]
    pub max: Option<String>,
    #[serde(default)]
    pub block: Option<String>,
    #[serde(default)]
    pub default: Option<String>,
    /// What the startup file asks for, if it names this setting. None means
    /// a restart hands it back to my.cnf and the compiled default; a value
    /// differing from `value` means the file and the running server disagree.
    #[serde(default)]
    pub persisted: Option<String>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbGroup {
    pub category: String,
    #[serde(default)]
    pub variables: Vec<InnodbSetting>,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbReport {
    #[serde(default)]
    pub configured: bool,
    /// Whether the backend will accept a change at all. False is the default
    /// and the panel says why rather than hiding its controls.
    #[serde(default)]
    pub writes_enabled: bool,
    /// Where persisted settings are written. None means no startup file is
    /// configured, and the panel says a change lasts until the next restart
    /// rather than offering to keep it.
    #[serde(default)]
    pub persist_path: Option<String>,
    #[serde(default)]
    pub groups: Vec<InnodbGroup>,
}

/// What a write did: what was asked for, and what the server reports now.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct InnodbChange {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub requested: String,
    #[serde(default)]
    pub value: String,
}

/// One system variable, with the tier the backend put it in.
///
/// `tier` is the backend's word and is rendered as given. Classifying here
/// too would mean two lists of names drifting apart, and the backend's is
/// the one with tests behind it.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Variable {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub tier: String,
    /// What it is for, as against `tier`, which is what changing it costs.
    /// The backend's opinion - see its `vargroup` module. Defaulted like the
    /// rest, so a backend that has not got this field yet degrades to one
    /// unnamed group rather than failing to parse.
    #[serde(default)]
    pub group: String,
    /// Whether SET GLOBAL can touch this at all, which is NOT `!read_only`:
    /// a SESSION ONLY variable reports READ_ONLY = NO and still has no global
    /// value. 13 rows on this server sit in the live tier and cannot be set.
    #[serde(default)]
    pub settable: bool,
    /// The server's own word for the type, which decides the control.
    #[serde(default)]
    pub kind: String,
    /// Everything an enum or boolean accepts. Empty for everything else, and
    /// the reason a select can never propose a value the server refuses.
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub min: Option<String>,
    #[serde(default)]
    pub max: Option<String>,
    #[serde(default)]
    pub default: Option<String>,
    /// Why this one needs confirming first, when it does. The backend decides
    /// and sends the text - duplicating the list here would be two lists.
    #[serde(default)]
    pub hazard: Option<String>,
    /// What the startup file asks for, when it names this variable.
    ///
    /// Beside `value`, not instead of it: a line in that file is what the
    /// NEXT start applies, and the running server can have been set to
    /// something else since. The two disagreeing is the finding.
    #[serde(default)]
    pub persisted: Option<String>,
}

/// Every system variable the server has, in one response.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct VariablesReport {
    #[serde(default)]
    pub configured: bool,
    /// Whether this backend accepts writes at all. False is the default, so a
    /// backend too old to say anything is read as refusing - the safe way for
    /// that guess to be wrong.
    #[serde(default)]
    pub writes_enabled: bool,
    /// Where a kept value is written, if anywhere. None means nothing can
    /// outlive a restart, and the page says so rather than offering a Keep
    /// control that writes to nothing.
    #[serde(default)]
    pub persist_path: Option<String>,
    #[serde(default)]
    pub variables: Vec<Variable>,
}

/// Keep a variable across restarts, or stop keeping it.
///
/// `Some(value)` writes it into the file MariaDB replays at startup; None
/// drops the line and leaves the running server exactly as it is - what
/// changes is the next start, not this one.
pub async fn persist_variable(name: &str, value: Option<&str>) -> Result<(), String> {
    let req =
        reqwest::Client::new().post(api_url(&format!("/api/mariadb/variables/{name}/persist")));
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

/// What came back from trying to set a variable.
///
/// The confirm case is not an error and must not render as one: nothing has
/// gone wrong, the server is intact, and what is being asked for is a second
/// press with the consequence in view.
pub enum SetOutcome {
    Done(VariableChange),
    NeedsConfirmation(String),
}

/// What a write did, and whether it survives a restart.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct VariableChange {
    #[serde(default)]
    pub value: String,
    /// Whether the startup file now carries it too. Setting keeps by
    /// default, so false means there was nowhere to keep it - which the row
    /// has to say, because the change itself did happen.
    #[serde(default)]
    pub kept: bool,
}

/// Set one system variable on the running server.
///
/// `confirm` is only consulted for the nine names the backend guards; for
/// everything else the first request is the only one. The 409 that asks for
/// it is deliberately distinguished from the 400 that means the value itself
/// is wrong, because they need opposite things from the reader.
pub async fn set_variable(name: &str, value: &str, confirm: bool) -> Result<SetOutcome, String> {
    let r = reqwest::Client::new()
        .post(api_url(&format!("/api/mariadb/variables/{name}")))
        .json(&serde_json::json!({ "value": value, "confirm": confirm }))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if r.status().is_success() {
        return r
            .json::<VariableChange>()
            .await
            .map(SetOutcome::Done)
            .map_err(|e| e.to_string());
    }

    let status = r.status();
    let body = r.json::<serde_json::Value>().await.ok();
    if status == reqwest::StatusCode::CONFLICT {
        if let Some(w) = body
            .as_ref()
            .and_then(|v| v.get("warning"))
            .and_then(|w| w.as_str())
        {
            return Ok(SetOutcome::NeedsConfirmation(w.to_string()));
        }
    }
    Err(body
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
        .unwrap_or_else(|| status.to_string()))
}

/// The whole variable space, about 700 rows. Its own request for the same
/// reason the InnoDB one is: only the tier pages read it, and the panels
/// that load with the page must not pay for it.
pub async fn fetch_variables() -> Result<VariablesReport, ApiError> {
    get_json::<VariablesReport>("/api/mariadb/variables").await
}

/// Every InnoDB setting the server has, grouped. Its own request rather than
/// part of the facts: 137 rows that only one panel reads.
pub async fn fetch_innodb() -> Result<InnodbReport, ApiError> {
    get_json::<InnodbReport>("/api/mariadb/innodb").await
}

/// Set one InnoDB setting, and report what it became.
///
/// The only request this app makes that is not a GET. A refusal comes back
/// as 400 with the reason in `error`, and that sentence is what the panel
/// shows: the server's own objection beats anything this layer could invent
/// about why a value was not taken.
pub async fn set_innodb(name: &str, value: &str) -> Result<InnodbChange, String> {
    let r = reqwest::Client::new()
        .post(api_url(&format!("/api/mariadb/innodb/{name}")))
        .json(&serde_json::json!({ "value": value }))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if r.status().is_success() {
        return r.json::<InnodbChange>().await.map_err(|e| e.to_string());
    }
    // The body carries the reason; the status alone would reduce "takes one
    // of OFF, ON" to "400".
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

/// Keep a setting across restarts, or stop keeping it.
///
/// `Some(value)` writes it into the file MariaDB replays at startup; None
/// drops the line, leaving the running server exactly as it is - what is
/// being changed is the next restart, not this one.
pub async fn persist_innodb(name: &str, value: Option<&str>) -> Result<(), String> {
    let url = api_url(&format!("/api/mariadb/innodb/{name}/persist"));
    let req = reqwest::Client::new().post(url);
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

/// What scripts/db-restart.sh said.
///
/// `code` is the script's own exit status and the UI reads it rather than the
/// HTTP status: 0 done, 2 misuse, 3 not possible on this operating system, 4
/// tried and failed. 3 is not an error - on NixOS it is the normal answer for
/// the settings link, and what comes back is the instructions.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct RestartRun {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub preview: bool,
}

/// Ask the backend to run the restart script.
///
/// `preview` sets DRY_RUN in the script, which prints the commands and runs
/// nothing - that is what both links do first, so nothing restarts until a
/// second, separate click.
pub async fn db_restart(
    mode: &str,
    settings: &[String],
    preview: bool,
) -> Result<RestartRun, String> {
    let body = serde_json::json!({ "mode": mode, "settings": settings, "preview": preview });
    let res = reqwest::Client::new()
        .post(api_url("/api/db/restart"))
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let msg = res
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str().map(String::from)))
            .unwrap_or_else(|| status.to_string());
        return Err(msg);
    }
    res.json::<RestartRun>().await.map_err(|e| e.to_string())
}

/// Ask the backend to open HeidiSQL on its saved "testdb" session.
///
/// Returns the backend's one-line confirmation. The session itself - the
/// everyday one with port 3307 - is HeidiSQL's, saved in its own settings.
pub async fn heidi_testdb() -> Result<String, String> {
    let res = reqwest::Client::new()
        .post(api_url("/api/heidi/testdb"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let ok = res.status().is_success();
    let status = res.status();
    let v = res.json::<serde_json::Value>().await.ok();
    let field = |k: &str| {
        v.as_ref()
            .and_then(|v| v.get(k).and_then(|e| e.as_str().map(String::from)))
    };
    if ok {
        Ok(field("message").unwrap_or_else(|| "HeidiSQL is opening.".to_string()))
    } else {
        Err(field("error").unwrap_or_else(|| status.to_string()))
    }
}

/// Ask the backend to copy the main MariaDB into the test one.
///
/// The answer has RestartRun's shape - code, output, script, preview - and
/// the same exit-code scheme, so it reuses the type. `preview` runs the
/// script with DRY_RUN: it lists what would be replaced and changes nothing,
/// and is allowed even when the backend's copy flag is off.
pub async fn db_copy_test(preview: bool) -> Result<RestartRun, String> {
    let res = reqwest::Client::new()
        .post(api_url("/api/db/copy-test"))
        .json(&serde_json::json!({ "preview": preview }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let msg = res
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str().map(String::from)))
            .unwrap_or_else(|| status.to_string());
        return Err(msg);
    }
    res.json::<RestartRun>().await.map_err(|e| e.to_string())
}

/// One timed thing: an endpoint of GLPI's, or a query of the kind its pages
/// run. Every field optional-by-default for the usual reason - a backend
/// that grows a field should not fail the page that has not learned it yet.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Timing {
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub best_ms: f64,
    #[serde(default)]
    pub median_ms: f64,
    #[serde(default)]
    pub worst_ms: f64,
    #[serde(default)]
    pub error: Option<String>,
}

/// A derived reading with the figures it came from. No verdicts: the
/// backend formats the value and names its inputs, and what counts as good
/// is the reader's call on their own workload.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct Gauge {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub detail: String,
}

/// One of GLPI's scheduled tasks, timed by GLPI itself.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct CronTask {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub frequency: i64,
    /// GLPI's own column: 0 disabled, 1 waiting, 2 running.
    #[serde(default)]
    pub state: i64,
    #[serde(default)]
    pub last_run: Option<String>,
    #[serde(default)]
    pub avg_seconds: f64,
    #[serde(default)]
    pub max_seconds: f64,
    #[serde(default)]
    pub runs: i64,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct TableSize {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rows: i64,
    #[serde(default)]
    pub kib: i64,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct PerfReport {
    #[serde(default)]
    pub glpi_url: String,
    #[serde(default)]
    pub php: Option<String>,
    #[serde(default)]
    pub http: Vec<Timing>,
    #[serde(default)]
    pub query: Option<Timing>,
    #[serde(default)]
    pub samples: usize,
    #[serde(default)]
    pub engine: Vec<Gauge>,
    #[serde(default)]
    pub cron: Vec<CronTask>,
    #[serde(default)]
    pub tables: Vec<TableSize>,
    #[serde(default)]
    pub total_kib: i64,
    #[serde(default)]
    pub total_tables: i64,
}

/// Measured on request, never cached: the page is for reloading after a
/// change, and a cached number answers the question the reader asked before
/// they made it.
pub async fn fetch_perf() -> Result<PerfReport, ApiError> {
    get_json::<PerfReport>("/api/perf").await
}

pub async fn fetch_mariadb() -> Result<MariadbReport, ApiError> {
    get_json::<MariadbReport>("/api/mariadb").await
}

pub async fn fetch_plugins() -> Result<PluginsReport, ApiError> {
    get_json::<PluginsReport>("/api/mariadb/plugins").await
}

pub async fn fetch_rules() -> Result<RulesReport, ApiError> {
    get_json::<RulesReport>("/api/rules").await
}

/// One structural fault on one rule. Mirrors backend `glpi::rule_audit::Finding`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleFinding {
    #[serde(default)]
    pub rule_type: String,
    #[serde(default)]
    pub rules_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ranking: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub other_id: Option<i64>,
    #[serde(default)]
    pub other_name: Option<String>,
    #[serde(default)]
    pub source: String,
}

/// One collection's audit. Mirrors backend `glpi::rule_audit::CollectionAudit`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleCollectionAudit {
    #[serde(default)]
    pub rule_type: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub active: usize,
    #[serde(default)]
    pub stops_on_first_match: Option<bool>,
    /// Set when the collection could not be read. Never render as clean.
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub findings: Vec<RuleFinding>,
}

pub async fn fetch_rule_audit() -> Result<Vec<RuleCollectionAudit>, ApiError> {
    get_json::<Vec<RuleCollectionAudit>>("/api/rules/audit").await
}

/// One computer the stale-agent rule matches. Mirrors backend
/// `glpi::rule_runner::StaleAgentMatch`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StaleAgentMatch {
    #[serde(default)]
    pub computers_id: i64,
    #[serde(default)]
    pub computer_name: Option<String>,
    #[serde(default)]
    pub agent_name: Option<String>,
    #[serde(default)]
    pub days_silent: Option<i64>,
    #[serde(default)]
    pub status_name: Option<String>,
    #[serde(default)]
    pub already_done: bool,
}

/// Mirrors backend `glpi::rule_runner::StaleAgentPlan`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StaleAgentPlan {
    #[serde(default)]
    pub days: i64,
    #[serde(default)]
    pub target_status_id: Option<i64>,
    #[serde(default)]
    pub target_status_name: Option<String>,
    #[serde(default)]
    pub problem: Option<String>,
    #[serde(default)]
    pub writes_enabled: bool,
    #[serde(default)]
    pub matches: Vec<StaleAgentMatch>,
}

/// Mirrors backend `glpi::rule_runner::ApplyResult`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleApplyResult {
    #[serde(default)]
    pub computers_id: i64,
    #[serde(default)]
    pub computer_name: Option<String>,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    /// Defaults to true so an older backend, which has no log, does not
    /// raise a "not logged" warning on every row.
    #[serde(default = "yes")]
    pub logged: bool,
}

fn yes() -> bool {
    true
}

/// One row of glpi_inv.rule_actions. Mirrors backend `glpi::rule_log::Action`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleAction {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub items_id: i64,
    #[serde(default)]
    pub item_name: Option<String>,
    #[serde(default)]
    pub field: String,
    #[serde(default)]
    pub old_value: Option<String>,
    #[serde(default)]
    pub new_value: Option<String>,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuleActionLog {
    /// False when the backend has no database: no log, not an empty one.
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub actions: Vec<RuleAction>,
}

pub async fn fetch_rule_action_log() -> Result<RuleActionLog, ApiError> {
    get_json::<RuleActionLog>("/api/rules/runner/log").await
}

pub async fn fetch_stale_agent_plan() -> Result<StaleAgentPlan, ApiError> {
    get_json::<StaleAgentPlan>("/api/rules/runner/stale-agent").await
}

/// Applies the stale-agent rule. The backend re-plans from fresh data, so
/// nothing is sent but the request itself.
pub async fn apply_stale_agent() -> Result<Vec<RuleApplyResult>, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/rules/runner/stale-agent/apply"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = r.status();
    let body = r.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        let msg = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_else(|| format!("{status}: {body}"));
        return Err(msg);
    }
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

pub async fn fetch_attributes() -> Result<AttributesReport, ApiError> {
    get_json::<AttributesReport>("/api/mariadb/attributes").await
}

pub async fn fetch_slow_log() -> Result<SlowLogReport, ApiError> {
    get_json::<SlowLogReport>("/api/mariadb/slow-log").await
}

/// The windows the history page offers, matching the backend's own list.
///
/// Duplicated deliberately, like every other type in this module: the pair
/// drifting apart degrades to the backend serving its default, which the page
/// then draws and labels from the response rather than from what it asked for.
pub const HISTORY_WINDOWS: [&str; 4] = ["day", "week", "month", "year"];

/// One window by name, or the default.
///
/// The name reaches this from the URL, so it is matched against the list
/// rather than interpolated: a window is one of four words, and anything else
/// is a stale bookmark to answer with the day rather than a string to pass on
/// into a query parameter.
pub fn history_window(asked: &str) -> &'static str {
    let asked = asked.trim().to_ascii_lowercase();
    HISTORY_WINDOWS
        .iter()
        .find(|w| **w == asked)
        .copied()
        .unwrap_or(HISTORY_WINDOWS[0])
}

pub async fn fetch_status_history(window: &str) -> Result<StatusHistoryReport, ApiError> {
    let window = history_window(window);
    get_json::<StatusHistoryReport>(&format!("/api/mariadb/history?window={window}")).await
}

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

pub async fn fetch_php_history(window: &str) -> Result<StatusHistoryReport, ApiError> {
    let window = history_window(window);
    get_json::<StatusHistoryReport>(&format!("/api/php/history?window={window}")).await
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

pub async fn fetch_self_timing() -> Result<SelfTimingReport, ApiError> {
    get_json::<SelfTimingReport>("/api/self-timing").await
}

/// The query behind the perf tile's button. Separate from the settings
/// because it costs a full scan of a CSV table and the settings do not.
pub async fn fetch_slow_log_entries() -> Result<SlowLogEntriesReport, ApiError> {
    get_json::<SlowLogEntriesReport>("/api/mariadb/slow-log/entries").await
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

/// One saved report definition.
///
/// Every field `Option` or `#[serde(default)]` for the reason the whole file
/// follows: a backend that drifts should blank a cell, never fail the parse.
#[derive(Clone, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct ReportDef {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    /// `None` means every item type carrying the grouped field.
    #[serde(default)]
    pub itemtypes: Option<Vec<String>>,
    #[serde(default)]
    pub group_by: String,
    #[serde(default)]
    pub rollup: bool,
    /// Owner types counted through their link tables, in a second table.
    #[serde(default)]
    pub relations: Option<Vec<String>>,
    /// Column name to required value. `None` when there are none.
    #[serde(default)]
    pub filters: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    pub is_active: bool,
}

#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct ReportList {
    #[serde(default)]
    pub definitions: Vec<ReportDef>,
    /// Whether GLPI_INV_REPORT_WRITES is set on the backend. The form is
    /// hidden when it is not, rather than shown and answered 403 on submit.
    #[serde(default)]
    pub writes_enabled: bool,
}

pub async fn fetch_reports() -> Result<ReportList, ApiError> {
    get_json::<ReportList>("/api/reports").await
}

/// Saves a definition. The backend's own `error` is lifted out of the body:
/// a refused definition says which field is wrong and in what way, and that
/// sentence belongs beside the field rather than in a status code.
pub async fn create_report(def: &ReportDef) -> Result<(), String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/reports"))
        .json(&report_body(def))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    api_result(r).await
}

/// Replaces a saved definition in place, keeping its id - and so its GLPI
/// menu entry and any link to it.
pub async fn update_report(id: i64, def: &ReportDef) -> Result<(), String> {
    let r = reqwest::Client::new()
        .put(api_url(&format!("/api/reports/{id}")))
        .json(&report_body(def))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    api_result(r).await
}

/// The backend's `NewReport`: everything but the id and `is_active`.
fn report_body(def: &ReportDef) -> serde_json::Value {
    serde_json::json!({
        "name": def.name,
        "itemtypes": def.itemtypes,
        "group_by": def.group_by,
        "rollup": def.rollup,
        "relations": def.relations,
        "filters": def.filters,
    })
}

pub async fn delete_report(id: i64) -> Result<(), String> {
    let r = reqwest::Client::new()
        .delete(api_url(&format!("/api/reports/{id}")))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    api_result(r).await
}

/// Success, or the backend's `error` string, or the bare status.
async fn api_result(r: reqwest::Response) -> Result<(), String> {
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

/// What the schema map was last built from. Every field `Option`, like the
/// rest of this file, so a drifting backend leaves a blank rather than a
/// failed parse.
#[derive(serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct SchemaMapSummary {
    pub generated_at: Option<String>,
    pub glpi_version: Option<String>,
    pub database: Option<String>,
    pub tables: Option<usize>,
    pub links: Option<usize>,
    pub menu_entries: Option<usize>,
}

/// The current schema map's summary. The backend builds the map on first
/// request, so the first call after a restart takes a few seconds.
pub async fn fetch_schema_summary() -> Result<SchemaMapSummary, ApiError> {
    get_json("/api/schema-map/summary").await
}

/// Rebuild the schema map from the current database and GLPI source.
/// Nothing is written anywhere; the backend replaces its in-memory copy.
pub async fn regenerate_schema_map() -> Result<SchemaMapSummary, String> {
    let res = reqwest::Client::new()
        .post(api_url("/api/schema-map/regenerate"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        let status = res.status();
        let msg = res
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str().map(String::from)))
            .unwrap_or_else(|| status.to_string());
        return Err(msg);
    }
    res.json::<SchemaMapSummary>()
        .await
        .map_err(|e| e.to_string())
}

// ------------------------------------------------------------- SQL reports

/// A saved SQL report: one read-only SELECT the swcat plugin renders in GLPI.
#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct SqlReport {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub date_mod: Option<String>,
    /// The latest run in GLPI (previews here do not count).
    #[serde(default)]
    pub last_run: Option<String>,
    #[serde(default)]
    pub last_ms: Option<u32>,
    #[serde(default)]
    pub last_rows: Option<u32>,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct SqlReportList {
    #[serde(default)]
    pub reports: Vec<SqlReport>,
    /// False until the updated swcat plugin has run once in GLPI.
    #[serde(default)]
    pub table_present: bool,
    /// Whether GLPI_INV_SQL_REPORT_WRITES is set.
    #[serde(default)]
    pub writes_enabled: bool,
    #[serde(default)]
    pub preview_rows: Option<usize>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct SqlPreview {
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<Option<String>>>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub ms: Option<u64>,
}

pub async fn fetch_sql_reports() -> Result<SqlReportList, ApiError> {
    get_json::<SqlReportList>("/api/sql-reports").await
}

/// Runs a query read-only on the backend. The error is the backend's own
/// sentence: why the query was refused, or MariaDB's message.
pub async fn preview_sql(query: &str) -> Result<SqlPreview, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/sql-reports/preview"))
        .json(&serde_json::json!({ "query": query }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(api_result(r).await.err().unwrap_or_default());
    }
    r.json::<SqlPreview>().await.map_err(|e| e.to_string())
}

/// Creates (`id` None) or replaces a saved SQL report.
pub async fn save_sql_report(
    id: Option<i64>,
    name: &str,
    query: &str,
    comment: &str,
    is_active: bool,
) -> Result<(), String> {
    let body = serde_json::json!({
        "name": name, "query": query, "comment": comment, "is_active": is_active,
    });
    let c = reqwest::Client::new();
    let req = match id {
        None => c.post(api_url("/api/sql-reports")),
        Some(id) => c.put(api_url(&format!("/api/sql-reports/{id}"))),
    };
    let r = req.json(&body).send().await.map_err(|e| e.to_string())?;
    api_result(r).await
}

pub async fn delete_sql_report(id: i64) -> Result<(), String> {
    let r = reqwest::Client::new()
        .delete(api_url(&format!("/api/sql-reports/{id}")))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    api_result(r).await
}

// ---------------------------------------------------------- report builder UI

/// The parts of the schema map the graphical builder needs. Columns are the
/// backend's tuples: name, type, nullable, default.
#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct MapTable {
    #[serde(default)]
    pub t: String,
    #[serde(default)]
    pub c: Vec<(String, String, u8, Option<String>)>,
    /// Outgoing links: (column, target table).
    #[serde(default)]
    pub o: Vec<(String, String)>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct MapLabel {
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct MapInfo {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, serde::Deserialize)]
pub struct BuilderSchema {
    #[serde(default)]
    pub tables: Vec<MapTable>,
    #[serde(default)]
    pub labels: std::collections::BTreeMap<String, std::collections::BTreeMap<String, MapLabel>>,
    #[serde(default)]
    pub info: std::collections::BTreeMap<String, MapInfo>,
}

pub async fn fetch_builder_schema() -> Result<BuilderSchema, ApiError> {
    get_json::<BuilderSchema>("/api/schema-map").await
}

/// Turns the builder's choices into SQL on the backend, which checks every
/// name against the live catalogue. The error is the backend's sentence.
pub async fn build_sql(spec: &serde_json::Value) -> Result<String, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/sql-reports/build"))
        .json(spec)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(api_result(r).await.err().unwrap_or_default());
    }
    let v = r
        .json::<serde_json::Value>()
        .await
        .map_err(|e| e.to_string())?;
    v.get("sql")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .ok_or_else(|| "The backend returned no SQL.".to_string())
}

// ----------------------------------------------------------- php-fpm pools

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
