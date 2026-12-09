//! HTTP handlers for rights - split out of api/mod.rs on 2026-12-04.
use super::*;

/// The GLPI identity this app is actually using.
///
/// Worth a page of its own: a 403 from the HL API never names the missing
/// right, and GLPI activates exactly one profile per session regardless of
/// how many authorizations the account holds.
pub(super) async fn session(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let raw = state.glpi.get("session").await?;
    Ok(Json(SessionInfo::from_value(&raw)))
}

/// How many ProfileRight rows to ask v1 for.
///
/// 899 on a stock install - nine profiles at about a hundred rights each - so
/// this is roughly a tenfold margin. It is not a target.
///
/// Two independent guards sit behind it, and both are deliberate. `Legacy::get`
/// refuses any collection v1 served only partly, which is the real protection
/// and catches every call. `from_legacy` separately refuses a row count that
/// reaches this limit, because it is a pure function that must not hand back a
/// short rights list whatever it is fed - a right missing because it was never
/// fetched reads exactly like a right that was never granted.
pub(super) const RIGHT_ROW_LIMIT: usize = 10_000;

/// Every right of every profile in GLPI, not just the session's own.
///
/// Runs against v1, because v2.3 cannot answer this: `ProfileRight` has no HL
/// route, and the session blob covers only the active profile - and reports 21
/// ordinary profile columns as rights with value 0 while doing it. Both are
/// laid out in glpi::rights.
pub(super) async fn rights(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    // Which profile this app is actually working under. Read from v2.3, which
    // is the API every other page uses, so this reports the session those
    // pages really run in rather than the separate v1 one opened below.
    let active_profile_id = state
        .glpi
        .get("session")
        .await?
        .get("active_profile")
        .and_then(|p| p.get("id"))
        .and_then(|x| x.as_i64());

    // A second handle, so the closure can own one while with_session borrows
    // the other. Arc::clone is a refcount bump, not a copy of the client.
    let inner = Arc::clone(&state);
    let report = state
        .legacy
        .with_session(|session| async move {
            let out = collect_rights(&inner.legacy, &session, active_profile_id).await;
            (session, out)
        })
        .await?;
    Ok(Json(report))
}

pub(super) async fn collect_rights(
    legacy: &Legacy,
    session: &crate::glpi::legacy::Session,
    active_profile_id: Option<i64>,
) -> anyhow::Result<RightsReport> {
    let arr = |v: serde_json::Value| v.as_array().cloned().unwrap_or_default();

    // Explicit ranges: v1 applies a default limit and truncates past it -
    // measured, a rangeless ProfileRight returns 15 of 899 rows. These are
    // generous rather than tight because Legacy::get now REFUSES a truncated
    // collection, so a range that turns out too small fails loudly and names
    // the number to raise instead of shortening a list.
    let profiles = arr(legacy.get(session, "Profile", Some("0-999")).await?);
    let range = format!("0-{}", RIGHT_ROW_LIMIT - 1);
    let rights = arr(legacy.get(session, "ProfileRight", Some(&range)).await?);

    RightsReport::from_legacy(&profiles, &rights, active_profile_id, RIGHT_ROW_LIMIT)
}

/// One authorization: a profile this account may use, on one entity.
#[derive(Serialize)]
pub(super) struct Authorization {
    entity: String,
    profile: String,
    /// "central" or "helpdesk". The rights this app needs cannot exist on a
    /// helpdesk profile at all - the section is absent from GLPI's form.
    interface: String,
    /// Whether entities below this one are included. Not visible through the
    /// v2.3 API for any account, including the caller's own.
    is_recursive: bool,
    /// GLPI activates exactly one profile per session, so this is the one
    /// actually in force; the others are merely available.
    is_active: bool,
    right_agent: i64,
    right_entity: i64,
}

/// Every authorization this account holds, with the two rights each profile
/// grants.
///
/// The question the Status page could not previously answer: not "something
/// is missing" but "this profile, on this entity, is the one to fix". It
/// needs four collections that v2.3 does not expose, so it runs against v1 -
/// see glpi::legacy.
pub(super) async fn authorizations(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    // A second handle, so the closure can own one while with_session borrows
    // the other. Arc::clone is a refcount bump, not a copy of the client.
    let inner = Arc::clone(&state);
    let rows: Vec<Authorization> = state
        .legacy
        .with_session(|session| async move {
            let out = collect_authorizations(&inner.legacy, &session).await;
            (session, out)
        })
        .await?;
    Ok(Json(rows))
}

pub(super) async fn collect_authorizations(
    legacy: &Legacy,
    session: &crate::glpi::legacy::Session,
) -> anyhow::Result<Vec<Authorization>> {
    use anyhow::Context;

    let full = legacy.get(session, "getFullSession", None).await?;
    let me = full
        .get("session")
        .and_then(|s| s.get("glpiID"))
        .and_then(|v| v.as_i64())
        .context("getFullSession returned no glpiID")?;
    let active_profile = full
        .get("session")
        .and_then(|s| s.get("glpiactiveprofile"))
        .and_then(|p| p.get("id"))
        .and_then(|v| v.as_i64());

    // Explicit ranges throughout, for the reason in collect_rights: v1 limits
    // by default, and Legacy::get refuses anything it served only partly.
    let arr = |v: serde_json::Value| v.as_array().cloned().unwrap_or_default();
    let links = arr(legacy.get(session, "Profile_User", Some("0-999")).await?);
    let profiles = arr(legacy.get(session, "Profile", Some("0-999")).await?);
    let entities = arr(legacy.get(session, "Entity", Some("0-999")).await?);
    let rights = arr(legacy.get(session, "ProfileRight", Some("0-9999")).await?);

    let num = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_i64());
    let text = |v: &serde_json::Value, k: &str| {
        v.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string()
    };

    let right_for = |profile_id: i64, name: &str| -> i64 {
        rights
            .iter()
            .find(|r| num(r, "profiles_id") == Some(profile_id) && text(r, "name") == name)
            .and_then(|r| num(r, "rights"))
            .unwrap_or(0)
    };

    let mut out = Vec::new();
    for link in links.iter().filter(|l| num(l, "users_id") == Some(me)) {
        let Some(pid) = num(link, "profiles_id") else {
            continue;
        };
        let eid = num(link, "entities_id");

        let profile = profiles.iter().find(|p| num(p, "id") == Some(pid));
        let entity = entities.iter().find(|e| num(e, "id") == eid);

        out.push(Authorization {
            entity: entity
                .map(|e| {
                    let c = text(e, "completename");
                    if c.is_empty() {
                        text(e, "name")
                    } else {
                        c
                    }
                })
                .unwrap_or_else(|| format!("entity {}", eid.unwrap_or(-1))),
            profile: profile
                .map(|p| text(p, "name"))
                .unwrap_or_else(|| format!("profile {pid}")),
            interface: profile.map(|p| text(p, "interface")).unwrap_or_default(),
            // v1 sends 1/0, not a JSON bool.
            is_recursive: num(link, "is_recursive").unwrap_or(0) != 0,
            is_active: Some(pid) == active_profile,
            right_agent: right_for(pid, "agent"),
            right_entity: right_for(pid, "entity"),
        });
    }

    // The profile actually in force first; it is the one a reader is looking
    // for when something is refused.
    out.sort_by_key(|a| std::cmp::Reverse(a.is_active));
    Ok(out)
}

/// Security posture: four tiles, each judged by glpi::posture from data GLPI
/// already reports.
///
/// One handler rather than four, and one legacy session rather than several:
/// the tiles are read together, and GLPI allocates server-side state per
/// session that must be handed back.
pub(super) async fn security_posture(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    // v2.3 first - if these fail the whole page is wrong anyway, and failing
    // before opening a legacy session means there is none to leak.
    let users_raw = state.glpi.get("Administration/User").await?;
    let agents_raw = state.glpi.get("Inventory/Agent").await?;
    let session_raw = state.glpi.get("session").await?;
    let active_profile_id = session_raw
        .get("active_profile")
        .and_then(|p| p.get("id"))
        .and_then(|v| v.as_i64());

    let inner = Arc::clone(&state);
    let (report, auths, config) = state
        .legacy
        .with_session(|session| async move {
            let out = async {
                let report = collect_rights(&inner.legacy, &session, active_profile_id).await?;
                let auths = collect_authorizations(&inner.legacy, &session).await?;
                let config = inner.legacy.get(&session, "getGlpiConfig", None).await?;
                anyhow::Ok((report, auths, config))
            }
            .await;
            (session, out)
        })
        .await?;

    let cfg = config.get("cfg_glpi");
    let cfg_str = |k: &str| cfg.and_then(|c| c.get(k)).and_then(|v| v.as_str());
    // GLPI returns config values as STRINGS, including numeric ones:
    // system_user comes back as "6", not 6. Taking as_i64() alone yields None
    // and the caller silently loses the setting - which is how GLPI's own
    // system account stayed flagged on this page after being excluded.
    let cfg_i64 = |k: &str| {
        cfg.and_then(|c| c.get(k)).and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        })
    };
    // GLPI writes these as 1/0, and has used strings for them historically.
    let cfg_bool = |k: &str| {
        cfg.and_then(|c| c.get(k)).and_then(|v| {
            v.as_bool()
                .or_else(|| v.as_i64().map(|n| n != 0))
                .or_else(|| v.as_str().map(|s| s != "0" && !s.is_empty()))
        })
    };

    let active = report.profiles.iter().find(|p| p.is_active);
    let write_rights: Vec<String> = active
        .map(|p| {
            p.entries
                .iter()
                // `writes` travels with the bit on purpose - see RightBit.
                // Re-deriving it from the right's name here would be the
                // exact split that comment warns about.
                .filter(|e| e.bits.iter().any(|b| b.writes))
                .map(|e| e.name.clone())
                .collect()
        })
        .unwrap_or_default();

    let spare: Vec<String> = auths
        .iter()
        .filter(|a| !a.is_active)
        .map(|a| format!("{} on {}", a.profile, a.entity))
        .collect();

    let access = posture::access(&posture::AccessInput {
        profile_name: active.and_then(|p| p.name.as_deref()),
        interface: active.and_then(|p| p.interface.as_deref()),
        write_rights,
        spare_authorizations: spare,
    });

    let users: Vec<posture::UserRow> = collection(&users_raw)
        .iter()
        .map(|u| {
            let text = |k: &str| u.get(k).and_then(|v| v.as_str()).map(str::to_string);
            let flag = |k: &str| u.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
            posture::UserRow {
                id: u.get("id").and_then(|v| v.as_i64()).unwrap_or(-1),
                name: text("username")
                    .or_else(|| text("name"))
                    .unwrap_or_default(),
                is_active: flag("is_active"),
                is_deleted: flag("is_deleted"),
                last_login: text("last_login"),
                password_changed: text("date_password_change"),
            }
        })
        .collect();

    let agents: Vec<(String, Option<String>)> = collection(&agents_raw)
        .iter()
        .map(|a| {
            let text = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_string);
            (
                text("name")
                    .or_else(|| text("deviceid"))
                    .unwrap_or_default(),
                text("version"),
            )
        })
        .collect();

    Ok(Json(vec![
        access,
        posture::accounts(&users, cfg_i64("system_user")),
        posture::exposure(&posture::ExposureInput {
            bind: &state.bind,
            url_base: cfg_str("url_base"),
            enable_api: cfg_bool("enable_api"),
            enable_api_login_credentials: cfg_bool("enable_api_login_credentials"),
            db: state.db.as_ref().map(|d| d.link),
        }),
        posture::versions(cfg_str("version"), &agents),
    ]))
}

/// GLPI's own health, including the automatic actions that quietly stopped.
///
/// The same failure this dashboard was built for, one layer down: a scheduled
/// job that stopped running looks exactly like one with nothing to do. GLPI
/// does report it and nothing here read it until now. See
/// glpi::system_status for the three ways this endpoint misleads a careless
/// reader.
pub(super) async fn system_status(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(crate::glpi::system_status::fetch(&state.glpi).await?))
}

/// Who is currently inside GLPI, and whether that list is the whole truth.
///
/// New in 12.0.1. `/All` answers 200 whether or not this account may see
/// every user's sessions, narrowing silently when it may not, so the report
/// carries the scope it was actually given - see glpi::sessions.
pub(super) async fn login_sessions(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(crate::glpi::sessions::fetch(&state.glpi).await?))
}
