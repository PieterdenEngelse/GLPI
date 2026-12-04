//! The one page that answers the question: which agents have gone quiet?
use crate::api::{self, AgentStatus};
use crate::components::{
    FetchError, InfoButton, InfoLink, InfoSection, Panel, RefreshControl, ScopeNote, StatRow,
};
use dioxus::prelude::*;

/// How often the table re-reads the backend.
///
/// Five minutes, not five seconds. The agent timer behind this data runs
/// once a day, and the number the page derives from it is in whole hours, so
/// a faster poll could not show anything new - it would only cost GLPI a
/// query plus the COUNT it runs for the total, every tick, forever. What the
/// interval has to beat is a dashboard left open overnight still showing
/// yesterday's hours, and minutes beat that comfortably.
const REFRESH_MS: u32 = 5 * 60 * 1000;
const REFRESH_LABEL: &str = "5m";

#[component]
pub fn Agents() -> Element {
    let mut agents = use_resource(|| async move { api::fetch_agents().await });

    // use_future, not a spawn per render: this runs once for the life of the
    // component. restart() re-runs the resource in place, so the table keeps
    // showing the previous rows until the new ones land rather than blinking
    // back through the loading state every five minutes.
    use_future(move || async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(REFRESH_MS).await;
            agents.restart();
        }
    });

    rsx! {
        match &*agents.read_unchecked() {
            // An unreachable backend must not look like an empty fleet. The
            // two mean opposite things and the page says which it is.
            Some(Err(e)) => rsx! {
                FetchError { error: e.clone() }
            },

            Some(Ok(list)) => rsx! {
                StatRow { agents: list.clone() }

                Panel {
                    title: "Registered agents".to_string(),
                    subtitle: "Most overdue first".to_string(),
                    info: "Every inventory agent registered in GLPI, with the one judgement \
                          this app adds: whether it is still reporting. The columns: Status \
                          is the summary. Agent shows the name of the computer the agent is \
                          attached to and, beneath it, the agent's version (useful for \
                          spotting a fleet drifting apart) and the identifier the agent \
                          reports itself under - GLPI matches on that identifier between \
                          runs, not on the hostname. Age is how long since the last \
                          check-in; hover it for the exact timestamp. From is the address the last submission arrived from. The order: \
                          Most overdue first, always. The reason to open this page is to \
                          find what has stopped reporting, so the answer is on the first row \
                          rather than somewhere down an alphabetical list. How often it \
                          updates: The table re-reads every five minutes, and Refresh now \
                          does it immediately. Five minutes rather than five seconds because \
                          the underlying agents report once a day - a faster poll could not \
                          show anything new and would only add load to GLPI."
                        .to_string(),
                    info_links: vec![InfoLink::new("Agents", "front/agent.php")],
                    // What an agent needs on each OS to report everything.
                    // A named link, not the icon: it is a how-to for the
                    // machines behind the rows, not an explanation of the
                    // panel. One tab per OS - separate subjects.
                    beside_title: rsx! {
                        InfoButton {
                            title: "Agent config per OS".to_string(),
                            body: CONFIG_BODY.to_string(),
                            sections: config_sections(),
                            label: Some("config".to_string()),
                            distinct_subjects: true,
                        }
                    },
                    actions: rsx! {
                        RefreshControl {
                            interval_label: REFRESH_LABEL.to_string(),
                            on_refresh: move |_| agents.restart(),
                        }
                    },

                    // Above the table: the scope qualifies every row in it, so
                    // reading it afterwards is too late.
                    ScopeNote {}

                    if list.is_empty() {
                        div { class: "text-base-content/60",
                            "No agents registered yet. GLPI has nothing to report, "
                            "which is different from an error."
                        }
                    } else {
                        AgentTable { agents: list.clone() }
                    }
                }
            },

            None => rsx! {
                div { class: "flex items-center gap-2 text-base-content/60",
                    span { class: "loading loading-spinner loading-sm" }
                    "Loading…"
                }
            },
        }
    }
}

const CONFIG_BODY: &str = "What each OS needs before its agent reports everything. Most \
    inventory modules switch themselves on per run: each checks whether its tool exists \
    (docker, mysql, upower...) and stays silent when it does not. So a missing tool never \
    shows as an error - only as a section that never arrives in GLPI.";

/// Checked against the glpi-agent 1.20 source (each module's isEnabled) and,
/// for NixOS, against this machine on 2026-12-04.
fn config_sections() -> Vec<InfoSection> {
    vec![
        InfoSection::new(
            "Windows",
            "Install the GLPI Agent MSI as a service and point it at GLPI's site root. It \
             ships its own Perl, and printers (WMI) and software (registry) need nothing \
             extra.\n\n\
             Databases: the MySQL module only runs when mysql.exe is on the system PATH \
             (sqlcmd for MSSQL), and it connects with no password unless GLPI hands it a \
             credential - a Windows MariaDB root normally has one, so give it a credential.",
        ),
        InfoSection::new(
            "NixOS",
            r#"The agent never sees the system PATH. glpi-agent.service only gets the short list in glpi-agent.nix. Even after you install Docker, the agent won't find it. MariaDB was missing for exactly this reason.

The fix is to give the agent everything installed system-wide. Tested: with /run/current-system/sw/bin added to its PATH, the Upower, SSH and LVM modules switch on right away, because those tools are already installed.

! sudo sed -i 's|^\(\s*\)config.services.mysql.package .*$|&\n\1# everything installed system-wide, so modules (docker, virsh, flatpak, ...) switch on by themselves when it is installed\n\1"/run/current-system/sw"|' /etc/nixos/glpi-agent.nix && sudo nixos-rebuild switch --flake /etc/nixos#nixos && sudo systemctl start glpi-agent.service && journalctl -u glpi-agent.service -n 30 --no-pager | grep -iE 'error|inventory'

The line goes right after the mysql line (config.services.mysql.package), so the database client stays available even if it is later removed from the system.

Two limits. Tools installed only for a user (home-manager, /etc/profiles/per-user) are still not seen, because the agent runs as root - only system-wide installs count. Printers are different: they need the Perl module Net::CUPS, not a program on the PATH - set environment.PERL5LIB = pkgs.perlPackages.makePerlPath [ pkgs.perlPackages.NetCUPS ] on the service.

All three (mysql, the system PATH, Net::CUPS) are applied on this machine as of 2026-12-04."#,
        ),
        InfoSection::new(
            "Other Linux",
            "Install the distro package or upstream's Linux installer; it runs as root \
             under systemd with the normal system PATH, so the NixOS problem does not \
             exist here - an installed tool is found on the next run. Set server (and \
             ca-cert-file for a self-signed GLPI) in /etc/glpi-agent/agent.cfg.\n\n\
             Make sure dmidecode is installed (hardware, BIOS, memory). Databases: the \
             mysql client must exist; root then connects over the socket where root uses \
             unix_socket auth (the Debian/Ubuntu MariaDB default), otherwise give it a \
             credential. Printers: install Net::CUPS (Debian/Ubuntu: libnet-cups-perl).",
        ),
    ]
}

#[component]
fn AgentTable(agents: Vec<AgentStatus>) -> Element {
    // GLPI sets tag only if services.glpi-agent.tag was configured, so on most
    // installs the column is empty for every row. Dropping it when nothing has
    // one keeps the table's width meaning something.
    let any_tag = agents
        .iter()
        .any(|a| a.tag.as_deref().is_some_and(|t| !t.is_empty()));

    rsx! {
        // The table scrolls inside its own box; the page never scrolls sideways.
        div { class: "overflow-x-auto",
            table { class: "table table-sm table-pin-rows",
                thead {
                    tr {
                        th { "Status" }
                        th { "Agent" }
                        th { "Age" }
                        if any_tag {
                            th { "Tag" }
                        }
                        th { "From" }
                    }
                }
                tbody {
                    for a in agents.iter() {
                        tr {
                            class: if a.stale {
                                "bg-error/5"
                            } else if a.not_landing {
                                "bg-warning/5"
                            } else {
                                ""
                            },
                            td {
                                if a.stale {
                                    span { class: "badge badge-error badge-sm", "stale" }
                                } else if a.not_landing {
                                    // Amber, not red: this agent is doing its job.
                                    // Something downstream is discarding the result.
                                    span {
                                        class: "badge badge-warning badge-sm",
                                        title: "Reporting normally, but its asset is not being updated",
                                        "not landing"
                                    }
                                } else {
                                    span { class: "badge badge-success badge-sm", "ok" }
                                }
                            }
                            td {
                                // The computer's name first: the agent's own
                                // name is its deviceid on most installs
                                // ("nixos-2026-10-31-08-36-00"), which nobody
                                // recognises as their machine.
                                div { class: "font-medium",
                                    "{a.computer_name.clone().or_else(|| a.name.clone()).unwrap_or_else(|| \"(unnamed)\".into())}"
                                }
                                // Version sits here, not in its own column: a
                                // fourth column is the first thing a narrow
                                // window or a cropped screenshot loses, and the
                                // version was missed exactly that way.
                                div { class: "flex flex-wrap items-center gap-2 text-xs text-base-content/60",
                                    if let Some(v) = a.version.clone() {
                                        span { class: "badge badge-ghost badge-sm font-mono whitespace-nowrap",
                                            "glpi-agent {v}"
                                        }
                                    }
                                    // Shown only when it adds something: on most
                                    // rows without a computer name, deviceid and
                                    // name are the same string.
                                    if a.deviceid.is_some()
                                        && a.deviceid != a.computer_name.clone().or_else(|| a.name.clone())
                                    {
                                        span { class: "font-mono", "{a.deviceid.clone().unwrap_or_default()}" }
                                    }
                                }
                            }
                            // The exact timestamp moves to the hover title. Age
                            // is the question - "is this machine overdue" - and
                            // the raw value was the widest column on the page
                            // while answering it worst.
                            td {
                                class: if a.stale { "whitespace-nowrap font-semibold text-error" } else { "whitespace-nowrap" },
                                title: "Last contact: {a.last_contact.clone().unwrap_or_else(|| \"never\".into())}",
                                match a.hours_since_contact {
                                    Some(h) if h < 1 => "just now".to_string(),
                                    Some(h) if h < 48 => format!("{h}h ago"),
                                    Some(h) => format!("{}d ago", h / 24),
                                    None => "never".to_string(),
                                }
                            }
                            if any_tag {
                                td { class: "text-base-content/70", "{a.tag.clone().unwrap_or_default()}" }
                            }
                            td { class: "font-mono text-xs text-base-content/70", "{a.remote_address.clone().unwrap_or_default()}" }
                        }
                    }
                }
            }
        }
    }
}
