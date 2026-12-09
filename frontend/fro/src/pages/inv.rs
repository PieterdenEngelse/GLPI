//! The inventory section: a landing page and five views beneath it.
//!
//! One module rather than six files. The pages answer one question between
//! them, so keeping them together makes the family obvious.
//!
//! General is first and is the odd one out: it reads GLPI's groups, which
//! are how the estate is ARRANGED, where Hardware, Software, Network and
//! Refused are all about what the agents found in it. It deliberately does
//! not summarise those four - a tile repeating one of their figures is a
//! second number to keep in step with the first.
//!
//! They share NO sub-header, despite what this said until 2026-11-25. The
//! navigation is the sidebar, built from nav.rs `children()`; these pages
//! render no links of their own. The landing copy had drifted with it and
//! told readers to "pick a view above", pointing at a strip that does not
//! exist - found from a screenshot, not from the code.
//!
//! All four are fleet-wide: one pass over the estate rather than a machine
//! picker. That is a deliberate consequence of where the data comes from.
//! v2.3 exposes components, volumes and software installs only beneath a
//! single asset id, which would make a fleet view cost one request per
//! machine per kind; the backend reads GLPI's v1 collections instead, which
//! answer for the whole estate in one call each. The reasoning, and the
//! verification behind it, is in backend/src/glpi/inventory.rs.
//!
//! Sizes are GLPI's own units - megabytes for disks and memory, megahertz for
//! processors - converted for display here and nowhere else, so what the
//! backend serves still matches what GLPI stores.
use crate::api::{self, ComputerStatus, Dropdown, HardwareRow, Named, NetworkRow, SoftwareRow};
use crate::components::{InfoLink, InfoSection, Panel, RefreshControl, StatTile};
use dioxus::prelude::*;
use dioxus_router::Link;

/// How often the three fleet views refetch, matching the other pages.
const REFRESH_MS: u32 = 5 * 60 * 1000;
const REFRESH_LABEL: &str = "5m";

/// Megabytes as GLPI stores them, in units a reader can hold in their head.
///
/// Decimal GB, not GiB: GLPI's own screens report decimal, and a dashboard
/// disagreeing with the system it reads is worse than either convention.
fn mb(size: i64) -> String {
    match size {
        s if s <= 0 => "-".to_string(),
        s if s < 1024 => format!("{s} MB"),
        s if s < 1024 * 1024 => format!("{:.0} GB", s as f64 / 1024.0),
        s => format!("{:.1} TB", s as f64 / (1024.0 * 1024.0)),
    }
}

/// Megahertz as GHz, for a processor's rated speed.
fn mhz(freq: i64) -> String {
    format!("{:.1} GHz", freq as f64 / 1000.0)
}

/// The state every one of these pages shows while its first fetch is in
/// flight. Three copies of six lines is the thing this avoids.
#[component]
fn Loading() -> Element {
    rsx! {
        div { class: "flex items-center gap-2 text-base-content/60",
            span { class: "loading loading-spinner loading-sm" }
            "Loading…"
        }
    }
}

/// An upstream that could not be reached.
///
/// Its own component for the reason stated in CLAUDE.md: this must never
/// degrade into an empty table. An empty fleet and an unreachable GLPI mean
/// opposite things, and the error carries GLPI's own message through the
/// backend's 502.
#[component]
fn Unreachable(what: String, error: String) -> Element {
    rsx! {
        div { class: "alert alert-error",
            div {
                div { class: "font-semibold", "Could not read {what}." }
                pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{error}" }
            }
        }
    }
}

#[component]
pub fn Inv() -> Element {
    rsx! {
        Panel {
            title: "Inventory".to_string(),
            subtitle: "Four fleet-wide views of what the agents collected".to_string(),
            info: "What the inventory agents collect, split by the kind of thing it is. Why \
                  this is separate from Agents: That page answers whether the collecting is \
                  working - which agents report. These four are about what was collected, \
                  though Hardware also marks the machines no agent speaks for. A fleet can be \
                  perfectly healthy by the first measure and still hold nothing you can act \
                  on. Where these four read from: GLPI's older v1 API, unlike every other \
                  page here. Not a preference: the current API exposes components, volumes \
                  and software installs only one machine at a time, and exposes network \
                  ports and IP addresses at no address at all. v1 answers each of them for \
                  the whole estate in a single call. It is the same account with the same \
                  profile and the same entity scope, so these pages show exactly what the \
                  rest of the app can see. Refused is still the odd one out: The other three \
                  are read from GLPI's API. Refused equipment is in neither API and is read \
                  from the database directly, which is why that page says so and explains \
                  the trade on its own terms."
                .to_string(),
            p { class: "max-w-prose text-sm text-base-content/80",
                "Pick a view in the sidebar. Hardware is what is inside each machine, \
                 Software is what is installed across the fleet, Network is the ports and \
                 addresses each machine reported, and Refused is what GLPI threw away. \
                 General is how the fleet is organised, rather than what is in it."
            }
        }
    }
}

#[component]
pub fn InvGeneral() -> Element {
    let mut groups = use_resource(|| async move { api::fetch_groups().await });
    let mut dropdowns = use_resource(|| async move { api::fetch_dropdowns().await });

    use_future(move || async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(REFRESH_MS).await;
            groups.restart();
            dropdowns.restart();
        }
    });

    // Whether the dropdown list is unfolded under the tile row.
    let open = use_signal(|| false);

    // The tile row renders once either figure is in, so neither waits on the
    // other and a failing one cannot hide the one that worked. Each failure
    // still gets its own Unreachable below - never an absent tile alone.
    let any_tile = matches!(&*groups.read_unchecked(), Some(Ok(_)))
        || matches!(&*dropdowns.read_unchecked(), Some(Ok(_)));

    rsx! {
        Panel {
            title: "General".to_string(),
            subtitle: "How the fleet is organised, rather than what is in it".to_string(),
            info: "The one view in this section that is about how the estate is arranged \
                  rather than what the agents found in it. Why it is not a summary of the \
                  other four: Those already count what they hold, and a tile repeating one \
                  of those figures would be a second number to keep in step with the first - \
                  the kind of drift that has already been found on this section once. What \
                  belongs here instead is anything none of the four answers. What it is not: \
                  Not a per-machine General tab. GLPI has one of those on each asset, and \
                  this section is fleet-wide throughout - every view here is one pass over \
                  the estate rather than a machine picker."
                .to_string(),
            if any_tile {
                div { class: "stats stats-vertical sm:stats-horizontal mb-5 w-full border border-base-300 bg-base-100 shadow-sm",
                    if let Some(Ok(list)) = &*groups.read_unchecked() {
                        StatTile {
                            title: "Groups".to_string(),
                            value: list.len().to_string(),
                            desc: "sets of people and equipment".to_string(),
                            body: "A named set. GLPI uses one for two unrelated jobs - a \
                                   set of people, and a set of equipment - and a single \
                                   group can do both at once, which is why the idea reads \
                                   as slippery at first."
                                .to_string(),
                            sections: vec![
                                InfoSection::new(
                                    "Two jobs",
                                    "As a set of people it decides who gets notified and \
                                     who appears in an assignment list. As a set of \
                                     equipment it records which machines belong together. \
                                     Nothing stops one group doing both, and GLPI gives no \
                                     hint on the list which of the two a given group was \
                                     made for - the free-text comment on it is usually the \
                                     only place anyone wrote that down. The equipment job \
                                     is why groups sit on an inventory page: in CMDB terms \
                                     a group answers who owns or runs a configuration item, \
                                     which no agent can report. Membership can also \
                                     be fed from a directory rather than typed in, and in \
                                     that case an edit made in GLPI is overwritten at the \
                                     next synchronisation.",
                                ),
                                InfoSection::new(
                                    "The tree",
                                    "Groups nest. Each one can sit under a parent, so \
                                     \u{201C}IT > Support > Field\u{201D} is a single \
                                     group three levels down rather than three groups. The \
                                     tree names things and does not pass anything down it: \
                                     a machine attached to the child is not attached to the \
                                     parent, and a person in the child is not in the parent \
                                     unless the group was set to work that way. Two \
                                     branches can each hold a \u{201C}Support\u{201D}, so \
                                     the full path is what identifies one, not the name.",
                                ),
                                InfoSection::new(
                                    "Used or managed",
                                    "There are two separate ways a group can hold a \
                                     machine, and GLPI keeps them apart deliberately. Used \
                                     items is the group that works with it; Managed items \
                                     is the group answerable for it. A laptop can be used \
                                     by Sales and managed by IT, and neither answer \
                                     substitutes for the other - which is why a machine \
                                     with an owning group can still have nobody on the hook \
                                     for it, and why looking at only one of the two reads \
                                     as a gap that is not there. On an asset's own form in \
                                     GLPI these are the Group and Group in charge fields.",
                                ),
                                InfoSection::new(
                                    "Eight switches",
                                    "Each group carries eight switches deciding what it may \
                                     be used for at all: requester, observer, assignee, \
                                     task, notifications, equipment, people, supervisor. \
                                     All eight start on, so a new group can do everything \
                                     until somebody narrows it. The consequence worth \
                                     knowing: two groups that look identical in a list \
                                     behave differently once one has a switch turned off, \
                                     and the list does not show it. A group missing from a \
                                     picker is usually this rather than a permissions \
                                     problem.",
                                ),
                                InfoSection::new(
                                    "Not permissions",
                                    "A group grants no permissions, which is the usual \
                                     surprise. What a person may see or change comes from \
                                     their profile and the entity it was granted in; \
                                     authorisation is recorded per person, never per group, \
                                     so there is no way to widen someone's access by adding \
                                     them to one. Putting a person in a group changes who \
                                     is notified and who turns up in an assignment list, \
                                     never what they are allowed to do.",
                                ),
                            ],
                            links: vec![InfoLink::new("Groups", "front/group.php")],
                        }
                    }
                    if let Some(Ok(list)) = &*dropdowns.read_unchecked() {
                        DropdownsTile { list: list.clone(), open }
                    }
                }
            }
            if open() {
                if let Some(Ok(list)) = &*dropdowns.read_unchecked() {
                    DropdownList { list: list.clone() }
                }
            }
            if let Some(Err(e)) = &*dropdowns.read_unchecked() {
                Unreachable { what: "dropdowns".to_string(), error: e.clone() }
            }
            match &*groups.read_unchecked() {
                Some(Err(e)) => rsx! {
                    Unreachable { what: "groups".to_string(), error: e.clone() }
                },
                Some(Ok(list)) => rsx! {
                    if list.is_empty() {
                        p { class: "max-w-prose text-sm text-base-content/80",
                            "No groups exist yet. That is different from an error: a fresh \
                             GLPI has none, and nothing creates one on its own - the \
                             inventory agents never do, because a group says who owns or \
                             runs a machine and no agent can report that."
                        }
                    } else {
                        ul { class: "max-w-prose text-sm text-base-content/80 list-disc pl-5",
                            for g in list.iter() {
                                li { key: "{g.id}",
                                    "{g.label()}"
                                    if let Some(c) = g.comment.as_ref().filter(|c| !c.is_empty()) {
                                        span { class: "text-base-content/60", " - {c}" }
                                    }
                                }
                            }
                        }
                    }
                },
                None => rsx! { Loading {} },
            }
        }
    }
}

/// The Dropdowns tile: how many of GLPI's dropdown types hold entries.
///
/// The figure is types, not entries - which lists anybody filled in. The
/// entries per type are what the unfold shows. A refused type is reported
/// beside the figure rather than folded into it: counting it as empty would
/// state something nobody measured.
#[component]
fn DropdownsTile(list: Vec<Dropdown>, open: Signal<bool>) -> Element {
    let populated = list.iter().filter(|d| d.total.unwrap_or(0) > 0).count();
    let refused = list.iter().filter(|d| d.total.is_none()).count();
    let types = list.len();

    rsx! {
        StatTile {
            title: "Dropdowns".to_string(),
            value: populated.to_string(),
            desc: if refused == 0 {
                format!("of {types} types hold entries")
            } else {
                format!("of {types} types hold entries \u{b7} {refused} not readable")
            },
            body: "How many of GLPI\u{2019}s dropdowns hold anything. A dropdown is \
                   GLPI\u{2019}s term for a list of reusable values a field picks from \
                   instead of taking free text: manufacturers, models, types, statuses, \
                   locations. The figure counts types, not entries - which lists anyone \
                   has filled in - and the unfolded list gives the entries per type. It is \
                   counted as this app\u{2019}s account, so it is what that profile can see \
                   in its entities rather than what the tables hold."
                .to_string(),
            sections: vec![
                InfoSection::new(
                    "Which types",
                    &format!(
                        "GLPI\u{2019}s own index of what its current API serves, read live: \
                         {types} types right now, so an upgrade that adds one appears here \
                         without a change to this app. That is not the list behind \
                         GLPI\u{2019}s Setup > Dropdowns page, which its code builds from a \
                         separate list - 128 types in 12.0.1 - so a type can exist in GLPI and \
                         not be counted here."
                    ),
                ),
                InfoSection::new(
                    "Who fills them",
                    "A count does not say who made the entries, and on this install the \
                     creation dates show three sources. All 303 network port types share one \
                     second on 2026-10-30: GLPI\u{2019}s installer seeds them. The 10 \
                     manufacturers and the one computer model share one second the next \
                     morning, which is a machine writing them, not a person. The locations \
                     arrived one at a time over two days. So a large figure can be nothing \
                     but defaults, and a small one the only part anyone curated.",
                ),
                InfoSection::new(
                    "Not readable",
                    "A type GLPI refuses to show this account is listed as not readable, \
                     never as empty - an empty list and a refusal are opposite findings, and \
                     reporting the second as the first would hide a rights gap behind a \
                     plausible zero. On this install that is one type, Approval template, \
                     which the app\u{2019}s read-only profile may not see.",
                ),
            ],
            links: vec![InfoLink::new("Dropdowns", "front/dropdown.php")],
            action: rsx! {
                button {
                    class: if open() { "link link-primary font-semibold" } else { "link link-primary" },
                    onclick: move |_| {
                        let mut slot = open;
                        slot.set(!slot());
                    },
                    if open() { "hide the dropdowns" } else { "show the dropdowns" }
                }
                // The icon reference sits here because choosing an icon is a
                // Setup > Dropdowns question: a custom dropdown or asset type is
                // the only thing in GLPI that takes one.
                span { class: "text-base-content/40", " \u{b7} " }
                Link { class: "link link-primary", to: crate::app::Route::InvIcons {}, "icons" }
            },
        }
    }
}

/// The unfolded list: every type, in two runs.
///
/// First the types that hold entries or were refused, then the empty ones
/// under their own divider, each run in GLPI's order. Empty types are listed
/// rather than summarised as a count - which lists nobody has filled in is
/// worth being able to read - but after the others, so the ~20 that say
/// something are not buried among ~48 zeros. Refused types sit in the first
/// run: "not readable" is not "empty", and grouping it with the zeros would
/// say otherwise.
#[component]
fn DropdownList(list: Vec<Dropdown>) -> Element {
    let (empty, shown): (Vec<Dropdown>, Vec<Dropdown>) =
        list.iter().cloned().partition(|d| d.total == Some(0));
    let empty_count = empty.len();

    rsx! {
        div { class: "mb-5 max-w-prose",
            table { class: "table table-sm",
                thead {
                    tr {
                        th { "Dropdown" }
                        th { class: "text-right", "Entries" }
                    }
                }
                tbody {
                    for d in shown.iter() {
                        tr { key: "{d.label()}",
                            td { "{d.label()}" }
                            match d.total {
                                Some(n) => rsx! { td { class: "text-right tabular-nums", "{n}" } },
                                None => rsx! { td { class: "text-right text-base-content/60", "not readable" } },
                            }
                        }
                    }
                    if empty_count > 0 {
                        tr {
                            td { colspan: "2", class: "pt-4 text-xs font-semibold uppercase text-base-content/60",
                                "Empty \u{b7} {empty_count} types"
                            }
                        }
                        for d in empty.iter() {
                            tr { key: "empty-{d.label()}", class: "text-base-content/60",
                                td { "{d.label()}" }
                                td { class: "text-right tabular-nums", "0" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One machine on the Hardware page: GLPI's asset record and what the agents
/// found inside it, joined on the computer's id.
///
/// Either half can be missing. A machine with no agent usually has no
/// hardware rows, and that blank is the finding, so it is shown rather than
/// dropped; a hardware row with no matching asset should not happen, but it
/// is listed too rather than silently lost.
#[derive(Clone, PartialEq)]
struct Machine {
    asset: Option<ComputerStatus>,
    hw: Option<HardwareRow>,
}

/// The Computers page and the Hardware view, merged: whether anything keeps
/// each machine's record current, and what that record says is inside it.
///
/// Two fetches rather than one joined endpoint: `/api/computers` reads v2.3
/// and `/api/hardware` reads v1 (see two-apis.md), and either can fail on
/// its own. Each failure gets its own message - an unreachable upstream must
/// never render as an empty list.
#[component]
pub fn InvHardware() -> Element {
    let mut computers = use_resource(|| async move { api::fetch_computers().await });
    let mut hardware = use_resource(|| async move { api::fetch_hardware().await });

    use_future(move || async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(REFRESH_MS).await;
            computers.restart();
            hardware.restart();
        }
    });

    rsx! {
        match (&*computers.read_unchecked(), &*hardware.read_unchecked()) {
            (Some(Err(e)), _) => rsx! {
                Unreachable { what: "computers".to_string(), error: e.clone() }
            },
            (_, Some(Err(e))) => rsx! {
                Unreachable { what: "hardware".to_string(), error: e.clone() }
            },
            (Some(Ok(report)), Some(Ok(hw))) => {
                // The asset list's order (no agent first, then least recently
                // inventoried) is the backend's and is kept.
                let mut machines: Vec<Machine> = report
                    .computers
                    .iter()
                    .map(|c| Machine {
                        asset: Some(c.clone()),
                        hw: hw.iter().find(|h| h.items_id == c.id).cloned(),
                    })
                    .collect();
                machines.extend(
                    hw.iter()
                        .filter(|h| !report.computers.iter().any(|c| c.id == h.items_id))
                        .map(|h| Machine { asset: None, hw: Some(h.clone()) }),
                );
                let orphans = report.computers.iter().filter(|c| c.orphaned).count();
                let bare = hw.iter().filter(|r| r.empty).count();
                let storage: i64 = hw
                    .iter()
                    .flat_map(|r| r.disks.iter())
                    .filter_map(|d| d.totalsize)
                    .sum();
                rsx! {
                    div { class: "stats stats-vertical sm:stats-horizontal mb-5 w-full border border-base-300 bg-base-100 shadow-sm",
                        StatTile {
                            title: "Computers".to_string(),
                            value: report.computers.len().to_string(),
                            desc: "assets in GLPI".to_string(),
                            body: "Machines GLPI holds as assets. Most are created by an \
                                   inventory agent the first time it reports, which then \
                                   keeps the record current; a record can also be created by \
                                   hand, in which case nothing will ever update it unless an \
                                   agent is later installed and matched to it. The count can \
                                   surprise you, because GLPI keeps an asset after the \
                                   machine is gone - retiring hardware does not remove it, \
                                   somebody has to - and a rebuilt machine can produce a \
                                   second record rather than updating the first, if the \
                                   identity the agent reports has changed."
                                .to_string(),
                            links: vec![InfoLink::new("Computers", "front/computer.php")],
                        }
                        StatTile {
                            title: "Without an agent".to_string(),
                            value: orphans.to_string(),
                            alarm: orphans > 0,
                            desc: "nothing will update these".to_string(),
                            body: "Computers that no agent reports for. Their details are \
                                  frozen at whatever was last recorded, and nothing will \
                                  ever correct them. Why this is hard to spot: An agent that \
                                  stops reporting at least goes quiet, and the Agents page \
                                  can measure that silence. A machine with no agent never \
                                  goes quiet - it simply never changes again, which looks \
                                  exactly like hardware that has not changed. GLPI shows it \
                                  beside every other asset with nothing to distinguish it. \
                                  Common causes: The agent was never installed; it was \
                                  removed or its package uninstalled; the machine was \
                                  retired and the asset kept; or the record was created by \
                                  hand and never matched to a real agent. How this is worked \
                                  out: Each agent in GLPI points at the item it inventories. \
                                  This counts computers that no agent points at, matching on \
                                  the record GLPI itself stores - so it reflects GLPI's own \
                                  linkage, not a guess based on names."
                                .to_string(),
                            links: vec![
                                InfoLink::new("Computers", "front/computer.php"),
                                InfoLink::new("Agents", "front/agent.php"),
                            ],
                        }
                        StatTile {
                            title: "Nothing collected".to_string(),
                            value: bare.to_string(),
                            alarm: bare > 0,
                            desc: "asset exists, inventory never landed".to_string(),
                            body: "Machines with an asset record but no processor, memory, \
                                   disk or operating system recorded against them. That \
                                   usually means the record was created by hand, or that an \
                                   agent registered and then never successfully submitted; \
                                   either way GLPI lists the machine beside every other, with \
                                   nothing to say that everything known about it was typed \
                                   in. It is not the same as a machine missing one kind of \
                                   detail - a laptop that reported its disks but no memory \
                                   modules is not counted here, only machines where none of \
                                   the four arrived."
                                .to_string(),
                            links: vec![InfoLink::new("Agents", "front/agent.php")],
                        }
                        StatTile {
                            title: "Storage".to_string(),
                            value: mb(storage),
                            desc: "across every reported volume".to_string(),
                            body: "The total size of every filesystem the agents reported, \
                                   added up across the fleet. That is every volume GLPI holds \
                                   for these machines, including pseudo-filesystems the agent \
                                   reported with a size of zero: those add nothing to the \
                                   total but do appear in the per-machine volume counts \
                                   below."
                                .to_string(),
                        }
                    }

                    Panel {
                        title: "Hardware".to_string(),
                        subtitle: "Without an agent first, then least recently inventoried".to_string(),
                        info: "Every machine GLPI holds, whether anything keeps its record \
                              current, and what the agents found inside it. The columns: \
                              Agent says whether any agent reports for the machine. Type \
                              is GLPI's computer type. OS is the operating system with its \
                              kernel version. Processor is the model the agent reported, \
                              with its core and thread count and rated speed. Memory is the \
                              installed total and how many modules make it up. Storage is \
                              the sum of every volume and how full they are together. Age \
                              is when GLPI last changed the record. Serial comes from the \
                              machine's firmware, so it survives a rebuild and is the most \
                              reliable way to tell two records apart. Entity is which part \
                              of GLPI the record lives in. Order: Machines without an agent \
                              come first, then least recently inventoried: both are reasons \
                              to look, and having no agent is the worse of the two because \
                              it will never resolve on its own. Where it comes from: The \
                              asset list is the current API; the hardware is GLPI's v1 \
                              collections, one call each for the whole fleet, because the \
                              current API serves those facts only one machine at a time. \
                              Why a figure can be missing: A blank cell means the agent did \
                              not report that detail, not that the machine lacks it. \
                              Virtual machines routinely report no memory modules, and an \
                              architecture is often absent even where the operating system \
                              is known."
                            .to_string(),
                        info_links: vec![
                            InfoLink::new("Computers", "front/computer.php"),
                            InfoLink::new("Agents", "front/agent.php"),
                        ],
                        actions: rsx! {
                            RefreshControl {
                                interval_label: REFRESH_LABEL.to_string(),
                                on_refresh: move |_| {
                                    computers.restart();
                                    hardware.restart();
                                },
                            }
                        },

                        // What this list leaves out, stated rather than
                        // implied. GLPI returns soft-deleted machines unless
                        // asked not to, and a filtered list that does not say
                        // it is filtered is the same problem as an empty list
                        // that does not say it failed to look.
                        match report.deleted_excluded {
                            Some(0) => rsx! {},
                            Some(n) => rsx! {
                                div { class: "mb-3 text-sm text-base-content/70",
                                    "{n} deleted machine(s) are in GLPI's trash and are not listed. "
                                    "They are excluded because a deleted machine has no agent "
                                    "reporting for it, so it would appear here as an orphan."
                                }
                            },
                            None => rsx! {
                                div { class: "mb-3 text-sm text-base-content/70",
                                    "Deleted machines are excluded from this list, but how many "
                                    "could not be established - so this is not a claim that none "
                                    "were hidden."
                                }
                            },
                        }

                        if machines.is_empty() {
                            div { class: "text-base-content/60",
                                "No computers in GLPI yet. That is different from an error: "
                                "nothing has been inventoried."
                            }
                        } else {
                            HardwareTable { machines }
                        }
                    }
                }
            },
            _ => rsx! { Loading {} },
        }
    }
}

#[component]
fn HardwareTable(machines: Vec<Machine>) -> Element {
    rsx! {
        div { class: "overflow-x-auto",
            table { class: "table table-sm",
                thead {
                    tr {
                        th { "Agent" }
                        th { "Computer" }
                        th { "Type" }
                        th { "Operating system" }
                        th { "Processor" }
                        th { "Memory" }
                        th { "Storage" }
                        th { "Age" }
                        th { "Serial" }
                        th { "Entity" }
                    }
                }
                tbody {
                    for m in machines.iter() {
                        HardwareLine { machine: m.clone() }
                    }
                }
            }
        }
    }
}

#[component]
fn HardwareLine(machine: Machine) -> Element {
    let orphaned = machine.asset.as_ref().is_some_and(|c| c.orphaned);
    let empty = machine.hw.as_ref().is_none_or(|h| h.empty);
    let name = machine
        .asset
        .as_ref()
        .and_then(|c| c.name.clone())
        .or_else(|| machine.hw.as_ref().and_then(|h| h.computer.clone()))
        .unwrap_or_else(|| "(unnamed)".into());
    let row_class = if orphaned {
        "bg-error/5"
    } else if empty {
        "bg-warning/5"
    } else {
        ""
    };

    rsx! {
        tr { class: row_class,
            td {
                match &machine.asset {
                    Some(c) if c.orphaned => rsx! { span { class: "badge badge-error badge-sm", "none" } },
                    Some(_) => rsx! { span { class: "badge badge-success badge-sm", "yes" } },
                    None => rsx! { Dash {} },
                }
            }
            td {
                div { class: "font-medium", "{name}" }
                if let Some(c) = &machine.asset {
                    // Skipped entirely when GLPI has neither, rather
                    // than leaving a blank line under the name.
                    if !Named::label(&c.manufacturer).is_empty()
                        || !Named::label(&c.model).is_empty()
                    {
                        div { class: "text-xs text-base-content/60",
                            "{Named::label(&c.manufacturer)} {Named::label(&c.model)}"
                        }
                    }
                }
                if empty {
                    div { class: "text-xs text-warning", "nothing collected" }
                }
            }
            td { class: "text-base-content/80",
                "{machine.asset.as_ref().map(|c| Named::label(&c.kind)).unwrap_or_default()}"
            }
            match &machine.hw {
                Some(h) => rsx! {
                    HardwareOs { row: h.clone() }
                    HardwareCpu { row: h.clone() }
                    HardwareMemory { row: h.clone() }
                    HardwareStorage { row: h.clone() }
                },
                None => rsx! {
                    td { Dash {} }
                    td { Dash {} }
                    td { Dash {} }
                    td { Dash {} }
                },
            }
            // Exact timestamp on hover: Age answers the question, the raw
            // value was the widest column and answered it worst.
            match &machine.asset {
                Some(c) => rsx! {
                    td {
                        class: "whitespace-nowrap",
                        title: "Last inventory: {c.last_inventory_update.clone().unwrap_or_else(|| \"never\".into())}",
                        match c.hours_since_inventory {
                            Some(h) if h < 1 => "just now".to_string(),
                            Some(h) if h < 48 => format!("{h}h ago"),
                            Some(h) => format!("{}d ago", h / 24),
                            None => "never".to_string(),
                        }
                    }
                    td { class: "font-mono text-xs text-base-content/70", "{c.serial.clone().unwrap_or_default()}" }
                    td { class: "text-base-content/70", "{Named::label(&c.entity)}" }
                },
                None => rsx! {
                    td { Dash {} }
                    td {}
                    td {}
                },
            }
        }
    }
}

#[component]
fn Dash() -> Element {
    rsx! { span { class: "text-base-content/40", "-" } }
}

#[component]
fn HardwareOs(row: HardwareRow) -> Element {
    rsx! {
        td {
            match &row.operatingsystem {
                Some(os) => rsx! {
                    div { class: "text-base-content/80",
                        "{os.name.clone().unwrap_or_else(|| \"(unknown)\".into())}"
                    }
                    // Kernel and architecture on one sub-line: both are
                    // qualifiers on the name above rather than facts of
                    // their own, and separate rows for each made the table
                    // three lines tall for every machine.
                    if os.kernel_version.is_some() || os.architecture.is_some() {
                        div { class: "text-xs text-base-content/60",
                            "{os.kernel_version.clone().unwrap_or_default()} "
                            "{os.architecture.clone().unwrap_or_default()}"
                        }
                    }
                },
                None => rsx! { span { class: "text-base-content/40", "-" } },
            }
        }
    }
}

#[component]
fn HardwareCpu(row: HardwareRow) -> Element {
    rsx! {
        td {
            if row.processors.is_empty() {
                span { class: "text-base-content/40", "-" }
            } else {
                for p in row.processors.iter() {
                    div {
                        div { class: "text-base-content/80",
                            "{p.designation.clone().unwrap_or_else(|| \"(unknown)\".into())}"
                        }
                        div { class: "text-xs text-base-content/60",
                            if let Some(c) = p.nbcores {
                                "{c}c"
                            }
                            if let Some(t) = p.nbthreads {
                                "/{t}t"
                            }
                            if let Some(f) = p.frequency {
                                " @ {mhz(f)}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn HardwareMemory(row: HardwareRow) -> Element {
    // Modules can differ in size and type within one machine, so the sub-line
    // names the distinct kinds rather than claiming they are all alike.
    let kinds: Vec<String> = {
        let mut seen: Vec<String> = Vec::new();
        for m in row.memory.iter() {
            if let Some(d) = m.designation.clone() {
                if !seen.contains(&d) {
                    seen.push(d);
                }
            }
        }
        seen
    };

    rsx! {
        td { class: "whitespace-nowrap",
            if row.memory_mb > 0 {
                div { class: "text-base-content/80", "{mb(row.memory_mb)}" }
            } else {
                span { class: "text-base-content/40", "-" }
            }
            if !row.memory.is_empty() {
                div { class: "text-xs text-base-content/60",
                    "{row.memory.len()} module"
                    if row.memory.len() != 1 {
                        "s"
                    }
                    if !kinds.is_empty() {
                        " · {kinds.join(\", \")}"
                    }
                }
            }
        }
    }
}

#[component]
fn HardwareStorage(row: HardwareRow) -> Element {
    // Only volumes with a real size. efivarfs, tmpfs and the rest report
    // zero, and averaging them in would drag every machine's usage toward
    // nothing while adding rows that say the same thing.
    let real: Vec<&api::Disk> = row
        .disks
        .iter()
        .filter(|d| d.totalsize.unwrap_or(0) > 0)
        .collect();
    let total: i64 = real.iter().filter_map(|d| d.totalsize).sum();
    let free: i64 = real.iter().filter_map(|d| d.freesize).sum();
    let used_percent = (total > 0).then(|| ((total - free) * 100) / total);

    rsx! {
        td { class: "whitespace-nowrap",
            if total > 0 {
                div { class: "text-base-content/80",
                    "{mb(total)}"
                    if let Some(p) = used_percent {
                        span { class: if p >= 90 { "text-error" } else { "text-base-content/60" },
                            " · {p}% used"
                        }
                    }
                }
            } else {
                span { class: "text-base-content/40", "-" }
            }
            if !row.disks.is_empty() {
                div {
                    class: "text-xs text-base-content/60",
                    title: "{row.disks.iter().map(|d| d.mountpoint.clone().or_else(|| d.name.clone()).unwrap_or_default()).collect::<Vec<_>>().join(\", \")}",
                    "{real.len()} volume"
                    if real.len() != 1 {
                        "s"
                    }
                    // Pseudo-filesystems are counted but not sized, and
                    // saying so is cheaper than leaving the two numbers to
                    // disagree silently.
                    if row.disks.len() != real.len() {
                        " (+{row.disks.len() - real.len()} unsized)"
                    }
                }
            }
        }
    }
}

/// Rows rendered before the table stops and asks for a filter.
///
/// Not a limit on what was fetched - the count above the table is always the
/// true total. A single NixOS machine holds 1330 titles and the fleet figure
/// grows from there; past a few hundred rows the browser spends longer
/// laying out the table than the backend spent collecting it, and nobody
/// reads row 900 anyway.
const SOFTWARE_ROW_CAP: usize = 200;

#[component]
pub fn InvSoftware() -> Element {
    let mut report = use_resource(|| async move { api::fetch_software().await });
    let mut query = use_signal(String::new);

    use_future(move || async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(REFRESH_MS).await;
            report.restart();
        }
    });

    rsx! {
        match &*report.read_unchecked() {
            Some(Err(e)) => rsx! {
                Unreachable { what: "software".to_string(), error: e.clone() }
            },
            Some(Ok(r)) => {
                let q = query().trim().to_lowercase();
                let matched: Vec<SoftwareRow> = r
                    .rows
                    .iter()
                    .filter(|row| {
                        q.is_empty()
                            || row
                                .name
                                .as_deref()
                                .is_some_and(|n| n.to_lowercase().contains(&q))
                    })
                    .cloned()
                    .collect();
                let spread = r.rows.iter().filter(|row| row.versions.len() > 1).count();

                rsx! {
                    div { class: "stats stats-vertical sm:stats-horizontal mb-5 w-full border border-base-300 bg-base-100 shadow-sm",
                        StatTile {
                            title: "Titles".to_string(),
                            value: r.rows.len().to_string(),
                            desc: "distinct software packages".to_string(),
                            body: "Distinct software titles installed somewhere in the fleet. \
                                   A title installed at four versions still counts once."
                                .to_string(),
                            links: vec![InfoLink::new("Software", "front/software.php")],
                        }
                        StatTile {
                            title: "Installations".to_string(),
                            value: r.installs.to_string(),
                            desc: "across {r.computers_covered} machine(s)".to_string(),
                            body: "One per installed version per machine. Higher than the \
                                   title count whenever a machine carries more than one \
                                   version of the same software. It can look enormous: on a \
                                   package-managed system every library is a title in its own \
                                   right, so a single Linux machine commonly reports well \
                                   over a thousand. That is the agent working correctly, not \
                                   a fault."
                                .to_string(),
                        }
                        StatTile {
                            title: "Multiple versions".to_string(),
                            value: spread.to_string(),
                            desc: "titles not on one version".to_string(),
                            body: "Titles present at more than one version across the fleet - \
                                   the usual shape of a rollout that was started and not \
                                   finished. Not automatically a problem: several versions of \
                                   a shared library installed side by side is normal on some \
                                   systems and deliberate on others. This counts the cases \
                                   worth a look, it does not judge them."
                                .to_string(),
                        }
                    }

                    Panel {
                        title: "Software".to_string(),
                        subtitle: "Most widely installed first".to_string(),
                        info: "Every software title the agents reported, and how far across \
                               the fleet each one reaches. Machines is how many distinct \
                               computers carry the title; Installations counts each installed \
                               version separately, so it is the larger number when one \
                               machine holds two versions; Versions lists the distinct \
                               version strings found. This needed the older API: the current \
                               one reports an installation by its version alone - \"1.33.7\", \
                               with no title attached - and serves the version-to-title \
                               mapping only one title at a time, about 1330 requests on this \
                               install, where the v1 collection returns the whole mapping in \
                               one call."
                            .to_string(),
                        info_links: vec![InfoLink::new("Software", "front/software.php")],
                        actions: rsx! {
                            RefreshControl {
                                interval_label: REFRESH_LABEL.to_string(),
                                on_refresh: move |_| report.restart(),
                            }
                        },

                        if r.rows.is_empty() {
                            div { class: "text-base-content/60",
                                "No software recorded. That is different from an error: no "
                                "agent has reported an installed package."
                            }
                        } else {
                            div { class: "mb-3 flex flex-wrap items-center gap-3",
                                input {
                                    class: "input input-sm w-56",
                                    r#type: "search",
                                    placeholder: "Filter by name…",
                                    value: "{query}",
                                    oninput: move |e| query.set(e.value()),
                                }
                                span { class: "text-xs text-base-content/60",
                                    "{matched.len()} of {r.rows.len()} titles"
                                    if matched.len() > SOFTWARE_ROW_CAP {
                                        ", showing the first {SOFTWARE_ROW_CAP}"
                                    }
                                }
                            }

                            if matched.is_empty() {
                                div { class: "text-base-content/60",
                                    "No title matches that filter."
                                }
                            } else {
                                SoftwareTable {
                                    rows: matched.iter().take(SOFTWARE_ROW_CAP).cloned().collect::<Vec<_>>(),
                                }
                            }
                        }
                    }
                }
            },
            None => rsx! { Loading {} },
        }
    }
}

#[component]
fn SoftwareTable(rows: Vec<SoftwareRow>) -> Element {
    rsx! {
        div { class: "overflow-x-auto",
            table { class: "table table-sm",
                thead {
                    tr {
                        th { "Software" }
                        th { "Versions" }
                        th { class: "text-right", "Machines" }
                        th { class: "text-right", "Installations" }
                    }
                }
                tbody {
                    for r in rows.iter() {
                        tr {
                            td { class: "font-medium", "{r.label()}" }
                            td {
                                div { class: "font-mono text-xs text-base-content/70",
                                    "{r.versions.join(\", \")}"
                                }
                                if r.versions.len() > 1 {
                                    div { class: "text-xs text-warning",
                                        "{r.versions.len()} versions"
                                    }
                                }
                            }
                            td { class: "text-right tabular-nums", "{r.computers}" }
                            td { class: "text-right tabular-nums text-base-content/70",
                                "{r.installs}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn InvNetwork() -> Element {
    let mut rows = use_resource(|| async move { api::fetch_network().await });

    use_future(move || async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(REFRESH_MS).await;
            rows.restart();
        }
    });

    rsx! {
        match &*rows.read_unchecked() {
            Some(Err(e)) => rsx! {
                Unreachable { what: "the network inventory".to_string(), error: e.clone() }
            },
            Some(Ok(list)) => {
                let ports: usize = list.iter().map(|r| r.ports.len()).sum();
                let addressed = list
                    .iter()
                    .flat_map(|r| r.ports.iter())
                    .filter(|p| !p.ips.is_empty())
                    .count();
                let bare = list.iter().filter(|r| r.empty).count();

                rsx! {
                    div { class: "stats stats-vertical sm:stats-horizontal mb-5 w-full border border-base-300 bg-base-100 shadow-sm",
                        StatTile {
                            title: "Ports".to_string(),
                            value: ports.to_string(),
                            desc: "network interfaces reported".to_string(),
                            body: "Every network interface the agents reported, loopback \
                                   included - GLPI records it like any other."
                                .to_string(),
                            links: vec![InfoLink::new("Computers", "front/computer.php")],
                        }
                        StatTile {
                            title: "With an address".to_string(),
                            value: addressed.to_string(),
                            desc: "of {ports} carry an IP".to_string(),
                            body: "Ports with at least one address recorded against them, v4 \
                                   or v6. A port with none is usually simply down."
                                .to_string(),
                        }
                        StatTile {
                            title: "No port recorded".to_string(),
                            value: bare.to_string(),
                            alarm: bare > 0,
                            desc: "machines with no interface at all".to_string(),
                            body: "Machines where no network interface was reported. A \
                                   networked machine that reports none has usually never had \
                                   a successful inventory. Essentially every real machine has \
                                   at least a loopback interface, so none at all points at \
                                   the asset record rather than the network - typically one \
                                   created by hand, or one whose agent has never submitted \
                                   successfully."
                                .to_string(),
                        }
                    }

                    Panel {
                        title: "Network".to_string(),
                        subtitle: "One row per port, machines without any first".to_string(),
                        info: "The network interfaces each machine reported, with their \
                              hardware addresses and the IP addresses on them. The columns: \
                              Port is the interface name as the operating system knows it. \
                              Type is what kind of interface GLPI recorded - Ethernet, Wifi, \
                              Local for loopback. MAC is the hardware address, and Addresses \
                              lists every IP on that interface, v4 and v6 together. This \
                              page could not be built on the current API: Network ports have \
                              a schema in GLPI's current API but no address to fetch them \
                              from, and IP addresses are absent from it entirely. The \
                              nearest it offers is a MAC per network card, one request per \
                              machine, with no addresses attached. The older API serves \
                              ports and addresses for the whole fleet in two calls, which is \
                              why this page uses it. Addresses are matched to the right \
                              interface: GLPI hangs an address off a name, and the name off \
                              a port, so an address is traced back through both rather than \
                              merely attributed to the machine. An address on the wrong \
                              interface is usually the thing worth finding."
                            .to_string(),
                        info_links: vec![InfoLink::new("Computers", "front/computer.php")],
                        actions: rsx! {
                            RefreshControl {
                                interval_label: REFRESH_LABEL.to_string(),
                                on_refresh: move |_| rows.restart(),
                            }
                        },

                        if list.is_empty() {
                            div { class: "text-base-content/60",
                                "No computers in GLPI yet. That is different from an error: "
                                "nothing has been inventoried."
                            }
                        } else {
                            NetworkTable { rows: list.clone() }
                        }
                    }
                }
            },
            None => rsx! { Loading {} },
        }
    }
}

#[component]
fn NetworkTable(rows: Vec<NetworkRow>) -> Element {
    rsx! {
        div { class: "overflow-x-auto",
            table { class: "table table-sm",
                thead {
                    tr {
                        th { "Computer" }
                        th { "Port" }
                        th { "Type" }
                        th { "MAC" }
                        th { "Addresses" }
                    }
                }
                tbody {
                    for r in rows.iter() {
                        // A machine with no port still gets a row. Dropping it
                        // would hide the one state this page flags, and the
                        // machine would simply be absent with nothing to say
                        // it had been looked at.
                        if r.empty {
                            tr { class: "bg-warning/5",
                                td { class: "font-medium",
                                    "{r.computer.clone().unwrap_or_else(|| \"(unnamed)\".into())}"
                                }
                                td { class: "text-warning", colspan: "4", "no interface reported" }
                            }
                        }
                        for (i, p) in r.ports.iter().enumerate() {
                            tr {
                                // The machine name on its first port only, so
                                // the eye groups the ports under it rather
                                // than reading the same name four times.
                                td { class: "font-medium",
                                    if i == 0 {
                                        "{r.computer.clone().unwrap_or_else(|| \"(unnamed)\".into())}"
                                    }
                                }
                                td { class: "font-mono text-xs",
                                    "{p.name.clone().unwrap_or_default()}"
                                }
                                td { class: "text-base-content/70",
                                    "{p.kind()}"
                                    if !p.is_dynamic {
                                        div { class: "text-xs text-base-content/50", "entered by hand" }
                                    }
                                }
                                td { class: "font-mono text-xs text-base-content/70",
                                    "{p.mac.clone().unwrap_or_default()}"
                                }
                                td {
                                    if p.ips.is_empty() {
                                        span { class: "text-base-content/40", "-" }
                                    } else {
                                        for ip in p.ips.iter() {
                                            div { class: "font-mono text-xs", "{ip}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The one that is not waiting on us.
#[component]
pub fn InvRefused() -> Element {
    let report = use_resource(|| async move { crate::api::fetch_refused().await });

    rsx! {
        Panel {
            title: "Refused".to_string(),
            subtitle: "Submissions GLPI threw away".to_string(),
            info: "Equipment GLPI rejected when an agent tried to submit it. The agent \
                  reports success and exits cleanly; nothing appears; nothing says why. Why \
                  this is the failure worth catching: The agent runs, reports success and \
                  exits cleanly; GLPI rejects what it sent; the machine never appears, or \
                  its record silently stops being updated. Nothing in the agent's own log \
                  says so. Worse, the agent still counts as reporting on the Agents page, \
                  because GLPI records the moment of contact before it inspects what was \
                  sent - so this failure looks healthy from every other angle. Where this \
                  comes from: GLPI's database, directly. There is no address for refused \
                  equipment anywhere in its API - not the current one, not the older one - \
                  so this is the single thing in the app that is not read through GLPI's own \
                  interface. Does that step around GLPI's permissions?: It would, left \
                  alone, which is why it is not left alone. The rows shown are restricted to \
                  the same entities the API reports as visible, so this page means the same \
                  thing by \"everything\" as every other page. That restriction is now the \
                  whole of it: the database account used to be narrower than the one the \
                  rest of the app signs in with, and is not any more - it holds every \
                  privilege on this server. What keeps this page honest is the entity filter \
                  above and the single query behind it, not the grant."
                .to_string(),
            info_links: vec![
                InfoLink::new("Import rules", "front/ruleimportasset.php"),
                InfoLink::new("Agents", "front/agent.php"),
            ],

            match &*report.read_unchecked() {
                Some(Err(e)) => rsx! {
                    div { class: "alert alert-error",
                        div {
                            div { class: "font-semibold", "Could not read refusals." }
                            pre { class: "mt-1 text-xs break-all whitespace-pre-wrap", "{e}" }
                        }
                    }
                },

                // Not configured is not the same as nothing to report, and
                // must never render as the reassuring one.
                Some(Ok(r)) if !r.configured => rsx! {
                    div { class: "alert alert-warning",
                        div {
                            div { class: "font-semibold", "No database access configured." }
                            div { class: "text-sm",
                                "Refused submissions exist only in GLPI's database, so this \
                                page cannot say whether there are any. That is different \
                                from saying there are none."
                            }
                        }
                    }
                },

                Some(Ok(r)) if r.rows.is_empty() => rsx! {
                    div { class: "rounded-box border border-base-300 p-4 text-base-content/70",
                        "No refused submissions recorded. Every inventory GLPI received was "
                        "accepted."
                    }
                },

                Some(Ok(r)) => rsx! { RefusedTable { rows: r.rows.clone() } },

                None => rsx! {
                    div { class: "flex items-center gap-2 text-base-content/60",
                        span { class: "loading loading-spinner loading-sm" }
                        "Loading…"
                    }
                },
            }
        }
    }
}

#[component]
fn RefusedTable(rows: Vec<crate::api::Refused>) -> Element {
    rsx! {
        div { class: "overflow-x-auto",
            table { class: "table table-sm",
                thead {
                    tr {
                        th { "When" }
                        th { "Name" }
                        th { "Type" }
                        th { "Serial" }
                        th { "From" }
                        th { "Rule" }
                    }
                }
                tbody {
                    for r in rows.iter() {
                        tr {
                            td { class: "whitespace-nowrap text-base-content/80",
                                "{r.date_creation.clone().unwrap_or_default()}"
                            }
                            td { class: "font-medium", "{r.name.clone().unwrap_or_default()}" }
                            td { class: "text-base-content/80", "{r.itemtype.clone().unwrap_or_default()}" }
                            td { class: "font-mono text-xs", "{r.serial.clone().unwrap_or_default()}" }
                            td { class: "font-mono text-xs text-base-content/70", "{r.ip.clone().unwrap_or_default()}" }
                            td {
                                // GLPI replays the rules against this exact
                                // submission, which answers "why" far better
                                // than a rule name would.
                                if let Some(id) = r.id.into() {
                                    RuleLink { refused_id: id, rules_id: r.rules_id }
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
fn RuleLink(refused_id: i64, rules_id: Option<i64>) -> Element {
    let href = crate::glpi_link::link(&format!(
        "front/rulesengine.test.php?sub_type=RuleImportAsset&refusedequipments_id={refused_id}"
    ));
    let label = match rules_id {
        Some(id) => format!("rule {id}"),
        None => "replay".to_string(),
    };

    rsx! {
        if let Some(h) = href {
            a {
                class: "link link-primary text-xs",
                href: "{h}",
                target: "_blank",
                rel: "noopener noreferrer",
                "{label} ↗"
            }
        } else {
            span { class: "text-xs text-base-content/60", "{label}" }
        }
    }
}
