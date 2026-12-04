//! HTTP handlers for rules - split out of api/mod.rs on 2026-12-04.
use super::*;

/// The rule collections this page tiles, counted.
///
/// Six of the eleven collections the v2.3 rule API serves
/// (RuleController::getRuleCollections), rather than all of them, because each
/// one costs a walk of its rules: the three GLPI calls business rules -
/// RuleTicket, RuleChange, RuleProblem - plus Right, Asset and the import
/// collection, which is the one the rest of this app is really about. The
/// other five (DefineItemtype, ImportEntity, Location, MailCollector,
/// SoftwareCategory) are walked by the rule audit (`rules_audit`). The
/// dictionary rules are not served by the rule API at all.
#[derive(serde::Serialize)]
pub(super) struct RulesReport {
    /// False when GLPI did not serve the rule collections at all - an install
    /// whose profile cannot read rules, or a version without the controller.
    /// Distinct from three empty collections, which is a real answer.
    available: bool,
    collections: Vec<RuleCollection>,
    /// Collections GLPI declined to serve, by rule type.
    ///
    /// A 403 rather than an absence: the route is there and the account's
    /// profile lacks READ on that rule type, so the rules exist and are not
    /// countable here. Reported rather than dropped - a rule collection this
    /// app cannot see still runs on the install, and silence would read as
    /// "none", which is the one wrong answer.
    refused: Vec<String>,
}

#[derive(serde::Serialize)]
pub(super) struct RuleCollection {
    /// GLPI's own identifier for the collection, as the path takes it.
    rule_type: String,
    /// GLPI's label, taken from the response rather than written here: it is
    /// translated, so the install's own wording is the only right one.
    name: String,
    total: usize,
    /// Counted from each rule's `is_active`, because a rule that exists and is
    /// switched off fires on nothing, and a bare total would hide that.
    active: usize,
    /// Rules whose action sets `_ignore_import`, which is how an import rule
    /// refuses a submission rather than turning it into an asset. Only the
    /// import collection has any; it is zero everywhere else, and that is the
    /// honest answer rather than a field that does not apply.
    denies: usize,
    /// Rules carrying GLPI's "Skip remaining rules" action,
    /// `_stop_rules_processing`. The mirror of `denies`: `Rule::getActions`
    /// offers that action only when the collection does NOT stop at the first
    /// match, so this can be non-zero for the business collections and is
    /// structurally impossible for the import one.
    stops: usize,
    /// The rules themselves, in GLPI's ranking order.
    ///
    /// Free: the handler already walks every rule to count the three figures
    /// above, so carrying them costs no extra request. They are here because
    /// none of those figures says what a rule DOES, and a list of GLPI's own
    /// names for them is the nearest readable thing to it.
    rules: Vec<RuleSummary>,
}

/// One rule, reduced to what can be read off it without interpreting it.
///
/// Deliberately not the criteria and actions themselves. Those are a tree and
/// a list that PHP evaluates, and rendering them as rows would suggest this
/// app knows what they will do - the same line the rest of this page draws
/// between GLPI's data and GLPI's program. The counts say how much there is
/// to interpret; the name is GLPI's own, and is the part a reader can act on.
#[derive(serde::Serialize)]
pub(super) struct RuleSummary {
    name: String,
    /// GLPI's rank. The import collection is a ranked list where the first
    /// match ends the matter, so the order is the meaning, not a sort key.
    ranking: i64,
    is_active: bool,
    /// This rule sets `_ignore_import` - it can refuse a submission outright.
    denies: bool,
    /// This rule sets `_stop_rules_processing` - every rule ranked below it is
    /// skipped for whatever it matched.
    stops: bool,
    criteria: usize,
    actions: usize,
}

/// Structural faults in every rule collection GLPI serves. Read-only.
///
/// All collections, not the four `rules` tiles: a fault in a location or
/// mail-collector rule is as real as one in a ticket rule, and the audit is
/// one request per collection, fixed - it does not grow with the fleet.
///
/// The collection list failing is a 502, like every other upstream failure. A
/// single collection failing is reported on that collection with GLPI's own
/// message: an unreadable collection must not render as a clean one.
pub(super) async fn rules_audit(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    use crate::glpi::rule_audit::{self, CollectionAudit, Rule};

    let raw = state.glpi.get("Rule/Collection").await?;

    // GLPI's list, then every known collection it left out (see
    // KNOWN_COLLECTIONS for why the list alone is not enough).
    let mut types: Vec<(String, String)> = collection(&raw)
        .iter()
        .filter_map(|item| {
            let t = item.get("rule_type")?.as_str()?.to_string();
            let n = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&t)
                .to_string();
            Some((t, n))
        })
        .collect();
    for known in rule_audit::KNOWN_COLLECTIONS {
        if !types.iter().any(|(t, _)| t == known) {
            types.push((known.to_string(), known.to_string()));
        }
    }

    let mut out = Vec::new();
    for (rule_type, name) in types {
        let rule_type = rule_type.as_str();
        let mut audit = CollectionAudit {
            rule_type: rule_type.to_string(),
            name,
            total: 0,
            active: 0,
            stops_on_first_match: rule_audit::stops_on_first_match(rule_type),
            error: None,
            findings: Vec::new(),
        };
        match state
            .glpi
            .get(&format!("Rule/Collection/{rule_type}/Rule"))
            .await
        {
            Ok(rules_raw) => {
                let rules: Vec<Rule> = collection(&rules_raw)
                    .into_iter()
                    .filter_map(|r| match serde_json::from_value::<Rule>(r.clone()) {
                        Ok(rule) => Some(rule),
                        Err(e) => {
                            tracing::warn!("rule audit: skipping unparseable rule: {e}; raw={r}");
                            None
                        }
                    })
                    .collect();
                audit.total = rules.len();
                audit.active = rules.iter().filter(|r| r.is_active == Some(true)).count();
                audit.findings = rule_audit::audit(rule_type, &rules);
            }
            Err(e) => audit.error = Some(format!("{e:#}")),
        }
        out.push(audit);
    }
    Ok(Json(out))
}

pub(super) async fn rules(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    // By the identifier the path takes, not by the collection's name: those
    // names are translated, so a test for "Business rules" answers correctly
    // on an English install and silently finds nothing on any other.
    const WANTED: [&str; 6] = [
        "Ticket",
        "Change",
        "Problem",
        "Right",
        "Asset",
        "ImportAsset",
    ];

    // The collections GLPI evaluates in FULL - every active rule tested, no
    // stopping at the first match - which is the set whose size is a linear
    // cost. Read off the collection classes rather than guessed: RuleCollection
    // leaves stop_on_first_match false and only RuleAsset and RuleRight join
    // the three ITIL ones in not overriding it. Everything else (import,
    // entity, itemtype, location, mail collector, software category, the
    // dictionaries) sets it true.
    //
    // Every one of them is in WANTED too, and that is the fix for a bug worth
    // recording: Asset was once listed here and deliberately left out of
    // WANTED, on the grounds that the API refused it for this account. When
    // the right was granted the collection appeared in GLPI's list, the walk
    // skipped it because WANTED did not name it, and the probe below found
    // nothing to refuse - so it was neither counted nor flagged, which is the
    // one outcome worse than either. A collection is walked if it is wanted
    // and reported if it is refused; nothing decides membership by what the
    // install happens to permit today.
    const FULL: [&str; 5] = ["Ticket", "Change", "Problem", "Right", "Asset"];

    let Ok(raw) = state.glpi.get("Rule/Collection").await else {
        return Ok(Json(RulesReport {
            available: false,
            collections: Vec::new(),
            refused: Vec::new(),
        }));
    };

    let mut collections = Vec::new();
    for item in collection(&raw) {
        let Some(rule_type) = item.get("rule_type").and_then(|v| v.as_str()) else {
            continue;
        };
        if !WANTED.contains(&rule_type) {
            continue;
        }
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(rule_type)
            .to_string();

        // One request per collection, which is the cost of asking GLPI
        // rather than the database. Three of them, fixed - this does not
        // grow with the fleet.
        let rules = state
            .glpi
            .get(&format!("Rule/Collection/{rule_type}/Rule"))
            .await
            .unwrap_or_else(|_| serde_json::Value::Array(Vec::new()));
        let rules = collection(&rules);

        // Reduced once, here, and the three figures below are counted off the
        // reduction rather than off the JSON a second time. The previous shape
        // walked the raw items once per figure, which meant "a rule that
        // denies" was defined in one place and "the denies column" in another.
        let mut summaries: Vec<RuleSummary> = rules
            .iter()
            .map(|r| {
                let count = |key: &str| {
                    r.get(key)
                        .and_then(|v| v.as_array())
                        .map_or(0, |items| items.len())
                };
                RuleSummary {
                    name: r
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("(unnamed)")
                        .to_string(),
                    ranking: r.get("ranking").and_then(|v| v.as_i64()).unwrap_or(0),
                    is_active: r.get("is_active").and_then(|v| v.as_bool()) == Some(true),
                    // A rule can carry several actions, so this is a rule that
                    // denies rather than a count of deny-actions - one rule
                    // setting it twice is still one rule that refuses.
                    denies: r
                        .get("actions")
                        .and_then(|a| a.as_array())
                        .is_some_and(|actions| {
                            actions.iter().any(|a| {
                                a.get("field").and_then(|f| f.as_str()) == Some("_ignore_import")
                            })
                        }),
                    // Counted the same way and for the same reason as
                    // `denies`. A rule that carries this ends the chain for
                    // the ticket it matched, so it is the one action whose
                    // effect is on the OTHER rules rather than on the ticket.
                    stops: r
                        .get("actions")
                        .and_then(|a| a.as_array())
                        .is_some_and(|actions| {
                            actions.iter().any(|a| {
                                a.get("field").and_then(|f| f.as_str())
                                    == Some("_stop_rules_processing")
                            })
                        }),
                    criteria: count("criteria"),
                    actions: count("actions"),
                }
            })
            .collect();
        // By rank, because for the import collection the order IS the rule:
        // the first match ends the matter. GLPI serves them in rank order
        // already; sorting here means the page does not depend on that.
        summaries.sort_by_key(|r| r.ranking);

        let active = summaries.iter().filter(|r| r.is_active).count();
        let denies = summaries.iter().filter(|r| r.denies).count();
        let stops = summaries.iter().filter(|r| r.stops).count();

        collections.push(RuleCollection {
            rule_type: rule_type.to_string(),
            name,
            total: summaries.len(),
            active,
            denies,
            stops,
            rules: summaries,
        });
    }

    // Anything evaluated in full that the collection list did not mention.
    // GLPI filters that list by right, so an absence here is a permission and
    // worth naming - asking costs one row and the answer is a finding.
    let mut refused = Vec::new();
    for rule_type in FULL {
        if collections.iter().any(|c| c.rule_type == rule_type) {
            continue;
        }
        if state
            .glpi
            .permits(&format!("Rule/Collection/{rule_type}/Rule"))
            .await
            .is_ok_and(|ok| !ok)
        {
            refused.push(rule_type.to_string());
        }
    }

    Ok(Json(RulesReport {
        available: true,
        collections,
        refused,
    }))
}

/// The swcat restore hook's switch, as the plugin's settings table holds it.
/// Read-only. `installed: false` when the plugin code that reads it is not
/// installed yet - the table is created by the plugin, never by this app.
pub(super) async fn restore_hook_settings(
    State(state): State<Arc<AppState>>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    match db.swcat_settings().await {
        Ok(s) => Json(serde_json::json!({
            "settings": s,
            "writes_enabled": state.swcat_settings_writes,
        }))
        .into_response(),
        Err(e) => db_error(&e),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct RestoreHookInput {
    enabled: bool,
    #[serde(default)]
    restore_from_states: Vec<i64>,
}

/// Switch the swcat restore hook on or off. Gated by
/// GLPI_INV_SWCAT_SETTINGS_WRITES; writes only glpi_plugin_swcat_settings.
pub(super) async fn set_restore_hook(
    State(state): State<Arc<AppState>>,
    Json(input): Json<RestoreHookInput>,
) -> axum::response::Response {
    let Some(db) = state.db.as_ref() else {
        return no_db();
    };
    if !state.swcat_settings_writes {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "The swcat settings are read-only in this backend. Start it with \
                          GLPI_INV_SWCAT_SETTINGS_WRITES=1 to allow switching the hook.",
            })),
        )
            .into_response();
    }
    match db
        .set_swcat_restore(input.enabled, &input.restore_from_states)
        .await
    {
        Ok(()) => {
            tracing::info!(
                "swcat restore hook set: enabled={} from_states={:?}",
                input.enabled,
                input.restore_from_states
            );
            match db.swcat_settings().await {
                Ok(s) => Json(serde_json::json!({
                    "settings": s,
                    "writes_enabled": true,
                }))
                .into_response(),
                Err(e) => db_error(&e),
            }
        }
        Err(e) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": format!("{e:#}") })),
        )
            .into_response(),
    }
}
