//! The icon reference: GLPI's Tabler icons sorted by the relation a CI plays,
//! not by what the icon looks like.
//!
//! Reached from the "icons" link on the Dropdowns tile in /inv/general, for
//! the one place GLPI lets anyone choose an icon - Setup > Asset definitions
//! and Setup > Dropdowns > Dropdown definition. Tabler's own categories
//! (Devices, Food, Arrows...) say nothing about where a thing sits in a CMDB;
//! the rows here are GLPI's own relation tables, verified against 12.0.1.
//!
//! Below the relations, every icon GLPI's picker offers in the categories it
//! shows them under - icon_data.rs, generated from GLPI's own definitions.
//!
//! THE FONT IS A COPY OF GLPI'S, SERVED BY THIS APP. GLPI serves
//! tabler-icons.woff2 with no Access-Control-Allow-Origin header, so a browser
//! on this app's origin refuses to load it from GLPI's. assets/fonts holds the
//! same file unmodified (Tabler Icons 3.35.0, MIT - the licence sits beside
//! it). 831 KB, fetched only when this page is opened.
use crate::components::{InfoButton, InfoLink, Panel};
use crate::pages::icon_data::CATEGORIES;
use dioxus::prelude::*;
use std::collections::HashSet;

const FONT: Asset = asset!("/assets/fonts/tabler-icons.woff2");

/// The font-family name this page declares. Not GLPI's "tabler-icons", so it
/// can never be confused with a stylesheet that declares that one.
const FAMILY: &str = "tabler-icons-glpi";

struct Role {
    relation: &'static str,
    tables: &'static str,
    note: &'static str,
    /// (Tabler name without the `ti-` prefix, codepoint in the font).
    icons: &'static [(&'static str, u32)],
    /// GLPI-only aliases for this relation: (alias, Tabler icon it draws,
    /// codepoint). See ALIASES.
    aliases: &'static [(&'static str, &'static str, u32)],
}

/// Names Tabler does not have, added to GLPI by glpi.nix as CSS aliases
/// (/etc/nixos/glpi-icon-aliases.css) that draw an existing glyph, and listed
/// in the picker's CMDB groups (glpi-icon-relations.js). Same five in all
/// three places - change them together.
const VM: (&str, &str, u32) = ("vm", "cube", 0xfa97);
const FIREWALL: (&str, &str, u32) = ("firewall", "wall", 0xef7a);
const RACK: (&str, &str, u32) = ("rack", "server-2", 0xf07c);
const CLUSTER: (&str, &str, u32) = ("cluster", "box-multiple", 0xee17);
const ETHERNET: (&str, &str, u32) = ("ethernet", "plug-connected", 0xf00a);

const ROLES: &[Role] = &[
    Role {
        relation: "Is located in",
        tables: "glpi_locations, glpi_items_racks",
        note: "Where a CI sits: a site, a room, a rack, or a cloud. This is the role your Cloud and Local locations play.",
        icons: &[("building", 0xea4f), ("building-skyscraper", 0xec39), ("map-pin", 0xeae8), ("cloud", 0xea76), ("cloud-computing", 0xf1d0)],
        aliases: &[RACK],
    },
    Role {
        relation: "Is part of",
        tables: "glpi_items_clusters, glpi_appliances_items",
        note: "Membership in something larger than one machine: a cluster, or an appliance - GLPI's name for a business service made of several items.",
        icons: &[("stack-2", 0xeef7), ("stack-3", 0xef9d), ("layers-intersect", 0xeac9), ("components", 0xefa5)],
        aliases: &[CLUSTER],
    },
    Role {
        relation: "Hosts",
        tables: "the asset tables themselves",
        note: "The hardware CI that other things run on or plug into. Compute, in your locations.",
        icons: &[("server", 0xeb1f), ("server-2", 0xf07c), ("server-bolt", 0xf320), ("device-desktop", 0xea89), ("device-laptop", 0xeb64), ("device-mobile", 0xea8a), ("printer", 0xeb0e), ("device-tv", 0xea8d)],
        aliases: &[VM],
    },
    Role {
        relation: "Consists of",
        tables: "glpi_items_disks, glpi_items_devicefirmwares, glpi_items_devicesimcards, glpi_items_devicenetworkcards",
        note: "The components inside a machine. They have no life of their own in a CMDB; they are read from the machine that holds them.",
        icons: &[("cpu", 0xef8e), ("cpu-2", 0xf075), ("device-sd-card", 0xf384), ("disc", 0xea90), ("battery", 0xea34)],
        aliases: &[],
    },
    Role {
        relation: "Runs",
        tables: "glpi_items_softwareversions, glpi_items_operatingsystems, glpi_databaseinstances",
        note: "What is installed or running on a host. Software, in your locations.",
        icons: &[("apps", 0xebb6), ("package", 0xeaff), ("packages", 0xf2c9), ("terminal-2", 0xebef), ("database", 0xea88), ("brand-docker", 0xedca), ("brand-windows", 0xecd8), ("brand-ubuntu", 0xef59)],
        aliases: &[],
    },
    Role {
        relation: "Connects to",
        tables: "glpi_networkports_networkports, glpi_items_lines",
        note: "Port-to-port links and lines between CIs. Network, in your locations.",
        icons: &[("network", 0xf09f), ("router", 0xeb18), ("switch-horizontal", 0xeb31), ("wifi", 0xeb52), ("topology-star", 0xf5e5), ("topology-ring", 0xf5df), ("sitemap", 0xeb9d), ("plug-connected", 0xf00a)],
        aliases: &[ETHERNET, FIREWALL],
    },
    Role {
        relation: "Is exposed as",
        tables: "glpi_domains_items, glpi_certificates_items, glpi_items_remotemanagements",
        note: "How a CI is reached or trusted from outside: a domain name, a certificate, a remote-management address.",
        icons: &[("world-www", 0xf38f), ("world", 0xeb54), ("certificate", 0xed76), ("lock", 0xeae2), ("shield-lock", 0xed58)],
        aliases: &[],
    },
    Role {
        relation: "Is owned / run by",
        tables: "glpi_groups_items, glpi_users",
        note: "Who uses it and who answers for it - the Group and Group in charge fields on an asset.",
        icons: &[("users", 0xebf2), ("user", 0xeb4d), ("user-star", 0xf7d1)],
        aliases: &[],
    },
    Role {
        relation: "Is bound by",
        tables: "glpi_contracts_items, glpi_infocoms, glpi_suppliers, glpi_softwarelicenses",
        note: "The commercial side: the contract, the purchase record, the supplier, the licence.",
        icons: &[("briefcase", 0xea46), ("license", 0xebc0), ("file-certificate", 0xed4d), ("receipt", 0xedfd), ("file-invoice", 0xeb67), ("truck", 0xebc4), ("building-store", 0xea4e)],
        aliases: &[],
    },
    Role {
        relation: "Is documented / affected by",
        tables: "glpi_documents_items, glpi_items_tickets, glpi_items_projects",
        note: "Paperwork and work attached to a CI: documents, tickets, projects.",
        icons: &[("file-text", 0xeaa2), ("paperclip", 0xeb02), ("ticket", 0xeb3d), ("tool", 0xeb40), ("alert-triangle", 0xea06)],
        aliases: &[],
    },
    Role {
        relation: "Depends on / impacts",
        tables: "glpi_impactrelations",
        note: "GLPI's impact analysis: if this CI fails, what else is affected. The only relation GLPI lets you draw freely between any two items.",
        icons: &[("link", 0xeade), ("affiliate", 0xedff), ("hierarchy", 0xee9e), ("binary-tree", 0xf5d4), ("arrows-split", 0xedb5), ("arrows-join", 0xedaf), ("route", 0xeb17), ("git-branch", 0xeab2)],
        aliases: &[],
    },
];

#[component]
pub fn InvIcons() -> Element {
    rsx! {
        style {
            "@font-face {{ font-family: '{FAMILY}'; src: url('{FONT}') format('woff2'); font-display: block; }}"
        }
        Panel {
            title: "Icons by relation".to_string(),
            subtitle: "GLPI's Tabler icons, sorted by the role a CI plays".to_string(),
            info: "A reference for choosing an icon in GLPI, which you can do in exactly \
                  two places: Setup > Asset definitions and Setup > Dropdowns > Dropdown \
                  definition. Leave it empty there and GLPI uses ti-box.\n\nGLPI 12.0.1 \
                  ships 4,964 Tabler icons. Tabler sorts them by appearance - Devices, \
                  Food, Arrows - which says nothing about a CMDB. These rows sort the \
                  roughly 70 that mean something by the relation GLPI records instead, \
                  one row per kind of relation table.\n\nA row is a relation, not a kind of \
                  object. A server is Hosts seen from its software, Is located in seen from \
                  its site, and Consists of seen from its disks, so the same icon can fairly \
                  sit in more than one row. Pick by the relation the screen is about."
                .to_string(),
            div { class: "overflow-x-auto",
                table { class: "table table-sm",
                    thead {
                        tr {
                            th { "#" }
                            th { "Relation" }
                            th { "Icons" }
                            th { "GLPI tables" }
                        }
                    }
                    tbody {
                        for (i, r) in ROLES.iter().enumerate() {
                            tr { key: "{r.relation}", class: "align-top",
                                td { class: "tabular-nums text-base-content/60", "{i + 1}" }
                                td { class: "min-w-48",
                                    div { class: "font-semibold", "{r.relation}" }
                                    div { class: "mt-1 text-xs text-base-content/70", "{r.note}" }
                                }
                                td {
                                    div { class: "flex flex-wrap gap-2",
                                        for (alias, target, cp) in r.aliases.iter() {
                                            IconTile { key: "alias-{alias}", name: *alias, cp: *cp, draws: Some(*target) }
                                        }
                                        for (name, cp) in r.icons.iter() {
                                            IconTile { key: "{name}", name: *name, cp: *cp }
                                        }
                                    }
                                }
                                td { class: "text-xs text-base-content/70",
                                    code { class: "break-words", "{r.tables}" }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "mt-5 max-w-prose text-sm text-base-content/80",
                // A div, not a p: the info button's dialog is a div, and a
                // div inside a p is invalid markup.
                div {
                    "In GLPI the class"
                    span { class: "mx-1 inline-block align-middle",
                        InfoButton {
                            title: "Class".to_string(),
                            body: "An HTML class: the label in a page\u{2019}s markup that tells the \
                                   browser which icon to draw. GLPI draws one as \
                                   <i class=\"ti ti-server\"></i>, which holds two classes with \
                                   separate jobs. ti switches the element to the Tabler icon \
                                   font; ti-server picks the glyph from it. The aliases \
                                   glpi.nix adds work the same way: .ti-vm is a rule that draws \
                                   the cube glyph.\n\nWhat GLPI stores is only the second \
                                   half. Pick server in Setup and the definition\u{2019}s Icon \
                                   field holds ti-server; GLPI puts the ti in front itself when \
                                   it draws it, and uses ti-box when the field is empty. So in \
                                   GLPI you deal with the name or the stored value - the full \
                                   ti ti-server only matters when writing HTML yourself, such as \
                                   a plugin template."
                                .to_string(),
                            links: vec![
                                InfoLink::new("Asset definitions", "front/asset/assetdefinition.php"),
                                InfoLink::new("Dropdown definitions", "front/dropdown/dropdowndefinition.php"),
                            ],
                        }
                    }
                    "is the name with "
                    code { "ti ti-" }
                    " in front: "
                    code { "ti ti-server" }
                    ". GLPI\u{2019}s picker matches what you type against the name only, \
                     never Tabler\u{2019}s tags - the filter below works the same way, so \
                     a name that finds nothing here finds nothing there either."
                }
            }
        }
        AllIcons {}
    }
}

/// One icon: the glyph, its name, and the full GLPI class on hover. With
/// `draws`, an alias glpi.nix defines: dashed, and naming the Tabler icon it
/// borrows its glyph from.
#[component]
fn IconTile(
    name: &'static str,
    cp: u32,
    #[props(default = None)] draws: Option<&'static str>,
) -> Element {
    let title = match draws {
        Some(t) => format!("ti ti-{name} - alias added by glpi.nix, draws ti-{t}"),
        None => format!("ti ti-{name}"),
    };
    rsx! {
        div {
            class: if draws.is_some() {
                "flex w-28 flex-col items-center gap-1 rounded-box border border-dashed border-primary p-2"
            } else {
                "flex w-28 flex-col items-center gap-1 rounded-box border border-base-300 p-2"
            },
            title: "{title}",
            span {
                aria_hidden: "true",
                style: "font-family: '{FAMILY}'; font-size: 1.75rem; line-height: 1;",
                {char::from_u32(cp).map(String::from).unwrap_or_default()}
            }
            code { class: "text-xs break-all text-center", "{name}" }
            if let Some(t) = draws {
                span { class: "text-[10px] text-base-content/60", "alias \u{b7} {t}" }
            }
        }
    }
}

/// Every icon GLPI's picker offers, under the categories it uses.
///
/// Collapsed by default and rendered only when opened: 4,964 tiles at once
/// is a DOM nobody needs to pay for to read a list of 43 headings. Typing in
/// the filter opens every category that has a match and shows only those.
#[component]
fn AllIcons() -> Element {
    let mut query = use_signal(String::new);
    let mut open = use_signal(HashSet::<&'static str>::new);
    let total: usize = CATEGORIES.iter().map(|(_, icons)| icons.len()).sum();

    let q = query().trim().to_lowercase();
    let shown: Vec<(&'static str, Vec<(&'static str, u32)>)> = CATEGORIES
        .iter()
        .map(|(cat, icons)| {
            let hits = icons
                .iter()
                .filter(|(n, _)| q.is_empty() || n.contains(q.as_str()))
                .copied()
                .collect::<Vec<_>>();
            (*cat, hits)
        })
        .filter(|(_, hits)| !hits.is_empty())
        .collect();
    let matched: usize = shown.iter().map(|(_, h)| h.len()).sum();

    rsx! {
        div { class: "mt-5",
            Panel {
                title: "All icons by Tabler category".to_string(),
                subtitle: format!("{total} icons in {} categories - the grouping GLPI\u{2019}s picker shows", CATEGORIES.len()),
                info: "Every icon GLPI 12.0.1\u{2019}s icon picker offers, under the same \
                      categories and in the same order, generated from GLPI\u{2019}s own \
                      definitions file. These categories are Tabler\u{2019}s and sort by \
                      appearance, not meaning - the relation table above is the CMDB view of \
                      the few that matter.\n\nAn icon with no category is listed under \
                      Other, as GLPI does. Sytem is Tabler\u{2019}s own misspelling, kept so \
                      this list and GLPI\u{2019}s picker group identically."
                    .to_string(),
                input {
                    class: "input input-bordered input-sm mb-4 w-full max-w-md",
                    r#type: "search",
                    placeholder: "Filter by name, e.g. server",
                    value: "{query}",
                    oninput: move |e| query.set(e.value()),
                }
                if !q.is_empty() {
                    p { class: "mb-3 text-sm text-base-content/70",
                        "{matched} of {total} icons match, in {shown.len()} categories."
                    }
                }
                for (cat, hits) in shown.into_iter() {
                    div { key: "{cat}", class: "border-t border-base-300 py-2",
                        button {
                            class: "flex w-full items-center justify-between text-left text-sm font-semibold",
                            onclick: move |_| {
                                let mut set = open.write();
                                if !set.remove(cat) {
                                    set.insert(cat);
                                }
                            },
                            span { "{cat}" }
                            span { class: "font-normal tabular-nums text-base-content/60",
                                "{hits.len()}"
                                if q.is_empty() {
                                    if open().contains(cat) { " \u{25be}" } else { " \u{25b8}" }
                                }
                            }
                        }
                        if !q.is_empty() || open().contains(cat) {
                            div { class: "mt-2 flex flex-wrap gap-2",
                                for (name, cp) in hits.iter() {
                                    IconTile { key: "{name}", name: *name, cp: *cp }
                                }
                            }
                        }
                    }
                }
                if !q.is_empty() && matched == 0 {
                    p { class: "text-sm text-base-content/70",
                        "No icon name contains \u{201c}{q}\u{201d}. GLPI\u{2019}s picker would find none either."
                    }
                }
            }
        }
    }
}
