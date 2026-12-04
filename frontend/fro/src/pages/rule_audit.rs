//! Rule audit panel on the Rules page: structural faults in every rule
//! collection, each tied to the line of GLPI source that makes it a fault.
//!
//! Read-only. Fetched separately from the tiles above it, so an audit that
//! fails does not take the counts with it, and the other way round.
use crate::api;
use crate::components::{FetchError, InfoButton, InfoLink, InfoSection, Panel};

/// When GLPI runs each collection. From the collection classes and their
/// callers in GLPI 12.0.1; an unknown type from a newer GLPI gets a blank.
fn runs_when(rule_type: &str) -> &'static str {
    match rule_type {
        "DefineItemtype" => "on inventory: decides which asset type a submission becomes",
        "ImportAsset" => {
            "on inventory: links a submission to an existing asset, creates one, or refuses it"
        }
        "ImportEntity" => "on inventory: decides which entity an inventoried item goes into",
        "Location" => "on inventory: sets the location of an inventoried item",
        "MailCollector" => {
            "on incoming mail: decides which entity the ticket from an email goes into, or refuses the email"
        }
        "Right" => "on login: decides which profiles and entities a user gets",
        "SoftwareCategory" => "on inventory: sets the category of inventoried software",
        "Ticket" => "when a ticket is created or updated",
        "Change" => "when a change is created or updated",
        "Problem" => "when a problem is created or updated",
        "Asset" => "when an asset is added or updated",
        _ => "",
    }
}

/// The info behind the word "collections" in the subtitle.
fn collections_info(cols: &[api::RuleCollectionAudit]) -> (String, Vec<InfoSection>) {
    let body = "A rule collection is one of GLPI's rule types: a ranked list of rules that \
                GLPI runs together, at one moment, for one purpose. Each collection is \
                separate - its rules never compete with another collection's - and each \
                has a fixed way of walking its list: either it stops at the first rule \
                that matches, or it runs every rule that matches, so a later one can \
                overwrite an earlier one. That is why the audit checks for shadowed rules \
                in the first kind and overwritten values in the second."
        .to_string();

    let rows: Vec<(String, String)> = cols
        .iter()
        .map(|c| {
            let walk = match c.stops_on_first_match {
                Some(true) => "first match stops",
                Some(false) => "every match runs",
                None => "walk unknown",
            };
            let counts = match &c.error {
                Some(_) => "not readable".to_string(),
                None => format!("{} rules, {} active", c.total, c.active),
            };
            let when = runs_when(&c.rule_type);
            (
                c.name.clone(),
                if when.is_empty() {
                    format!("{counts} \u{b7} {walk}")
                } else {
                    format!("{counts} \u{b7} {walk} \u{b7} {when}")
                },
            )
        })
        .collect();
    let refs: Vec<(&str, &str)> = rows.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();

    (
        body,
        vec![InfoSection::new(
            "The collections on this install",
            "Counted live, in the order GLPI lists them:",
        )
        .with_table(&refs, "")],
    )
}
use dioxus::prelude::*;

/// Short label and badge class per check. An unknown kind from a newer
/// backend still renders, under its own identifier.
fn kind_badge(kind: &str) -> (&str, &'static str) {
    match kind {
        "no_criteria" => ("never runs", "badge-error"),
        "never_triggered" => ("never runs", "badge-error"),
        "shadowed" => ("never runs", "badge-error"),
        "no_actions" => ("no actions", "badge-warning"),
        "overwritten" => ("can be overwritten", "badge-warning"),
        other => (other, "badge-ghost"),
    }
}

#[component]
pub fn RuleAudit(
    /// Fetched once by the Rules page and shared with its collection cards,
    /// so the eleven collection walks happen once per page load.
    audit: Option<Result<Vec<api::RuleCollectionAudit>, api::ApiError>>,
) -> Element {
    rsx! {
        div { class: "mt-5",
            match &audit {
                None => rsx! {
                    div { class: "flex items-center gap-2 text-sm text-base-content/60",
                        span { class: "loading loading-spinner loading-sm" }
                        "Auditing every rule collection\u{2026}"
                    }
                },
                Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
                Some(Ok(cols)) => rsx! { AuditPanel { cols: cols.clone() } },
            }
        }
    }
}

#[component]
fn AuditPanel(cols: Vec<api::RuleCollectionAudit>) -> Element {
    let rules: usize = cols.iter().map(|c| c.total).sum();
    let findings: Vec<(String, api::RuleFinding)> = cols
        .iter()
        .flat_map(|c| c.findings.iter().map(move |f| (c.name.clone(), f.clone())))
        .collect();
    let failed: Vec<&api::RuleCollectionAudit> =
        cols.iter().filter(|c| c.error.is_some()).collect();

    let subtitle = format!(
        "{} finding{} in {rules} rules across {} collections",
        findings.len(),
        if findings.len() == 1 { "" } else { "s" },
        cols.len() - failed.len(),
    );

    let (coll_body, coll_sections) = collections_info(&cols);

    rsx! {
        Panel {
            title: "Rule audit".to_string(),
            subtitle,
            after_subtitle: rsx! {
                InfoButton {
                    title: "Rule collections".to_string(),
                    body: coll_body,
                    sections: coll_sections,
                    links: vec![InfoLink::new("Rules", "front/rule.php")],
                }
            },
            info: "Checks every rule collection for faults that follow from a rule's \
                   structure alone, each tied to the line of GLPI 12.0.1 source that makes \
                   it one. Never runs: no criteria (validateCriterias refuses it), a \
                   trigger that is neither on add nor on update, or - in a collection that \
                   stops at the first match - an earlier rule that matches everything this \
                   one does. No actions: matches but changes nothing, and in a first-match \
                   collection it also stops every rule below it. Can be overwritten: in a \
                   collection that runs every matching rule, a later rule sets the same \
                   field, so when both match the later one runs last. What this does not \
                   do: evaluate patterns or predict what a rule will match - that stays \
                   GLPI's. Switched-off rules are not audited. Read-only; nothing here \
                   changes a rule."
                .to_string(),

            if !failed.is_empty() {
                div { class: "alert alert-warning mb-3 text-sm",
                    div {
                        div { class: "font-medium", "Not audited - GLPI did not serve these:" }
                        for c in failed.iter() {
                            div { key: "{c.rule_type}",
                                span { class: "font-medium", "{c.name}: " }
                                span { class: "font-mono text-xs", "{c.error.clone().unwrap_or_default()}" }
                            }
                        }
                    }
                }
            }

            if findings.is_empty() {
                div { class: "text-sm text-base-content/70",
                    "No structural faults in the active rules."
                }
            } else {
                div { class: "overflow-x-auto",
                    table { class: "table table-sm",
                        thead {
                            tr {
                                th { "Rule" }
                                th { "Finding" }
                            }
                        }
                        tbody {
                            for (col , f) in findings.iter() {
                                FindingRow {
                                    key: "{f.rule_type}-{f.rules_id}-{f.kind}-{f.other_id:?}",
                                    collection: col.clone(),
                                    finding: f.clone(),
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn FindingRow(collection: String, finding: api::RuleFinding) -> Element {
    let f = finding;
    let (label, badge) = kind_badge(&f.kind);
    let form = |id: i64| {
        crate::glpi_link::link(&format!(
            "front/rule{}.form.php?id={id}",
            f.rule_type.to_lowercase()
        ))
    };
    let href = form(f.rules_id);
    let other_href = f.other_id.and_then(form);

    rsx! {
        tr {
            // Collection and rank sit under the name: a narrow window keeps
            // the two columns that matter rather than losing the finding.
            td { class: "align-top",
                div { class: "font-medium",
                    if let Some(h) = href {
                        a { class: "link link-hover", href: "{h}", target: "_blank", "{f.name}" }
                    } else {
                        "{f.name}"
                    }
                }
                div { class: "text-xs text-base-content/60 whitespace-nowrap",
                    "{collection} \u{b7} rank {f.ranking}"
                }
            }
            td { class: "align-top",
                span { class: "badge badge-sm {badge} mr-2 whitespace-nowrap", "{label}" }
                span { class: "text-sm", "{f.detail}" }
                if let (Some(h), Some(n)) = (other_href, f.other_name.clone()) {
                    span { class: "text-sm",
                        " "
                        a { class: "link link-hover text-xs", href: "{h}", target: "_blank", "open \u{201c}{n}\u{201d}" }
                    }
                }
                div { class: "font-mono text-xs text-base-content/50", "{f.source}" }
            }
        }
    }
}
