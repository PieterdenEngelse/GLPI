//! Rule audit: structural faults in GLPI's rule collections.
//!
//! Read-only. Every check here is a fact about a rule's SHAPE that GLPI's own
//! evaluation code turns into a certain outcome, with the line that does it
//! cited next to the check. None of them evaluates a pattern or guesses what
//! a rule will match - that stays PHP's, the same line the Rules page draws
//! everywhere else. Verified against the installed GLPI 12.0.1 source.
//!
//! Field names mirror GLPI's v2.3 `Rule`, `RuleCriteria` and `RuleAction`
//! schemas (src/Glpi/Api/HL/Controller/RuleController.php).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    pub id: i64,
    pub name: Option<String>,
    pub ranking: Option<i64>,
    pub is_active: Option<bool>,
    /// "AND" or "OR".
    pub r#match: Option<String>,
    /// Bitmask: 1 on add, 2 on update. Only meaningful where the collection
    /// uses conditions; see `uses_conditions`.
    pub condition: Option<i64>,
    #[serde(default)]
    pub criteria: Vec<Criterion>,
    #[serde(default)]
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Criterion {
    pub criteria: Option<String>,
    pub condition: Option<i64>,
    pub pattern: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Action {
    pub action_type: Option<String>,
    pub field: Option<String>,
    pub value: Option<String>,
}

/// One fault, on one rule.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Finding {
    /// The collection's path identifier, e.g. "Ticket", "ImportAsset".
    pub rule_type: String,
    pub rules_id: i64,
    pub name: String,
    pub ranking: i64,
    /// Stable identifier for the check: `no_criteria`, `never_triggered`,
    /// `no_actions`, `shadowed`, `overwritten`.
    pub kind: &'static str,
    /// Plain-language statement of the consequence.
    pub detail: String,
    /// The other rule involved, for `shadowed` and `overwritten`.
    pub other_id: Option<i64>,
    pub other_name: Option<String>,
    /// Where in GLPI's source the consequence comes from.
    pub source: &'static str,
}

/// Collections that stop at the first rule that matches.
///
/// From each collection class's `stop_on_first_match` (12.0.1): true for
/// DefineItemtype, ImportAsset, ImportEntity, Location, MailCollector,
/// SoftwareCategory; false (inherited from RuleCollection.php:62) for Asset,
/// Right and the three ITIL collections. None for a type this list does not
/// know, so a new GLPI collection gets no ordering checks rather than wrong
/// ones.
pub fn stops_on_first_match(rule_type: &str) -> Option<bool> {
    match rule_type {
        "DefineItemtype" | "ImportAsset" | "ImportEntity" | "Location" | "MailCollector"
        | "SoftwareCategory" => Some(true),
        "Asset" | "Right" | "Ticket" | "Change" | "Problem" => Some(false),
        _ => None,
    }
}

/// Every collection the v2.3 rule routes accept, from
/// `RuleController::getRuleCollections` (12.0.1).
///
/// The audit walks these as well as whatever `/Rule/Collection` lists,
/// because that list drops a collection whose `canList()` fails while the
/// collection's own route still serves its rules - measured: MailCollector
/// absent from the list, its 4 rules served on request. Walking only the list
/// left it out without a word.
pub const KNOWN_COLLECTIONS: [&str; 11] = [
    "DefineItemtype",
    "ImportAsset",
    "ImportEntity",
    "Location",
    "MailCollector",
    "Right",
    "SoftwareCategory",
    "Ticket",
    "Change",
    "Problem",
    "Asset",
];

/// Collections whose rules carry an add/update trigger.
///
/// Only RuleCommonITILObject (line 97) and RuleAsset (line 71) override
/// `getConditionsArray`; every other rule type returns [] (Rule.php:180).
pub fn uses_conditions(rule_type: &str) -> bool {
    matches!(rule_type, "Ticket" | "Change" | "Problem" | "Asset")
}

/// Action types that SET a field, so a later rule setting the same field
/// replaces the value. `assign` is `$output[field] = value`
/// (RuleCommonITILObject.php:252); `regex_result` assigns the captured text.
/// `append` and the rest accumulate or compute, so they are left out rather
/// than guessed at.
fn sets_field(a: &Action) -> Option<&str> {
    match a.action_type.as_deref() {
        Some("assign") | Some("regex_result") => a.field.as_deref(),
        _ => None,
    }
    .filter(|f| *f != "_stop_rules_processing")
}

fn stops_processing(r: &Rule) -> bool {
    r.actions
        .iter()
        .any(|a| a.field.as_deref() == Some("_stop_rules_processing"))
}

fn label(r: &Rule) -> String {
    r.name.clone().unwrap_or_else(|| format!("rule {}", r.id))
}

fn sorted_criteria(r: &Rule) -> Vec<Criterion> {
    let mut c = r.criteria.clone();
    c.sort();
    c
}

/// Both rules can run on the same event. Collections without conditions
/// run every rule on every event, so any two overlap.
fn triggers_overlap(rule_type: &str, a: &Rule, b: &Rule) -> bool {
    if !uses_conditions(rule_type) {
        return true;
    }
    a.condition.unwrap_or(0) & b.condition.unwrap_or(0) & 3 != 0
}

/// Everything `later` matches, `earlier` matches too.
///
/// AND: earlier's criteria are a subset of later's - fewer conditions, so
/// any input satisfying all of later's satisfies all of earlier's.
/// OR: only identical sets, since an OR rule with more criteria matches more.
fn covers(earlier: &Rule, later: &Rule) -> bool {
    if earlier.criteria.is_empty() || later.criteria.is_empty() {
        return false;
    }
    let (e, l) = (sorted_criteria(earlier), sorted_criteria(later));
    match (earlier.r#match.as_deref(), later.r#match.as_deref()) {
        (Some("AND"), Some("AND")) => e.iter().all(|c| l.contains(c)),
        (Some(m1), Some(m2)) if m1 == m2 => e == l,
        _ => false,
    }
}

pub fn audit(rule_type: &str, rules: &[Rule]) -> Vec<Finding> {
    let mut sorted: Vec<&Rule> = rules.iter().collect();
    sorted.sort_by_key(|r| (r.ranking.unwrap_or(i64::MAX), r.id));

    let active: Vec<&Rule> = sorted
        .iter()
        .copied()
        .filter(|r| r.is_active == Some(true))
        .collect();

    let finding = |r: &Rule,
                   kind: &'static str,
                   detail: String,
                   other: Option<&Rule>,
                   source: &'static str| Finding {
        rule_type: rule_type.to_string(),
        rules_id: r.id,
        name: label(r),
        ranking: r.ranking.unwrap_or(0),
        kind,
        detail,
        other_id: other.map(|o| o.id),
        other_name: other.map(label),
        source,
    };

    let mut out = Vec::new();
    let stops = stops_on_first_match(rule_type);

    for r in &active {
        // validateCriterias() returns false for a rule with no criteria, and
        // process() does nothing without it.
        if r.criteria.is_empty() {
            out.push(finding(
                r,
                "no_criteria",
                "Has no criteria, so GLPI never runs it.".into(),
                None,
                "Rule.php:1566 validateCriterias",
            ));
            continue;
        }

        // processAllRules skips a rule whose condition shares no bit with the
        // event being processed, and the only events are add (1) and update (2).
        if uses_conditions(rule_type) && r.condition.unwrap_or(0) & 3 == 0 {
            out.push(finding(
                r,
                "never_triggered",
                format!(
                    "Trigger is {} - neither on add nor on update - so it never runs.",
                    r.condition.unwrap_or(0)
                ),
                None,
                "RuleCollection.php:1527",
            ));
            continue;
        }

        // A match with no actions still sets _rule_process (Rule.php:1503), so
        // in a first-match collection it also ends the walk for everything
        // ranked below it.
        if r.actions.is_empty() {
            let detail = if stops == Some(true) {
                "Has no actions. When it matches it does nothing AND stops every rule \
                 ranked below it, because this collection stops at the first match."
                    .into()
            } else {
                "Has no actions, so matching it changes nothing.".into()
            };
            out.push(finding(
                r,
                "no_actions",
                detail,
                None,
                "Rule.php:1503, RuleCollection.php:1540",
            ));
        }
    }

    let runnable: Vec<&Rule> = active
        .iter()
        .copied()
        .filter(|r| {
            !r.criteria.is_empty()
                && (!uses_conditions(rule_type) || r.condition.unwrap_or(0) & 3 != 0)
        })
        .collect();

    // First-match collections: a later rule that an earlier one always beats
    // is dead. ImportEntity is left out - its process() lets a `pass_rule`
    // action fall through (RuleImportEntity.php:194), so an earlier match
    // does not always end the walk there.
    if stops == Some(true) && rule_type != "ImportEntity" {
        for (j, later) in runnable.iter().enumerate() {
            if let Some(earlier) = runnable[..j]
                .iter()
                .find(|e| triggers_overlap(rule_type, e, later) && covers(e, later))
            {
                out.push(finding(
                    later,
                    "shadowed",
                    format!(
                        "Never runs: \"{}\" ranks above it and matches everything it \
                         matches, and this collection stops at the first match.",
                        label(earlier)
                    ),
                    Some(earlier),
                    "RuleCollection.php:1540 stop_on_first_match",
                ));
            }
        }
    }

    // Every-match collections: a later rule setting the same field wins when
    // both match. Right is left out - RuleRight accumulates profiles rather
    // than overwriting a field (RuleRight.php:49).
    if stops == Some(false) && rule_type != "Right" {
        for (i, earlier) in runnable.iter().enumerate() {
            if stops_processing(earlier) {
                continue;
            }
            let fields: Vec<&str> = earlier.actions.iter().filter_map(sets_field).collect();
            if fields.is_empty() {
                continue;
            }
            for later in &runnable[i + 1..] {
                if !triggers_overlap(rule_type, earlier, later) {
                    continue;
                }
                let mut shared: Vec<&str> = later
                    .actions
                    .iter()
                    .filter_map(sets_field)
                    .filter(|f| fields.contains(f))
                    .collect();
                shared.sort();
                shared.dedup();
                if shared.is_empty() {
                    continue;
                }
                out.push(finding(
                    earlier,
                    "overwritten",
                    format!(
                        "Sets {} - and so does \"{}\", ranked below it. When both match, \
                         the later rule runs after this one and can replace its value.",
                        shared.join(", "),
                        label(later)
                    ),
                    Some(later),
                    if rule_type == "Asset" {
                        "RuleAsset.php:259 executeActions, RuleCollection.php:1536"
                    } else {
                        "RuleCommonITILObject.php:252 assign, RuleCollection.php:1536"
                    },
                ));
            }
        }
    }

    out
}

/// One collection's audit result.
#[derive(Debug, Serialize)]
pub struct CollectionAudit {
    pub rule_type: String,
    /// GLPI's (translated) label for the collection.
    pub name: String,
    pub total: usize,
    pub active: usize,
    /// Whether this collection stops at the first match; None if unknown.
    pub stops_on_first_match: Option<bool>,
    /// None when the rules were read; the reason when they were not. An
    /// unreadable collection must never look like a clean one.
    pub error: Option<String>,
    pub findings: Vec<Finding>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crit(c: &str, p: &str) -> Criterion {
        Criterion {
            criteria: Some(c.into()),
            condition: Some(0),
            pattern: Some(p.into()),
        }
    }

    fn assign(field: &str, v: &str) -> Action {
        Action {
            action_type: Some("assign".into()),
            field: Some(field.into()),
            value: Some(v.into()),
        }
    }

    fn rule(
        id: i64,
        ranking: i64,
        m: &str,
        criteria: Vec<Criterion>,
        actions: Vec<Action>,
    ) -> Rule {
        Rule {
            id,
            name: Some(format!("r{id}")),
            ranking: Some(ranking),
            is_active: Some(true),
            r#match: Some(m.into()),
            condition: Some(1),
            criteria,
            actions,
        }
    }

    fn kinds(f: &[Finding]) -> Vec<(&'static str, i64)> {
        f.iter().map(|f| (f.kind, f.rules_id)).collect()
    }

    #[test]
    fn a_rule_with_no_criteria_never_runs() {
        let r = rule(1, 1, "AND", vec![], vec![assign("urgency", "5")]);
        assert_eq!(kinds(&audit("Ticket", &[r])), vec![("no_criteria", 1)]);
    }

    #[test]
    fn an_inactive_rule_is_not_reported() {
        let mut r = rule(1, 1, "AND", vec![], vec![]);
        r.is_active = Some(false);
        assert!(audit("Ticket", &[r]).is_empty());
    }

    #[test]
    fn a_ticket_rule_with_trigger_zero_never_runs() {
        let mut r = rule(
            1,
            1,
            "AND",
            vec![crit("name", "x")],
            vec![assign("urgency", "5")],
        );
        r.condition = Some(0);
        assert_eq!(kinds(&audit("Ticket", &[r])), vec![("never_triggered", 1)]);
    }

    /// Import rules have no add/update trigger at all; 0 is normal there.
    #[test]
    fn trigger_zero_is_fine_where_conditions_do_not_exist() {
        let mut r = rule(1, 1, "AND", vec![crit("name", "x")], vec![assign("x", "1")]);
        r.condition = Some(0);
        assert!(audit("ImportAsset", &[r]).is_empty());
    }

    #[test]
    fn no_actions_in_a_first_match_collection_blocks_the_rest() {
        let r = rule(1, 1, "AND", vec![crit("name", "x")], vec![]);
        let f = audit("ImportAsset", &[r]);
        assert_eq!(kinds(&f), vec![("no_actions", 1)]);
        assert!(f[0].detail.contains("stops every rule"));
    }

    #[test]
    fn an_and_rule_with_fewer_criteria_shadows_a_later_one() {
        let a = rule(
            1,
            1,
            "AND",
            vec![crit("itemtype", "Computer")],
            vec![assign("x", "1")],
        );
        let b = rule(
            2,
            2,
            "AND",
            vec![crit("itemtype", "Computer"), crit("serial", "")],
            vec![assign("x", "2")],
        );
        let f = audit("ImportAsset", &[b, a]); // order given must not matter
        assert_eq!(kinds(&f), vec![("shadowed", 2)]);
        assert_eq!(f[0].other_id, Some(1));
    }

    /// The reverse is NOT shadowing: the stricter rule first leaves room.
    #[test]
    fn a_stricter_rule_first_does_not_shadow() {
        let a = rule(
            1,
            1,
            "AND",
            vec![crit("itemtype", "Computer"), crit("serial", "")],
            vec![assign("x", "1")],
        );
        let b = rule(
            2,
            2,
            "AND",
            vec![crit("itemtype", "Computer")],
            vec![assign("x", "2")],
        );
        assert!(audit("ImportAsset", &[a, b]).is_empty());
    }

    /// An OR rule with more criteria matches MORE, so only identical sets count.
    #[test]
    fn or_rules_shadow_only_when_identical() {
        let a = rule(1, 1, "OR", vec![crit("name", "x")], vec![assign("x", "1")]);
        let b = rule(
            2,
            2,
            "OR",
            vec![crit("name", "x"), crit("name", "y")],
            vec![assign("x", "2")],
        );
        assert!(audit("Location", &[a.clone(), b]).is_empty());
        let c = rule(3, 3, "OR", vec![crit("name", "x")], vec![assign("x", "3")]);
        assert_eq!(kinds(&audit("Location", &[a, c])), vec![("shadowed", 3)]);
    }

    /// pass_rule lets an ImportEntity match fall through, so no shadowing there.
    #[test]
    fn import_entity_is_not_checked_for_shadowing() {
        let a = rule(
            1,
            1,
            "AND",
            vec![crit("name", "x")],
            vec![assign("entities_id", "1")],
        );
        let b = rule(
            2,
            2,
            "AND",
            vec![crit("name", "x")],
            vec![assign("entities_id", "2")],
        );
        assert!(audit("ImportEntity", &[a, b]).is_empty());
    }

    #[test]
    fn a_later_ticket_rule_setting_the_same_field_overwrites() {
        let a = rule(
            1,
            1,
            "AND",
            vec![crit("name", "x")],
            vec![assign("urgency", "5")],
        );
        let b = rule(
            2,
            2,
            "AND",
            vec![crit("name", "y")],
            vec![assign("urgency", "1")],
        );
        let f = audit("Ticket", &[a, b]);
        assert_eq!(kinds(&f), vec![("overwritten", 1)]);
        assert_eq!(f[0].other_id, Some(2));
    }

    #[test]
    fn stop_rules_processing_prevents_the_overwrite() {
        let a = rule(
            1,
            1,
            "AND",
            vec![crit("name", "x")],
            vec![
                assign("urgency", "5"),
                assign("_stop_rules_processing", "1"),
            ],
        );
        let b = rule(
            2,
            2,
            "AND",
            vec![crit("name", "y")],
            vec![assign("urgency", "1")],
        );
        assert!(audit("Ticket", &[a, b]).is_empty());
    }

    /// An add-only rule and an update-only rule never run on the same event.
    #[test]
    fn rules_on_different_triggers_do_not_overwrite() {
        let a = rule(
            1,
            1,
            "AND",
            vec![crit("name", "x")],
            vec![assign("urgency", "5")],
        );
        let mut b = rule(
            2,
            2,
            "AND",
            vec![crit("name", "y")],
            vec![assign("urgency", "1")],
        );
        b.condition = Some(2);
        assert!(audit("Ticket", &[a, b]).is_empty());
    }

    #[test]
    fn append_actions_accumulate_and_are_not_overwrites() {
        let app = |f: &str| Action {
            action_type: Some("append".into()),
            field: Some(f.into()),
            value: Some("3".into()),
        };
        let a = rule(
            1,
            1,
            "AND",
            vec![crit("name", "x")],
            vec![app("_groups_id_assign")],
        );
        let b = rule(
            2,
            2,
            "AND",
            vec![crit("name", "y")],
            vec![app("_groups_id_assign")],
        );
        assert!(audit("Ticket", &[a, b]).is_empty());
    }

    /// The live shape from /Rule/Collection/Ticket/Rule parses.
    #[test]
    fn the_live_api_shape_parses() {
        let raw = serde_json::json!({
            "actions": [{"action_type": "fromitem", "field": "locations_id", "id": 78, "value": "1"}],
            "comment": "", "condition": 1,
            "criteria": [{"condition": 9, "criteria": "locations_id", "id": 186, "pattern": "1"}],
            "entity": {"id": 0, "name": "Root entity"}, "id": 78, "is_active": false,
            "is_recursive": true, "match": "AND", "name": "Ticket location from item", "ranking": 1
        });
        let r: Rule = serde_json::from_value(raw).unwrap();
        assert_eq!(r.r#match.as_deref(), Some("AND"));
        assert_eq!(r.criteria.len(), 1);
    }
}
