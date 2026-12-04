//! Rule runner: rules whose condition is about TIME rather than about an add
//! or an update, which GLPI's rule engine cannot express - its rules fire only
//! when an item is added or updated (RuleAsset.php:41,
//! RuleCommonITILObject.php:45).
//!
//! THE STALE-AGENT RULE DUPLICATES A GLPI FEATURE, deliberately. GLPI 12 has
//! it built in, outside the rule engine: the daily automatic action
//! `Cleanoldagents` (Agent::cronCleanoldagents, Agent.php:814) applies
//! Administration > Inventory > stale agents - after `stale_agents_delay`
//! days, action "Change the status" sets the linked asset's states_id
//! (Agent.php:872), optionally only from listed statuses. An earlier version
//! of this comment said nothing in GLPI evaluates a silent agent; that was
//! wrong, and stated without reading the source.
//!
//! What this adds beside GLPI's: a dry run (which computers the next run will
//! mark), an apply-now, and an action log (glpi::rule_log) - GLPI's task
//! records its changes only in each item's history. Run both with the SAME
//! status and the same days, and whichever acts first sets it while the other
//! finds the computer already done.
//!
//! Two halves, kept apart on purpose:
//! - **plan** - pure, read-only: which items match and what would change. The
//!   dry run is exactly this and needs no flag.
//! - **apply** - changes each planned item through GLPI's v2.3 API (PATCH),
//!   so GLPI's own history, rights checks and notifications apply. Never SQL:
//!   see "Never write a table GLPI manages" in CLAUDE.md. Gated by
//!   GLPI_INV_RULE_RUNNER_WRITES; see docs/claude/writes.md.
//!
//! The apply step re-plans from fresh GLPI data rather than trusting a plan the
//! browser sends back, so it can only ever change what the rule matches now.
use serde::Serialize;

/// Identifier of the one rule so far, as the URL takes it.
pub const STALE_AGENT: &str = "stale-agent";

/// One computer the stale-agent rule matches.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StaleAgentMatch {
    /// The Computer the change applies to (`glpi_computers.id`).
    pub computers_id: i64,
    pub computer_name: Option<String>,
    /// The agent's own name (its deviceid on most installs).
    pub agent_name: Option<String>,
    /// Whole days since the agent's last contact; None if it never reported.
    pub days_silent: Option<i64>,
    /// The computer's current status (`glpi_states`), id and name.
    pub status_id: Option<i64>,
    pub status_name: Option<String>,
    /// Already in the target status, so applying would change nothing and the
    /// apply step skips it. This is what makes a second run a no-op.
    pub already_done: bool,
}

/// What the stale-agent rule would do right now.
#[derive(Debug, Clone, Serialize)]
pub struct StaleAgentPlan {
    pub rule: &'static str,
    /// Silent for at least this many days.
    pub days: i64,
    /// The status to set (GLPI_INV_RULE_STALE_AGENT_STATE), when configured.
    pub target_status_id: Option<i64>,
    /// Its name as GLPI holds it; None when unset or not found.
    pub target_status_name: Option<String>,
    /// Why the rule cannot be applied as configured, if it cannot. A dry run
    /// still lists the matches either way.
    pub problem: Option<String>,
    /// GLPI_INV_RULE_RUNNER_WRITES is on.
    pub writes_enabled: bool,
    pub matches: Vec<StaleAgentMatch>,
}

impl StaleAgentPlan {
    /// The matches an apply would actually change.
    pub fn pending(&self) -> impl Iterator<Item = &StaleAgentMatch> {
        self.matches.iter().filter(|m| !m.already_done)
    }
}

/// An agent, reduced to what this rule reads.
#[derive(Debug, Clone)]
pub struct AgentInput {
    pub name: Option<String>,
    pub itemtype: Option<String>,
    pub items_id: Option<i64>,
    pub hours_since_contact: Option<i64>,
}

/// A live computer, reduced to what this rule reads.
#[derive(Debug, Clone)]
pub struct ComputerInput {
    pub id: i64,
    pub name: Option<String>,
    pub status_id: Option<i64>,
    pub status_name: Option<String>,
}

/// Which computers the rule matches. Pure, so it is tested without GLPI.
///
/// Matches an agent that is linked to a live Computer and has been silent for
/// at least `days` days, or has never reported at all - registered but
/// silent is the worse sign, as on the Agents page. An agent linked to a
/// computer that is not in `computers` (trashed, or outside this account's
/// entities) is skipped: there is nothing this account could change.
pub fn plan_stale_agents(
    agents: &[AgentInput],
    computers: &[ComputerInput],
    days: i64,
    target_status_id: Option<i64>,
) -> Vec<StaleAgentMatch> {
    let mut out: Vec<StaleAgentMatch> = agents
        .iter()
        .filter(|a| a.itemtype.as_deref() == Some("Computer"))
        .filter(|a| a.hours_since_contact.is_none_or(|h| h >= days * 24))
        .filter_map(|a| {
            let c = computers.iter().find(|c| Some(c.id) == a.items_id)?;
            Some(StaleAgentMatch {
                computers_id: c.id,
                computer_name: c.name.clone(),
                agent_name: a.name.clone(),
                days_silent: a.hours_since_contact.map(|h| h / 24),
                status_id: c.status_id,
                status_name: c.status_name.clone(),
                already_done: target_status_id.is_some() && c.status_id == target_status_id,
            })
        })
        .collect();
    // Longest silent first, never-reported at the top: same order as the
    // Agents page, because the question is the same.
    out.sort_by_key(|m| std::cmp::Reverse(m.days_silent.unwrap_or(i64::MAX)));
    // Two agents on one computer must not produce two changes to it.
    out.dedup_by_key(|m| m.computers_id);
    out
}

/// What happened to one computer on apply.
#[derive(Debug, Clone, Serialize)]
pub struct ApplyResult {
    pub computers_id: i64,
    pub computer_name: Option<String>,
    /// True when GLPI accepted the change.
    pub ok: bool,
    /// GLPI's message when it did not.
    pub error: Option<String>,
    /// Written to glpi_inv.rule_actions. False when there is no database
    /// configured or the write failed - the change itself still happened.
    pub logged: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(items_id: i64, hours: Option<i64>) -> AgentInput {
        AgentInput {
            name: Some(format!("agent-{items_id}")),
            itemtype: Some("Computer".into()),
            items_id: Some(items_id),
            hours_since_contact: hours,
        }
    }

    fn computer(id: i64, status: Option<i64>) -> ComputerInput {
        ComputerInput {
            id,
            name: Some(format!("pc-{id}")),
            status_id: status,
            status_name: status.map(|s| format!("state-{s}")),
        }
    }

    #[test]
    fn an_agent_silent_past_the_threshold_matches() {
        let m = plan_stale_agents(&[agent(1, Some(8 * 24))], &[computer(1, None)], 7, Some(5));
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].days_silent, Some(8));
        assert!(!m[0].already_done);
    }

    #[test]
    fn exactly_the_threshold_matches() {
        assert_eq!(
            plan_stale_agents(&[agent(1, Some(7 * 24))], &[computer(1, None)], 7, None).len(),
            1
        );
    }

    #[test]
    fn a_reporting_agent_does_not_match() {
        assert!(plan_stale_agents(&[agent(1, Some(3))], &[computer(1, None)], 7, None).is_empty());
    }

    #[test]
    fn a_never_reported_agent_matches() {
        let m = plan_stale_agents(&[agent(1, None)], &[computer(1, None)], 7, None);
        assert_eq!(m[0].days_silent, None);
    }

    /// Trashed, or outside this account's entities: nothing to change.
    #[test]
    fn an_agent_whose_computer_is_not_live_is_skipped() {
        assert!(
            plan_stale_agents(&[agent(1, Some(999))], &[computer(2, None)], 7, None).is_empty()
        );
    }

    #[test]
    fn an_agent_on_another_itemtype_is_skipped() {
        let mut a = agent(1, Some(999));
        a.itemtype = Some("Printer".into());
        assert!(plan_stale_agents(&[a], &[computer(1, None)], 7, None).is_empty());
    }

    /// The idempotence: a second run must change nothing.
    #[test]
    fn a_computer_already_in_the_target_status_is_done() {
        let m = plan_stale_agents(&[agent(1, Some(999))], &[computer(1, Some(5))], 7, Some(5));
        assert!(m[0].already_done);
    }

    /// No target configured: nothing can be "already done".
    #[test]
    fn without_a_target_nothing_is_already_done() {
        let m = plan_stale_agents(&[agent(1, Some(999))], &[computer(1, Some(5))], 7, None);
        assert!(!m[0].already_done);
    }

    #[test]
    fn two_agents_on_one_computer_change_it_once() {
        let m = plan_stale_agents(
            &[agent(1, Some(200)), agent(1, Some(300))],
            &[computer(1, None)],
            7,
            None,
        );
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn longest_silent_first_never_reported_on_top() {
        let m = plan_stale_agents(
            &[agent(1, Some(200)), agent(2, None), agent(3, Some(400))],
            &[computer(1, None), computer(2, None), computer(3, None)],
            7,
            None,
        );
        let order: Vec<i64> = m.iter().map(|m| m.computers_id).collect();
        assert_eq!(order, vec![2, 3, 1]);
    }
}
