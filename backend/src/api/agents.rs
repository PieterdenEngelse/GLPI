//! HTTP handlers for agents - split out of api/mod.rs on 2026-12-04.
use super::*;

pub(super) async fn agents(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let raw = state.glpi.get("Inventory/Agent").await?;

    // Computers too, for the third failure state. An agent whose submissions
    // are all refused keeps a current last_contact - GLPI stamps it from the
    // metadata before the import rules run - so the only way to notice is
    // that the asset it points at stopped being updated. See
    // glpi::agents::not_landing.
    //
    // A failure here degrades rather than failing the page: without the
    // computer list every agent simply reports no inventory age, which the
    // check treats as "cannot say" and leaves unflagged. Losing one state is
    // better than losing the fleet view that already works.
    //
    // Live machines only, matching the Computers page. Two reasons, and the
    // second is the one that matters: a trashed asset is not one this agent
    // maintains, so its frozen inventory date would mark the agent as
    // not-landing; and every page here has to mean the same thing by "every
    // machine" or the two disagree about the same fleet.
    let live = crate::glpi::rsql::term("is_deleted", crate::glpi::rsql::Op::Eq, Some("0"));
    //
    // The same list supplies each agent's computer name, which the page shows
    // in place of the deviceid the agent is named after.
    let computers: std::collections::HashMap<i64, (Option<String>, Option<i64>)> = match state
        .glpi
        .get(&crate::glpi::rsql::with_filter("Assets/Computer", &live))
        .await
    {
        Ok(raw) => collection(&raw)
            .iter()
            .filter_map(|c| {
                let computer: Computer = serde_json::from_value(c.clone()).ok()?;
                // Re-checked locally, exactly as computers() does and for the
                // same reason: the filter above FAILS OPEN. GLPI drops a term
                // naming a field it does not know and answers 200 with the
                // whole collection, so a renamed `is_deleted` would quietly
                // refill this map with trashed machines' frozen inventory
                // dates - flagging every agent that points at one as
                // not-landing, which is the bug the filter exists to prevent.
                if computer.is_deleted == Some(true) {
                    return None;
                }
                let hours = computer.hours_since_inventory();
                Some((computer.id, (computer.name, hours)))
            })
            .collect(),
        Err(e) => {
            tracing::warn!(
                "no computer list, so no not-landing detection or computer names: {e:#}"
            );
            Default::default()
        }
    };

    let mut out = Vec::new();
    for item in collection(&raw) {
        // Skip rather than fail the whole request: one agent row GLPI
        // reports in an unexpected shape should not blank the dashboard.
        match serde_json::from_value::<Agent>(item.clone()) {
            Ok(a) => {
                // Only an agent attached to a Computer can be matched; GLPI
                // can attach one to other itemtypes, where an id collision
                // across types would otherwise read the wrong asset's age.
                let linked = (a.itemtype.as_deref() == Some("Computer"))
                    .then(|| a.items_id.and_then(|id| computers.get(&id).cloned()))
                    .flatten();
                let (computer_name, hours) = linked.unwrap_or_default();
                let mut status = a.status(state.stale_after_hours, hours);
                status.computer_name = computer_name;
                out.push(status);
            }
            Err(e) => tracing::warn!("skipping unparseable agent row: {e}; raw={item}"),
        }
    }

    // Most overdue first: the reason to open this page is to find what has
    // stopped reporting.
    out.sort_by_key(|s| std::cmp::Reverse(s.hours_since_contact.unwrap_or(i64::MAX)));
    Ok(Json(out))
}

/// The entities this account can read, so the page can state the scope of
/// everything else it shows. See glpi::entities for why this is on screen at
/// all rather than left implicit.
pub(super) async fn entities(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let raw = state.glpi.get("Administration/Entity").await?;

    let mut out = Vec::new();
    for item in collection(&raw) {
        // Skip rather than fail: one odd entity row should not cost the page
        // its scope line entirely.
        match serde_json::from_value::<Entity>(item.clone()) {
            Ok(e) => out.push(e),
            Err(e) => tracing::warn!("skipping unparseable entity row: {e}; raw={item}"),
        }
    }

    Ok(Json(out))
}

/// The groups this account can read.
///
/// Same shape as `entities` above, and deliberately so: one v2.3 collection,
/// each row parsed on its own, an unparseable row skipped rather than fatal.
/// A group list is a side panel on one view, so one odd row must not cost the
/// page.
///
/// An empty list is a real answer and not an error. A fresh GLPI has no
/// groups at all, which is exactly what the tile is there to show - the
/// frontend distinguishes "none" from "unreachable" because the backend
/// returns 502 with GLPI's own message for the second.
pub(super) async fn groups(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let raw = state.glpi.get("Administration/Group").await?;

    let mut out = Vec::new();
    for item in collection(&raw) {
        match serde_json::from_value::<Group>(item.clone()) {
            Ok(g) => out.push(g),
            Err(e) => tracing::warn!("skipping unparseable group row: {e}; raw={item}"),
        }
    }

    Ok(Json(out))
}

/// Computers, each marked with whether any agent reports for it.
///
/// Two upstream calls rather than one, and both must succeed. Rendering the
/// computer list with the agent list missing would mark every machine
/// orphaned - the page's alarm state - on nothing worse than a transient
/// failure. An error here is honest; a screen of false alarms is not.
pub(super) async fn computers(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let raw_agents = state.glpi.get("Inventory/Agent").await?;
    let covered: std::collections::HashSet<i64> = collection(&raw_agents)
        .iter()
        .filter_map(|a| {
            // Only agents attached to a Computer count. GLPI can attach an
            // agent to other itemtypes, and an id collision across types
            // would otherwise clear the wrong machine.
            let is_computer = a.get("itemtype").and_then(|v| v.as_str()) == Some("Computer");
            is_computer
                .then(|| a.get("items_id").and_then(|v| v.as_i64()))
                .flatten()
        })
        .collect();

    // Soft-deleted computers are excluded, by GLPI rather than here.
    //
    // GLPI has no default restriction on `is_deleted` - there is none in
    // Search.php or ResourceAccessor.php, and the schemas expose it as an
    // ordinary boolean - so an unfiltered Assets/Computer returns machines
    // sitting in GLPI's trash alongside live ones. That mattered more than a
    // stray row: a deleted machine has no agent reporting for it, so it would
    // be marked `orphaned`, which is the single state this page exists to
    // raise. Deleting a machine on purpose would have produced the page's
    // loudest alarm.
    //
    // `==0` and not `=isnottruthy=`: the column is `tinyint NOT NULL DEFAULT
    // '0'` in every definition in install/mysql, so there is no NULL to
    // catch, and `==0` works on 11.0.12 as well - `=isnottruthy=` is new in
    // 12.0.1. Equivalent here, and portable.
    let live = crate::glpi::rsql::term("is_deleted", crate::glpi::rsql::Op::Eq, Some("0"));
    let raw = state
        .glpi
        .get(&crate::glpi::rsql::with_filter("Assets/Computer", &live))
        .await?;

    let mut out = Vec::new();
    let mut filter_was_ignored = 0usize;
    for item in collection(&raw) {
        match serde_json::from_value::<Computer>(item.clone()) {
            Ok(c) => {
                // The same exclusion again, locally, because the server-side
                // filter FAILS OPEN.
                //
                // GLPI silently drops a filter term naming a field it does not
                // know and runs the query without it: `Search.php:443` pulls
                // `Error::UNKNOWN_PROPERTY` out of the set it throws on, so
                // only an unknown OPERATOR or a mapped property raise
                // RSQLException. Measured, not read: on this install
                // `filter=is_deletedX==0` returns the full collection with a
                // 200, identical to sending no filter at all.
                //
                // So if `is_deleted` is ever renamed, removed, or mistyped
                // here, GLPI hands back every machine including the trashed
                // ones and says nothing - reinstating the exact bug the filter
                // was added to fix. This guard makes that degrade to
                // "correct but one wasted round trip" instead of "wrong".
                if c.is_deleted == Some(true) {
                    filter_was_ignored += 1;
                    continue;
                }
                out.push(c.status(&covered))
            }
            Err(e) => tracing::warn!("skipping unparseable computer row: {e}; raw={item}"),
        }
    }

    // Count what was left out, and say so. Filtering silently is the same
    // mistake as rendering an empty list for an unreachable upstream: the
    // reader cannot tell a small fleet from a filtered one.
    //
    // A second walk, of a set that is normally empty - zero on this install.
    // A failure here degrades to "could not count" rather than failing the
    // page, because the list above is the answer and this is a footnote.
    let deleted_filter =
        crate::glpi::rsql::term("is_deleted", crate::glpi::rsql::Op::Ne, Some("0"));
    let deleted_excluded = match state
        .glpi
        .get(&crate::glpi::rsql::with_filter(
            "Assets/Computer",
            &deleted_filter,
        ))
        .await
    {
        // Counted locally for the same reason, and it matters more here: an
        // ignored filter returns the WHOLE collection, so trusting the row
        // count would report every machine in the fleet as deleted. Counting
        // the ones that actually say so turns that into a correct zero.
        Ok(v) => {
            let rows = collection(&v);
            // "Nobody said deleted" and "nobody could say" are different
            // answers. is_deleted carries x-rights-conditions like any other
            // field - the whole point of the field-gaps check is that GLPI
            // drops fields the account may not read from a successful 200 -
            // and the legacy API serves these tinyints as 0/1 rather than as
            // JSON booleans. Either way the filter below matches nothing and
            // the count would be a confident zero, which the Computers page
            // renders as "no machines were hidden": the one reading the
            // Option exists to prevent. Absent the field entirely, say None.
            let usable = rows
                .iter()
                .any(|item| item.get("is_deleted").is_some_and(|v| v.is_boolean()));
            if rows.is_empty() || usable {
                Some(
                    rows.iter()
                        .filter(|item| {
                            item.get("is_deleted").and_then(serde_json::Value::as_bool)
                                == Some(true)
                        })
                        .count(),
                )
            } else {
                tracing::warn!(
                    "is_deleted absent or not a boolean on {} rows; not claiming a count",
                    rows.len()
                );
                None
            }
        }
        Err(e) => {
            tracing::warn!("could not count deleted computers: {e:#}");
            None
        }
    };

    // Worth knowing about, because it means an upgrade moved a field name out
    // from under the filter. Not an error: the guard above already made the
    // answer correct, so this is a note rather than a failure.
    if filter_was_ignored > 0 {
        tracing::warn!(
            "GLPI returned {filter_was_ignored} soft-deleted computer(s) despite the \
             is_deleted filter, so it silently ignored the filter term - excluded them here \
             instead. Check that Assets/Computer still declares `is_deleted`."
        );
    }

    // Orphans first, then oldest inventory: both are reasons to look, and an
    // orphan is the worse one.
    out.sort_by_key(|c| {
        (
            std::cmp::Reverse(c.orphaned),
            std::cmp::Reverse(c.hours_since_inventory.unwrap_or(i64::MAX)),
        )
    });
    Ok(Json(ComputerReport {
        computers: out,
        deleted_excluded,
    }))
}

#[derive(Serialize)]
pub(super) struct ComputerReport {
    computers: Vec<crate::glpi::computers::ComputerStatus>,
    /// How many soft-deleted machines were filtered out, or `None` if that
    /// could not be established. `None` is not zero: the page says "could not
    /// count" rather than implying nothing was hidden.
    deleted_excluded: Option<usize>,
}

/// The computers this account can see, as id -> name.
///
/// Every inventory page is scoped by this rather than by what v1 happens to
/// return. v1 applies the same profile and entity filtering, so the two
/// should agree - but "should agree" is not the same as "agrees", and a page
/// built from the v1 tables alone would quietly widen if they ever diverged.
/// Taking the fleet from v2.3 means Hardware, Software, Network and Computers
/// all mean the same thing by "every machine".
///
/// Which is why the trash exclusion belongs here too. Computers and Agents
/// both drop deleted machines now; without the same cut, deleting a computer
/// in GLPI would remove it from those two pages while its disks, software and
/// network ports went on being listed as live fleet inventory - the three
/// /inv pages disagreeing with the rest about the same word.
pub(super) async fn visible_computers(
    state: &AppState,
) -> anyhow::Result<std::collections::HashMap<i64, String>> {
    let live = crate::glpi::rsql::term("is_deleted", crate::glpi::rsql::Op::Eq, Some("0"));
    let raw = state
        .glpi
        .get(&crate::glpi::rsql::with_filter("Assets/Computer", &live))
        .await?;
    Ok(collection(&raw)
        .iter()
        .filter_map(|c| {
            let computer: Computer = serde_json::from_value(c.clone()).ok()?;
            // And again locally, because the filter fails open. See
            // computers() for what GLPI does with a term it cannot resolve.
            if computer.is_deleted == Some(true) {
                return None;
            }
            // Named for the reader, not for GLPI: an unnamed asset still has
            // to be findable in the table.
            let name = computer
                .name
                .unwrap_or_else(|| format!("computer {}", computer.id));
            Some((computer.id, name))
        })
        .collect())
}

/// One asset's financial and administrative dates.
///
/// Per asset by necessity: Infocom has no collection route under Assets, so
/// there is no fleet view that would not cost a request per machine. A 404
/// from GLPI means the asset has no financial record - normal for a machine
/// created by inventory - and is reported as an absence rather than an error.
/// Returns a `Response` rather than `impl IntoResponse` so the bad-itemtype
/// branch can answer 400. `ApiError` is deliberately 502 - it exists to carry
/// GLPI's own failures through - and using it for a caller's mistake would
/// blame the upstream for a bad request.
pub(super) async fn infocom(
    State(state): State<Arc<AppState>>,
    axum::extract::Path((itemtype, id)): axum::extract::Path<(String, i64)>,
) -> Result<axum::response::Response, ApiError> {
    // Whitelisted against GLPI's own list rather than passed through. The
    // itemtype lands in a URL path, and GLPI's route only accepts these -
    // anything else would be a 404 from GLPI that reads like a broken
    // endpoint rather than a bad request.
    const ASSET_TYPES: &[&str] = &[
        "Cartridge",
        "CartridgeItem",
        "Consumable",
        "ConsumableItem",
        "Computer",
        "Monitor",
        "NetworkEquipment",
        "Peripheral",
        "Phone",
        "Printer",
        "Software",
        "Certificate",
        "Appliance",
        "Rack",
        "Enclosure",
        "PDU",
        "PassiveDCEquipment",
        "Cable",
    ];
    if !ASSET_TYPES.contains(&itemtype.as_str()) {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": format!("itemtype {itemtype} does not carry Infocom"),
                "accepts": ASSET_TYPES,
            })),
        )
            .into_response());
    }

    Ok(Json(crate::glpi::infocom::fetch(&state.glpi, &itemtype, id).await?).into_response())
}

/// What GLPI does on its own: to a ticket, change or problem, and to an
/// inventory submission arriving from an agent.
///
/// Through the API, not the database: `RuleController` models these, so the
/// counts arrive scoped to the caller's profile and entities the way every
/// other page's figures do. A COUNT over glpi_rules would be one query
/// instead of four requests and would quietly report rules the caller cannot
/// see.
/// The stale-agent rule's plan: which computers it matches now and what
/// applying would change. Read-only - the dry run, no flag.
///
/// Agents and computers come from v2.3 (Inventory/Agent, Assets/Computer),
/// so the plan is scoped to this account's entities: the same computers an
/// apply could change, and no others.
pub(super) async fn build_stale_agent_plan(
    state: &AppState,
) -> anyhow::Result<crate::glpi::rule_runner::StaleAgentPlan> {
    use crate::glpi::rule_runner::{
        plan_stale_agents, AgentInput, ComputerInput, StaleAgentPlan, STALE_AGENT,
    };

    let agents_raw = state.glpi.get("Inventory/Agent").await?;
    let agents: Vec<AgentInput> = collection(&agents_raw)
        .iter()
        .filter_map(|v| serde_json::from_value::<Agent>(v.clone()).ok())
        .map(|a| AgentInput {
            hours_since_contact: a.hours_since_contact(),
            name: a.name,
            itemtype: a.itemtype,
            items_id: a.items_id,
        })
        .collect();

    // Live machines only, re-checked locally: the filter fails open (see
    // agents()).
    let live = crate::glpi::rsql::term("is_deleted", crate::glpi::rsql::Op::Eq, Some("0"));
    let computers_raw = state
        .glpi
        .get(&crate::glpi::rsql::with_filter("Assets/Computer", &live))
        .await?;
    let computers: Vec<ComputerInput> = collection(&computers_raw)
        .iter()
        .filter_map(|v| serde_json::from_value::<Computer>(v.clone()).ok())
        .filter(|c| c.is_deleted != Some(true))
        .map(|c| ComputerInput {
            id: c.id,
            name: c.name,
            status_id: c.status.as_ref().and_then(|s| s.id).filter(|id| *id > 0),
            status_name: c.status.and_then(|s| s.name),
        })
        .collect();

    // The target status, looked up so the page can name it and so a wrong id
    // is caught before anything is written.
    let mut target_status_name = None;
    let mut problem = None;
    match state.stale_agent_state {
        None => {
            problem = Some(
                "No target status configured. Create one in GLPI (Setup > Dropdowns > \
                 Status of items, e.g. \"Not reporting\") and set \
                 GLPI_INV_RULE_STALE_AGENT_STATE to its id."
                    .to_string(),
            )
        }
        Some(id) => match state
            .glpi
            .get_optional_at(crate::glpi::HL_DEFAULT, &format!("Dropdowns/State/{id}"))
            .await
        {
            Ok(Some(v)) => {
                target_status_name = v.get("name").and_then(|n| n.as_str()).map(str::to_string)
            }
            Ok(None) => {
                problem = Some(format!(
                    "GLPI_INV_RULE_STALE_AGENT_STATE is {id}, and GLPI has no status with that id."
                ))
            }
            Err(e) => problem = Some(format!("Could not look up status {id}: {e:#}")),
        },
    }

    Ok(StaleAgentPlan {
        rule: STALE_AGENT,
        days: state.stale_agent_days,
        target_status_id: state.stale_agent_state,
        target_status_name,
        problem,
        writes_enabled: state.rule_runner_writes,
        matches: plan_stale_agents(
            &agents,
            &computers,
            state.stale_agent_days,
            state.stale_agent_state,
        ),
    })
}

pub(super) async fn stale_agent_plan(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(build_stale_agent_plan(&state).await?))
}

/// Apply the stale-agent rule: set each pending computer's status through
/// GLPI's API. Gated by GLPI_INV_RULE_RUNNER_WRITES. Every attempt is
/// recorded in glpi_inv.rule_actions (glpi::rule_log).
///
/// Re-plans from fresh GLPI data rather than taking a list from the browser,
/// so it can only change what the rule matches at this moment, and skips
/// computers already in the target status - a second run is a no-op.
/// The rule runner's action log, newest first. Read-only.
///
/// `configured: false` when there is no database: "no log" and "nothing
/// applied yet" are different answers and the page renders them apart.
pub(super) async fn rule_runner_log(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(db) = state.db.as_ref() else {
        return Ok(Json(
            serde_json::json!({ "configured": false, "actions": [] }),
        ));
    };
    let actions = db.recent_rule_actions(100).await?;
    Ok(Json(
        serde_json::json!({ "configured": true, "actions": actions }),
    ))
}

pub(super) async fn stale_agent_apply(
    State(state): State<Arc<AppState>>,
) -> axum::response::Response {
    if !state.rule_runner_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "The rule runner is dry-run only in this backend. Start it with \
                          GLPI_INV_RULE_RUNNER_WRITES=1 to allow applying rules.",
            })),
        )
            .into_response();
    }

    let plan = match build_stale_agent_plan(&state).await {
        Ok(p) => p,
        Err(e) => return ApiError(e).into_response(),
    };
    let (Some(target), None) = (plan.target_status_id, plan.problem.as_ref()) else {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": plan.problem.clone().unwrap_or_else(|| "No target status.".into()),
            })),
        )
            .into_response();
    };

    let mut results = Vec::new();
    for m in plan.pending() {
        let outcome = state
            .glpi
            .patch(
                &format!("Assets/Computer/{}", m.computers_id),
                // is_dynamic: true, as GLPI's own stale-agents task passes
                // (Agent.php:890). Without it, CommonDBTM::manageLocks
                // (CommonDBTM.php:1913) LOCKS states_id on an inventoried
                // computer, and cleanLockeds then silently drops every later
                // is_dynamic update of it - GLPI's task and swcat's restore
                // hook alike. Writable on v2.3 (AssetController.php:677).
                &serde_json::json!({ "status": target, "is_dynamic": true }),
            )
            .await;
        match &outcome {
            Ok(()) => tracing::info!(
                "rule stale-agent: computer {} ({:?}) status -> {target}",
                m.computers_id,
                m.computer_name
            ),
            Err(e) => tracing::warn!(
                "rule stale-agent: computer {} not changed: {e:#}",
                m.computers_id
            ),
        }
        let error = outcome.err().map(|e| format!("{e:#}"));

        // Failed attempts are logged too: "tried and GLPI refused" is part
        // of what happened. A log that cannot be written does not undo or
        // block the change - it already happened in GLPI - so the result
        // says so instead, and the page shows it.
        let logged = match state.db.as_ref() {
            None => false,
            Some(db) => match db
                .log_rule_action(&crate::glpi::rule_log::NewAction {
                    rule: crate::glpi::rule_runner::STALE_AGENT,
                    itemtype: "Computer",
                    items_id: m.computers_id,
                    item_name: m.computer_name.as_deref(),
                    field: "status",
                    old_id: m.status_id,
                    old_value: m.status_name.as_deref(),
                    new_id: Some(target),
                    new_value: plan.target_status_name.as_deref(),
                    ok: error.is_none(),
                    error: error.as_deref(),
                })
                .await
            {
                Ok(()) => true,
                Err(e) => {
                    tracing::warn!("rule stale-agent: action not logged: {e:#}");
                    false
                }
            },
        };

        results.push(crate::glpi::rule_runner::ApplyResult {
            computers_id: m.computers_id,
            computer_name: m.computer_name.clone(),
            ok: error.is_none(),
            error,
            logged,
        });
    }
    Json(results).into_response()
}
