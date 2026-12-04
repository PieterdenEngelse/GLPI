//! HTTP handlers for inv - split out of api/mod.rs on 2026-12-04.
use super::*;

/// Every dropdown type v2.3 serves, with how many entries this account sees.
///
/// GLPI's own index first, then one count per type, eight in flight - see
/// glpi/dropdowns.rs for why the index and not a fixed list, and why eight.
/// Answered in the index's order, which is GLPI's.
///
/// One failed count fails the whole answer with GLPI's message. A partial
/// list would read as "these are all the types", and a missing type is
/// indistinguishable from one that was never there. A 403 is not a failure:
/// it arrives as `total: null` and the page says the type is not readable.
pub(super) async fn dropdowns(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    use crate::glpi::dropdowns::{Dropdown, IndexEntry, FANOUT};
    use anyhow::Context as _;

    let raw = state.glpi.get("Dropdowns/").await?;
    let mut index = Vec::new();
    for item in collection(&raw) {
        match serde_json::from_value::<IndexEntry>(item.clone()) {
            Ok(e) => index.push(e),
            Err(e) => tracing::warn!("skipping unparseable dropdown index row: {e}; raw={item}"),
        }
    }

    let gate = Arc::new(tokio::sync::Semaphore::new(FANOUT));
    let mut tasks = tokio::task::JoinSet::new();
    for (i, entry) in index.into_iter().enumerate() {
        let state = state.clone();
        let gate = gate.clone();
        tasks.spawn(async move {
            let _permit = gate.acquire_owned().await?;
            let total = state.glpi.count(&entry.href).await?;
            anyhow::Ok((
                i,
                Dropdown {
                    itemtype: entry.itemtype,
                    name: entry.name,
                    href: entry.href,
                    total,
                },
            ))
        });
    }

    let mut out = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        out.push(joined.context("a dropdown count task panicked")??);
    }
    out.sort_by_key(|(i, _)| *i);
    Ok(Json(out.into_iter().map(|(_, d)| d).collect::<Vec<_>>()))
}

/// What the agents found inside each machine.
pub(super) async fn hardware(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let computers = visible_computers(&state).await?;
    let legacy = &state.legacy;
    let out = with_v1(&state, |session| async move {
        let out = crate::glpi::inventory::hardware(legacy, &session, &computers).await;
        (session, out)
    })
    .await?;
    Ok(Json(out))
}

/// Every software title installed across the fleet.
pub(super) async fn software(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let computers = visible_computers(&state).await?;
    let legacy = &state.legacy;
    let out = with_v1(&state, |session| async move {
        let out = crate::glpi::inventory::software(legacy, &session, &computers).await;
        (session, out)
    })
    .await?;
    Ok(Json(out))
}

/// Every machine's network ports and addresses.
pub(super) async fn network(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let computers = visible_computers(&state).await?;
    let legacy = &state.legacy;
    let out = with_v1(&state, |session| async move {
        let out = crate::glpi::inventory::network(legacy, &session, &computers).await;
        (session, out)
    })
    .await?;
    Ok(Json(out))
}

#[derive(serde::Serialize)]
pub(super) struct RefusedReport {
    /// False when GLPI_DB_URL is unset. The page says so rather than showing
    /// an empty table: "no refusals" and "cannot look" are opposite answers
    /// and must not render the same.
    configured: bool,
    /// Entities the rows were restricted to, so the page can state its scope
    /// the way every other page does.
    entities: Vec<i64>,
    rows: Vec<crate::glpi::refused::Refused>,
}

#[derive(Serialize)]
pub(super) struct FieldGapReport {
    /// Whether GLPI served a usable schema document. False is a finding, not
    /// an error: an install that does not serve `doc.json` cannot be checked
    /// this way, and saying so beats reporting every endpoint as clean.
    doc_available: bool,
    reports: Vec<crate::glpi::schema_check::SchemaReport>,
    /// Every schema the document declares, counted but not compared. Carried
    /// in the same response because it comes out of the same `doc.json`, and
    /// a second endpoint would mean a second 4.6 MB fetch for data already in
    /// hand.
    catalogue: Vec<crate::glpi::schema_check::SchemaSummary>,
    /// How many operations the document says accept an RSQL filter. Also off
    /// the same `doc.json`, and the figure the RSQL reference needs so it can
    /// state its reach rather than assert it.
    filter_reach: crate::glpi::schema_check::FilterReach,
}

/// Fields the API's own schema promises that this account does not receive.
///
/// GLPI's `x-rights-conditions` drop a field the caller may not read instead
/// of refusing the call, and 12.0.1 adds ten more of them than 11.0.12 has.
/// An absent field is indistinguishable from a null one on a UI whose fields
/// are all `Option`, so without this the suppression is invisible. See
/// glpi::schema_check.
///
/// COST. `doc.json` is about 4.6 MB on 12.0.1 and is fetched per request, so
/// this is deliberately a diagnostic endpoint rather than something a page
/// polls. Caching it would mean holding a copy that goes stale exactly when it
/// matters - across an upgrade - which is the moment this answer has to be
/// current.
pub(super) async fn field_gaps(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    use crate::glpi::schema_check as sc;

    let doc = state.glpi.get("doc.json").await?;

    // Probe with a schema every supported version declares. If that is absent
    // the document is not what we think it is, and comparing against it would
    // report every field of every endpoint as suppressed.
    if sc::schema_from_doc(&doc, "User").is_none() {
        return Ok(Json(FieldGapReport {
            doc_available: false,
            reports: Vec::new(),
            catalogue: Vec::new(),
            filter_reach: Default::default(),
        }));
    }

    let mut reports = Vec::with_capacity(sc::AUDITED.len());
    for (path, schema_name) in sc::AUDITED {
        let received = state.glpi.get(path).await?;
        let declared = sc::schema_from_doc(&doc, schema_name)
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        reports.push(sc::compare(schema_name, &declared, &received));
    }

    Ok(Json(FieldGapReport {
        doc_available: true,
        reports,
        catalogue: sc::catalogue(&doc),
        filter_reach: sc::filter_reach(&doc),
    }))
}

/// Submissions GLPI refused - the third failure, invisible to both APIs.
pub(super) async fn refused(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let Some(db) = state.db.as_ref() else {
        return Ok(Json(RefusedReport {
            configured: false,
            entities: Vec::new(),
            rows: Vec::new(),
        }));
    };

    // Scope comes from the API, not the database. The database account has no
    // notion of entities and could read every row; restricting to what the
    // API already shows keeps this page meaning the same thing by
    // "everything" as the others.
    let raw = state.glpi.get("Administration/Entity").await?;
    let entities: Vec<i64> = collection(&raw)
        .iter()
        .filter_map(|e| e.get("id").and_then(|v| v.as_i64()))
        .collect();

    let rows = db.refused(&entities).await?;
    Ok(Json(RefusedReport {
        configured: true,
        entities,
        rows,
    }))
}

// --------------------------------------------------------------- schema map
