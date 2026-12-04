//! GLPI's rule collections - moved here from the DB page's rules tab.
use crate::api;
use crate::components::{FetchError, InfoButton, InfoLink, InfoSection, Panel, StatTile};

/// From ~/docs/gl-rules-limitations.md, which was checked against the
/// installed GLPI 12.0.1 source on 2026-12-04. Change the two together.
const LIMITS_BODY: &str = "Checked against the installed GLPI 12.0.1 source on \
    2026-12-04; file and line references are to that tree.";

/// From ~/docs/gl-hooks-limitations.md, checked against the same GLPI 12.0.1
/// source on 2026-12-04. Change the two together.
const HOOKS_BODY: &str = "What you run into when plugin hooks do what GLPI's rules cannot. \
    Hooks can run any PHP code, change other items, create records and call external \
    systems, and a plugin can do time-based work through its own scheduled task. \
    Checked against the installed GLPI 12.0.1 source on 2026-12-04.";

fn hook_sections() -> Vec<InfoSection> {
    vec![
        InfoSection::new(
            "Only through GLPI's own code",
            "The item hooks (pre_item_add, item_add, pre_item_update, item_update, delete, \
             purge) are called only from CommonDBTM's add(), update(), delete() and so on \
             (CommonDBTM.php:1348, :1444, :1688, :1792). Anything that writes a table \
             directly is invisible to them.\n\n\
             Inventory writes software directly: Inventory/Asset/Software.php inserts \
             software, versions and glpi_items_softwareversions with $DB->buildInsert \
             (:769, :833, :920) and removes installs with $DB->delete (:484). A hook on \
             \"software added to a computer\" never fires for agent inventories. And \
             item_update fires only when a field actually changed (around \
             CommonDBTM.php:1770).",
        ),
        InfoSection::new(
            "Exact class only",
            "Plugin::doHook() looks the hook up with get_class($item) (Plugin.php:1795, \
             :1802). A hook registered for a parent class does not fire for its \
             subclasses, so every itemtype has to be listed separately.",
        ),
        InfoSection::new("Ordering against GLPI's rules", "").with_table(
            &[
                (
                    "assets",
                    "pre_item_add runs first, then the asset business rules \
                     (assetBusinessRules, CommonDBTM.php:1366) - a rule can overwrite what \
                     the hook set",
                ),
                (
                    "tickets",
                    "the rules run inside Ticket::prepareInputForAdd/Update (Ticket.php:1549, \
                     :1069): after pre_item_*, before post_prepareadd/post_prepareupdate. \
                     post_prepare* has the last word; pre_item_* sets what the rules match on",
                ),
                (
                    "between plugins",
                    "the order they sit in $PLUGIN_HOOKS; nothing lets you rank them",
                ),
            ],
            "",
        ),
        InfoSection::new(
            "Cancelling and failure",
            "A hook cancels by setting $item->input = false. add() then just returns false \
             (CommonDBTM.php:1456) with no message - the hook has to write its own, or the \
             user sees nothing. There is no transaction anywhere in CommonDBTM.php: item_add \
             and item_update run after the row is written, so if the hook fails there the \
             item is kept anyway. doHook() catches no exceptions; a hook that throws breaks \
             the whole request it runs in.",
        ),
        InfoSection::new(
            "Can silently stop",
            "doHook() does nothing while plugin execution is suspended (Plugin.php:1789, \
             isPluginsExecutionSuspended at :3337), including the state GLPI sets during a \
             GLPI update. While suspended every hook rule is off, and nothing tells you.",
        ),
        InfoSection::new(
            "Not rules, in practice",
            "Code, not configuration: hooks live in a plugin's PHP, registered in \
             $PLUGIN_HOOKS from setup.php, with no screen in GLPI to manage them and no Test \
             button. No entity scope - they apply in every entity unless the code checks. No \
             trace - nothing in the item's history says which hook changed what.",
        ),
        InfoSection::new(
            "Inventory",
            "Inventory has hooks for the whole submission (Hooks.php:892, :901). \
             pre_inventory can change the submission or refuse it - return null, or throw - \
             and a thrown exception's message is the reason given, so unlike a refusing \
             import rule this refusal reaches the agent. post_inventory runs only after a \
             successful submission.",
        ),
    ]
}

fn limit_sections() -> Vec<InfoSection> {
    vec![
        InfoSection::new(
            "Logic",
            "A rule is either all-AND or all-OR. Each rule has one match mode \
             (Rule.php:127), so \"(A and B) or C\" cannot be written as one rule - split it \
             into several rules, or use a regex that covers the alternatives. There is no \
             else branch, no variables and no loops: a rule is a list of conditions followed \
             by a list of actions.\n\n\
             Order matters, and how depends on the rule type. Rules run top to bottom in \
             their ranking:",
        )
        .with_table(
            &[
                (
                    "first match stops",
                    "asset import, entity assignment, location, mail collector, software \
                     category, software dictionary (stop_on_first_match = true)",
                ),
                (
                    "every match runs",
                    "ticket and other ITIL rules, asset business rules, authorization \
                     rules - a later rule can overwrite what an earlier one set. Ticket \
                     rules have a \"Stop rules processing\" action to stop early \
                     (RuleCollection.php:1631)",
                ),
            ],
            "",
        ),
        InfoSection::new(
            "When rules run",
            "Only when something happens. Business rules fire when an item is added or \
             updated (ONADD / ONUPDATE, RuleCommonITILObject.php:45, RuleAsset.php:41). \
             Nothing runs on a schedule or on a time condition, so a rule cannot say \"if a \
             ticket has been open for 3 days\" - that needs SLAs, automatic actions or \
             something external.\n\n\
             Existing data is not fixed retroactively. Only the dictionary rules for \
             dropdowns, printers and software can be re-run on data already in the database \
             (replayRulesOnExistingDB); for every other rule type the method returns false \
             and does nothing (RuleCollection.php:390). Changing a ticket or asset rule only \
             affects items created or updated after the change.",
        ),
        InfoSection::new(
            "Actions",
            "They only set fields on the item being processed. Actions can assign or append \
             values, including text captured by a regex in the criteria (RuleAction.php:398). \
             A rule cannot change other items, create records, or call external systems - \
             notifications and webhooks are separate features. And only the fields GLPI \
             offers for that rule type: custom fields are usable only if they are registered \
             for rules.",
        ),
        InfoSection::new(
            "Visibility and testing",
            "Rules are hard to debug. There is a Test button for each rule and for the whole \
             set, but nothing records that a specific rule fired on a specific item - the \
             item history shows that a field changed, not which rule changed it.\n\n\
             Entity scope can surprise you. Ticket rules belong to an entity and can apply to \
             its sub-entities. A rule created in the wrong entity simply never matches, and \
             nothing reports it.",
        ),
        InfoSection::new(
            "Inventory",
            "A refused import looks like success to the agent. The import rules run after \
             GLPI has already updated the agent's last_contact, so an agent whose every \
             inventory is refused still looks like it is reporting normally. That is the \
             \"not landing\" state this app checks for on the Agents page.",
        ),
    ]
}
use dioxus::prelude::*;

/// What GLPI does on its own: its rule collections, per collection and in
/// rank order.
///
/// Was the DB page's rules tab; a page of its own since 2026-12-04, reached
/// from the header. Same question that page asks - which of GLPI's
/// behaviours are data you can read and which are program. A rule is the
/// awkward middle - it is a row, so it looks readable, but what it DOES is a
/// criteria tree and an action list interpreted by PHP, and nothing about its
/// effect follows from counting it.
#[component]
pub fn Rules() -> Element {
    let report = use_resource(|| async move { api::fetch_rules().await });
    // Fetched once here and handed to both the collection cards and the
    // audit panel: it already walks all eleven collections, so the cards get
    // every collection's counts without a single extra GLPI request.
    let audit = use_resource(|| async move { api::fetch_rule_audit().await });

    rsx! {
        match &*report.read_unchecked() {
            None => rsx! {
                div { class: "flex items-center gap-2 text-sm text-base-content/60",
                    span { class: "loading loading-spinner loading-sm" }
                    "Asking GLPI for its rule collections\u{2026}"
                }
            },
            Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
            Some(Ok(r)) if !r.available => rsx! {
                div { class: "alert alert-info text-sm",
                    "GLPI served no rule collections. That is not an install without rules - \
                     it is this profile being unable to read them, or a GLPI without the \
                     Rule controller, and the difference matters enough not to render it as \
                     a zero."
                }
            },
            Some(Ok(r)) => rsx! { RuleTiles { report: r.clone() } },
        }
        // Outside the match: the audit is its own fetch, so these render
        // whether or not the tiles did.
        CollectionCards {
            audit: audit.read_unchecked().clone(),
            // "Can refuse an import" is the one figure the audit does not
            // carry; it comes from the tiles' report when that has loaded.
            denies: match &*report.read_unchecked() {
                Some(Ok(r)) => r
                    .collections
                    .iter()
                    .map(|c| (c.rule_type.clone(), c.denies))
                    .collect(),
                _ => Vec::new(),
            },
        }
        super::rule_audit::RuleAudit { audit: audit.read_unchecked().clone() }
        super::rule_runner::RuleRunner {}
    }
}

/// One tile's rules, as a table under the stats row rather than inside the
/// tile.
///
/// The tiles are a stats strip and a list of 71 inside one would break it, so
/// the list unfolds below both tiles and names which one it belongs to. What
/// it shows is deliberately thin: GLPI's own name, its rank, whether it is
/// switched on, and how much criteria and action there is to interpret. It
/// does not show the criteria themselves - those are a tree PHP evaluates,
/// and rendering them as rows would read as this app knowing what they do.
#[component]
fn RuleList(
    title: String,
    subtitle: String,
    note: String,
    /// The business list merges three collections and has to say which;
    /// the import list is one collection and the column would be noise.
    show_collection: bool,
    /// Only the import collection can refuse, so the column exists only
    /// where it means something rather than being blank everywhere else.
    show_denies: bool,
    rules: Vec<(String, api::RuleSummary)>,
) -> Element {
    rsx! {
        Panel {
            title,
            subtitle,
            info: note,
            if rules.is_empty() {
                div { class: "text-sm text-base-content/60",
                    "GLPI served the count but not the rules. That is a backend older than \
                     this page, not a collection that emptied."
                }
            } else {
                div { class: "overflow-x-auto",
                    table { class: "table table-xs",
                        thead {
                            tr {
                                th { "rank" }
                                if show_collection {
                                    th { "collection" }
                                }
                                th { "name" }
                                th { "active" }
                                if show_denies {
                                    th { "refuses" }
                                }
                                th { "criteria" }
                                th { "actions" }
                            }
                        }
                        tbody {
                            for (collection , r) in rules.iter() {
                                tr {
                                    key: "{collection}-{r.ranking}-{r.name}",
                                    // A switched-off rule fires on nothing, so
                                    // it is dimmed rather than listed as an
                                    // equal of the ones that run.
                                    class: if r.is_active { "" } else { "opacity-50" },
                                    td { class: "text-base-content/50", "{r.ranking}" }
                                    if show_collection {
                                        td { class: "whitespace-nowrap text-xs", "{collection}" }
                                    }
                                    td { "{r.name}" }
                                    td { {if r.is_active { "\u{2713}" } else { "" }} }
                                    if show_denies {
                                        td {
                                            class: if r.denies { "text-warning" } else { "" },
                                            {if r.denies { "refuses" } else { "" }}
                                        }
                                    }
                                    td { class: "text-base-content/60", "{r.criteria}" }
                                    td { class: "text-base-content/60", "{r.actions}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The two tiles, and what neither is a measure of.
///
/// Side by side because they are the same mechanism pointed at two different
/// moments: one runs when a person touches a ticket, the other when an agent
/// submits an inventory. The second is the one this app exists around, which
/// is why it is not buried in the collection list below.
#[component]
fn RuleTiles(report: api::RulesReport) -> Element {
    // The three GLPI calls business rules, summed: they are one feature, and
    // two of them being empty belongs in the same sentence as the third
    // having two.
    let business: Vec<&api::RuleCollection> = ["Ticket", "Change", "Problem"]
        .iter()
        .filter_map(|t| report.collection(t))
        .collect();
    let b_total: usize = business.iter().map(|c| c.total).sum();
    let b_active: usize = business.iter().map(|c| c.active).sum();
    let b_breakdown = business
        .iter()
        .map(|c| format!("{} {}", c.total, c.rule_type.to_lowercase()))
        .collect::<Vec<_>>()
        .join(" \u{b7} ");

    // Only the business collections can carry it, so it is summed over the
    // same three the first tile counts rather than over everything.
    let b_stops: usize = business.iter().map(|c| c.stops).sum();

    let import = report.collection("ImportAsset");

    // Which tile's rules are unfolded, or neither. One at a time: the two
    // lists are 2 rows and 71, and side by side the short one would be read
    // as a continuation of the long one. Not mut - each link takes its own
    // copy to write through.
    let open = use_signal(|| None::<&'static str>);

    rsx! {
        div { class: "stats stats-vertical sm:stats-horizontal mb-5 w-full border border-base-300 bg-base-100 shadow-sm",
            StatTile {
                title: "Business rules".to_string(),
                value: b_total.to_string(),
                desc: if b_total == 0 {
                    "none defined".to_string()
                } else {
                    format!("{b_active} active \u{b7} {b_breakdown}")
                },
                body: "GLPI's own term, and it means three collections and no others: \
                       business rules for tickets, for changes and for problems. They run \
                       when one of those is created or updated, and they can set fields on \
                       it without anyone asking - assign a group or a technician, set a \
                       category or a priority, take the location from the affected item. \
                       The two this install ships are both of that last kind. Read live from \
                       GLPI's Rule controller, one request per collection, so the figure is \
                       scoped to this profile and these entities rather than counted off \
                       the glpi_rules table, which would report rules the caller cannot \
                       see. Two things the number does not tell you. It is not a count of \
                       everything GLPI calls a rule - measured on 2026-11-20, this install \
                       holds 91 rules across nine collections, and the import rules in the \
                       tile beside this one are not business rules and are not counted \
                       here. And a rule that exists may do nothing at all, because each \
                       carries its own is_active - which is why this tile reports the \
                       active count beside the total rather than the total alone. What a \
                       rule WILL do is not readable from any count - its criteria tree and \
                       action list are interpreted by PHP, which is the same line this \
                       whole page draws between GLPI's data and GLPI's program."
                    .to_string(),
                links: vec![InfoLink::new("Rules", "front/rule.php")],
                action: rsx! {
                    button {
                        class: if open() == Some("business") { "link link-primary font-semibold" } else { "link link-primary" },
                        onclick: move |_| {
                            let mut slot = open;
                            if slot() == Some("business") { slot.set(None) } else { slot.set(Some("business")) }
                        },
                        if open() == Some("business") { "hide the rules" } else { "show the rules" }
                    }
                    // A small board of its own rather than a third link in the
                    // line: what it opens is about GLPI's rules as a feature,
                    // not about this tile's count.
                    div { class: "mt-2 flex w-fit items-center gap-4 rounded-box border border-base-300 bg-base-200/60 px-3 py-1",
                        InfoButton {
                            label: Some("Limitations".to_string()),
                            title: "What GLPI rules cannot do".to_string(),
                            body: LIMITS_BODY.to_string(),
                            sections: limit_sections(),
                            links: vec![InfoLink::new("Rules", "front/rule.php")],
                        }
                        // The alternative a reader of Limitations reaches for
                        // next, with its own limits - so it sits beside it.
                        InfoButton {
                            label: Some("Hooks".to_string()),
                            title: "Plugin hooks as rules: limitations".to_string(),
                            body: HOOKS_BODY.to_string(),
                            sections: hook_sections(),
                            links: vec![InfoLink::new("Plugins", "front/plugin.php")],
                        }
                    }
                },
            }

            if let Some(c) = import {
                StatTile {
                    title: "Import rules".to_string(),
                    value: c.total.to_string(),
                    desc: format!("{} active \u{b7} {} can refuse", c.active, c.denies),
                    body: "The rules that decide what happens to an inventory submission \
                           before it becomes anything: GLPI runs this collection against \
                           every agent report that arrives. They are a RANKED list and the \
                           first match wins, so the number says nothing on its own - rule 1 \
                           can end the matter for every submission that reaches it, and a \
                           rule ranked last fires only on what the 70 above it did not \
                           claim. What they match on is identity: serial, uuid, mac \
                           address, name, and whether the report is partial. What they then \
                           do is one of three things - link the report to an asset that \
                           already exists, let a new asset be created, or refuse it \
                           outright. The refusals are the ones this app is built around. A \
                           rule refuses by setting _ignore_import, GLPI names them plainly \
                           - Computer import denied, Printer import denied, No creation on \
                           partial import, the constraint rules - and a submission that \
                           lands on one gets written to glpi_refusedequipments with the \
                           rule's own id, which is the table the Refused page reads and the \
                           only record that the submission ever happened. The agent is told \
                           nothing: it exits 0 and its log says the report was sent. That \
                           is the failure this whole app exists to surface, and these are \
                           the rules that cause it. Measured on 2026-11-20: 17 of the 71 \
                           can refuse and all 17 are active, the 14 switched off are the \
                           by-mac and by-uuid matching variants, and \
                           glpi_refusedequipments holds no rows - so nothing has ever \
                           actually been refused on this install, which is a finding rather \
                           than a gap."
                        .to_string(),
                    links: vec![InfoLink::new("Rules", "front/rule.php")],
                    action: rsx! {
                        button {
                            class: if open() == Some("import") { "link link-primary font-semibold" } else { "link link-primary" },
                            onclick: move |_| {
                                let mut slot = open;
                                if slot() == Some("import") { slot.set(None) } else { slot.set(Some("import")) }
                            },
                            if open() == Some("import") { "hide the rules" } else { "show the rules" }
                        }
                    },
                }
            }

            StatTile {
                title: "Skip remaining rules".to_string(),
                value: b_stops.to_string(),
                desc: if b_total == 0 {
                    "no business rules to skip".to_string()
                } else {
                    format!("of {b_total} business rules")
                },
                body: "The one action whose effect is on the other rules rather than on \
                       the ticket, and the answer to what happens when a rule chain gets \
                       long. Why it exists: the two collections on this tab are \
                       evaluated differently. The import rules stop at the first match - \
                       RuleImportAssetCollection sets stop_on_first_match true - so GLPI \
                       walks them in rank order and quits as soon as one claims the \
                       submission. Business rules do not: RuleCollection leaves that \
                       false and RuleTicketCollection does not override it, so every \
                       active rule is evaluated against every ticket create and update, \
                       and every rule whose criteria hold gets to act. That is linear in \
                       active rules, paid inside the request that creates the ticket. \
                       The escape hatch is a rule action, not a setting: \
                       Rule::getActions offers _stop_rules_processing, labelled Skip \
                       remaining rules in the interface, and RuleCollection honours it \
                       by ending the chain for whatever that rule matched. Where you can \
                       use it: getActions adds it only when the collection does not \
                       already stop on first match, so it appears on a business rule and \
                       never on an import one - GLPI hides the hatch exactly where it \
                       would be redundant. There is no maximum number of rules anywhere \
                       in GLPI; the ceilings are glpi_rules.id as an unsigned int and \
                       ranking as a signed one, which nobody will reach, so the thing \
                       that actually limits a chain is this action and the cost of the \
                       rules it skips."
                    .to_string(),
                links: vec![InfoLink::new("Rules", "front/rule.php")],
            }
        }

        if open() == Some("business") {
            div { class: "mb-5",
                RuleList {
                    title: "Business rules".to_string(),
                    subtitle: format!("{b_total} across {} collections", business.len()),
                    note: "Three collections in one list, each ranked within its own \u{2014} \
                           ranks repeat across them because a ticket rule and a change rule \
                           never compete. Unlike the import rules, these do not stop at the \
                           first match: every rule whose criteria hold gets to act."
                        .to_string(),
                    show_collection: true,
                    show_denies: false,
                    rules: business
                        .iter()
                        .flat_map(|c| c.rules.iter().map(move |r| (c.name.clone(), r.clone())))
                        .collect(),
                }
            }
        }

        if open() == Some("import") {
            if let Some(c) = import {
                div { class: "mb-5",
                    RuleList {
                        title: c.name.clone(),
                        subtitle: format!("{} in rank order", c.total),
                        note: "Rank order is the meaning here, not a sort: GLPI walks this \
                               list from the top and the first rule whose criteria hold ends \
                               the matter, so everything below it never runs on that \
                               submission. A rule marked refuses sets _ignore_import - the \
                               submission goes to glpi_refusedequipments and the agent is \
                               told nothing."
                            .to_string(),
                        show_collection: false,
                        show_denies: true,
                        rules: c.rules.iter().map(|r| (c.name.clone(), r.clone())).collect(),
                    }
                }
            }
        }

    }
}

/// Every collection GLPI's rule API serves, one card each: name, total and
/// active, from the rule audit's response.
///
/// From the audit rather than the tiles' report because the audit already
/// walks all eleven; the report walks six, and widening it would repeat five
/// walks the page has already paid for. Nothing while the audit is loading
/// or failed - the audit panel below says which.
#[component]
fn CollectionCards(
    audit: Option<Result<Vec<api::RuleCollectionAudit>, api::ApiError>>,
    /// (rule_type, rules that can refuse an import), from the tiles' report.
    denies: Vec<(String, usize)>,
) -> Element {
    let Some(Ok(cols)) = audit else {
        return rsx! {};
    };
    let denies_of = |t: &str| {
        denies
            .iter()
            .find(|(rt, _)| rt == t)
            .map(|(_, d)| *d)
            .unwrap_or(0)
    };

    rsx! {
        div { class: "mt-5 space-y-2 text-sm text-base-content/70",
            // Side by side rather than one per line: short figures read as a
            // row of tiles, and wrap rather than scroll on a narrow page.
            div { class: "flex flex-wrap gap-2",
                for c in cols.iter() {
                    div {
                        key: "{c.rule_type}",
                        class: "min-w-44 flex-1 rounded-box border border-base-300 bg-base-100 px-3 py-2",
                        div { class: "font-medium text-base-content", "{c.name}" }
                        div {
                            if c.error.is_some() {
                                span { class: "text-warning", "not readable" }
                            } else if c.total == 0 {
                                "none"
                            } else if denies_of(&c.rule_type) > 0 {
                                "{c.total} defined, {c.active} active, {denies_of(&c.rule_type)} can refuse an import"
                            } else {
                                "{c.total} defined, {c.active} active"
                            }
                        }
                    }
                }
            }
            p { class: "max-w-prose text-xs text-base-content/60",
                "Every collection GLPI's rule API serves, counted by the Rule audit below; \
                 the tiles above look at six of them in detail. GLPI's dictionary rules \
                 (operating systems, software, printers) are not served by the rule API \
                 at all, so they are not here."
            }
        }
    }
}
