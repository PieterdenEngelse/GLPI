//! Admin: a page of tiles, one per area of GLPI administration. Same tile
//! shape as Setup. The Rules tile links to the Rules page, which lives
//! under this one.
//!
//! On top, a `logout` link that opens the logout settings (LogoutTile) in a
//! window. They were a tile on the home page; here they are one click away
//! instead of always on screen.
//!
//! Beside it, Entities, Profiles and Relation Entity-Profile: pages of this
//! app under /admin, each with an info button. They are links inside
//! glpi-inv, not into GLPI; the info windows keep their "In GLPI" links.
use crate::app::Route;
use crate::components::{InfoButton, InfoLink, InfoSection, LogoutTile};
use dioxus::prelude::*;
use dioxus_router::Link;

#[component]
pub fn Admin() -> Element {
    let mut logout_open = use_signal(|| false);

    rsx! {
        div { class: "flex flex-col gap-4",
            div { class: "flex flex-wrap items-center gap-x-4 gap-y-1 text-sm",
                button { class: "link link-primary", onclick: move |_| logout_open.set(true), "logout" }
                Link { class: "link link-primary", to: Route::AdminEntities {}, "Entities" }
                EntitiesInfo {}
                Link { class: "link link-primary", to: Route::AdminProfiles {}, "Profiles" }
                ProfilesInfo {}
                Link { class: "link link-primary", to: Route::AdminAuthorizations {}, "Relation Entity-Profile" }
                // GLPI 12.0.1: no group-profile table; the only link is
                // glpi_profiles_users (glpi-empty.sql:6080). RuleRight has a
                // Group criterion on glpi_groups (RuleRight.php:234), fed from
                // Group_User for local users at login (Auth.php:528) and by the
                // reapply_rights mass action (User.php:3521). Rows it no longer
                // produces are deleted (User.php "Delete old dynamic profiles").
                InfoButton {
                    title: "Relation Entity-Profile".to_string(),
                    body: "A profile is never tied to an entity on its own. Each authorization \
                           is a user, a profile and an entity, optionally recursive to the \
                           entities below."
                        .to_string(),
                    sections: vec![
                        InfoSection::new(
                            "Table",
                            "glpi_profiles_users: users_id, profiles_id, entities_id, \
                             is_recursive. A user can have several rows.",
                        ),
                        InfoSection::new(
                            "Groups",
                            "A group cannot hold a profile. Instead, add an authorization rule \
                             with Group as criterion and entity, profile and Recursive as \
                             actions. It runs at every login, local or LDAP, and its rows are \
                             marked dynamic: leaving the group removes them. Users > Actions > \
                             Reapply authorization assignment rules applies it without a login.",
                        ),
                    ],
                    links: vec![
                        InfoLink::new("Authorization rules", "front/ruleright.php"),
                    ],
                }
            }

            section { class: "grid gap-3 sm:grid-cols-2 lg:grid-cols-3",
                div { class: "rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
                    div { class: "text-sm font-semibold", "Users and Groups" }
                }
                div { class: "rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
                    Link { class: "link link-primary text-sm font-semibold", to: Route::Rules {}, "Rules" }
                }
            }
        }

        // Same window as the home page's service links: overlay click or
        // Close shuts it. No Escape handler here - the tile's own info
        // button opens a window inside this one, and an Escape meant for
        // that would bubble up and close both.
        if logout_open() {
            div {
                class: "fixed inset-0 z-[100] flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm",
                onclick: move |_| logout_open.set(false),
                div {
                    class: "flex max-h-[90vh] w-full max-w-5xl flex-col overflow-auto rounded-box border border-base-300 bg-base-100 p-5 shadow-2xl",
                    onclick: move |e: Event<MouseData>| e.stop_propagation(),
                    div { class: "mb-3 flex justify-end",
                        button { class: "btn btn-ghost btn-sm", onclick: move |_| logout_open.set(false), "Close" }
                    }
                    LogoutTile {}
                }
            }
        }
    }
}

/// The pages behind the Admin page's links. Empty until it is decided what
/// each shows.
#[component]
pub fn AdminEntities() -> Element {
    rsx! {
        div { class: "flex flex-col gap-4",
            div { class: "text-sm",
                EntitiesInfo { label: Some("What are entities?".to_string()) }
            }
            p { class: "text-base-content/60", "Nothing here yet." }
        }
    }
}
/// What entities are. One text, shown twice: as the icon beside the Admin
/// page's Entities link, and as a named link on the Entities page itself.
#[component]
fn EntitiesInfo(#[props(default = None)] label: Option<String>) -> Element {
    rsx! {
        // GLPI 12.0.1: the tree is glpi_entities.entities_id;
        // inheritance is Entity::CONFIG_PARENT (-2, Entity.php:78);
        // per-entity profiles are glpi_profiles_users.is_recursive;
        // placement by inventory is RuleImportEntity, else the inventory
        // conf's entities_id_default (Inventory/MainAsset/MainAsset.php:588). "This
        // install" figures read from the live DB on 2026-12-05.
        InfoButton {
            label,
            title: "Entities".to_string(),
            body: "GLPI's way of splitting one install into separate parts, such as \
                   companies, sites or departments. They form a tree under Root entity."
                .to_string(),
            sections: vec![
                InfoSection::new(
                    "Examples",
                    "A service provider: Root entity > Customer A, Customer B. Each \
                     customer sees only its own machines and tickets; the provider's \
                     technicians, with a recursive profile on Root, see all of them.\n\n\
                     A company with sites: Root entity > Netherlands > Amsterdam, \
                     Utrecht. A shared printer pool sits in Netherlands, marked \
                     recursive, so both sites can use it.\n\n\
                     Departments: Root entity > IT, HR, Finance, each with its own \
                     helpdesk settings and notification addresses.",
                ),
                InfoSection::new(
                    "Items",
                    "Every computer, ticket and other item sits in exactly one entity. \
                     An item marked recursive is also seen in the entities below it.",
                ),
                InfoSection::new(
                    "Access",
                    "A user gets a profile per entity, optionally recursive, and sees \
                     only those entities. This app sees only what its own GLPI account \
                     does.",
                ),
                InfoSection::new(
                    "Settings",
                    "Each entity has its own settings, such as notifications and \
                     helpdesk options. \"Inheritance of the parent entity\" means the \
                     value comes from the entity above.",
                ),
                InfoSection::new(
                    "Inventory",
                    "Entity import rules decide which entity a machine from an agent \
                     lands in. With none matching, it lands in the inventory \
                     configuration's default entity.",
                ),
                InfoSection::new(
                    "Here",
                    "One entity, Root entity, and no entity import rules.",
                ),
            ],
            links: vec![
                InfoLink::new("Entities", "front/entity.php"),
                InfoLink::new("Entity import rules", "front/ruleimportentity.php"),
            ],
        }
    }
}

#[component]
pub fn AdminProfiles() -> Element {
    rsx! {
        div { class: "flex flex-col gap-4",
            div { class: "text-sm",
                ProfilesInfo { label: Some("What are profiles?".to_string()) }
            }
            p { class: "text-base-content/60", "Nothing here yet." }
        }
    }
}
/// What profiles are. Shown as the icon beside the Admin page's Profiles
/// link and as a named link on the Profiles page, like EntitiesInfo.
#[component]
fn ProfilesInfo(#[props(default = None)] label: Option<String>) -> Element {
    rsx! {
        // GLPI 12.0.1 src/Profile.php: getInterfaces (:3458), the
        // rights a simplified profile keeps ($helpdesk_rights, :75,
        // enforced by cleanProfile, :674), the last-Super-Admin guard
        // (:501). "Here" read from glpi_profiles on 2026-12-05.
        InfoButton {
            label,
            title: "Profiles".to_string(),
            body: "A profile is a set of rights, given to a user per entity. Its \
                   interface decides which GLPI its users see."
                .to_string(),
            sections: vec![
                InfoSection::new(
                    "Standard",
                    "All of GLPI: assets, the full ticket view, administration. What \
                     users can do still depends on the rights ticked. For anyone who \
                     works in GLPI: technicians, supervisors, admins, auditors.",
                ),
                InfoSection::new(
                    "Simplified",
                    "A small portal: create and follow their own tickets, approvals, \
                     knowledge base, reservations, their own password. Only about \
                     twenty helpdesk rights exist for it; the rest are hidden. For \
                     people who only report problems.",
                ),
                InfoSection::new(
                    "Choosing",
                    "Clone the built-in profile closest to what you need rather than \
                     starting empty. One user can hold profiles of both kinds, per \
                     entity, and switches at the top right. The last Super-Admin \
                     profile can't be made Simplified.",
                ),
                InfoSection::new(
                    "Here",
                    "Self-Service is the only Simplified profile and the default one \
                     new users get. All others, including this app's account (inv), \
                     are Standard.",
                ),
            ],
            links: vec![InfoLink::new("Profiles", "front/profile.php")],
        }
    }
}

/// GLPI 12.0.1: a user's tab of these rows is named "Authorizations"
/// (Profile_User.php:1077), and its add form "Add an authorization to a
/// user" (templates/pages/admin/add_profile_authorization.html.twig:48).
/// Elsewhere, e.g. Profile_User::getTypeName, GLPI calls a row "Profile".
#[component]
pub fn AdminAuthorizations() -> Element {
    rsx! {
        p { class: "mb-3 max-w-prose text-sm text-base-content/80",
            "GLPI calls each user + profile + entity row an \u{201c}authorization\u{201d}: \
             a user\u{2019}s Authorizations tab lists them, and adding one is \u{201c}Add an \
             authorization to a user\u{201d}. Groups have no authorizations of their own; a \
             rule can create them per member. That is why this page\u{2019}s address is \
             /admin/authorizations."
        }
        // GLPI 12.0.1: RuleRight's Group criterion is a tree dropdown, so it
        // offers "under" (RuleCriteria.php:619). Entity + Profiles in one rule
        // make the row; Entity alone gets the default profile (User.php
        // applyRightRules). stop_on_first_match is false
        // (RuleRightCollection.php:40). glpi_rules.is_active defaults to 1.
        div { class: "mb-3 text-sm",
            InfoButton {
                label: Some("Groups".to_string()),
                title: "Rights for a group".to_string(),
                body: "An authorization rule gives every member of a group the same \
                       profile on the same entity."
                    .to_string(),
                sections: vec![
                    InfoSection::new(
                        "Steps",
                        "1. Administration > Rules > Authorizations assignment rules > Add.\n\n\
                         2. Criteria: Group, is, the group. \"under\" includes its subgroups.\n\n\
                         3. Actions: Assign Entity, Assign Profiles, Assign Recursive Yes or No.\n\n\
                         4. Users > select the members > Actions > Reapply authorization \
                         assignment rules, or wait for their next login.",
                    ),
                    InfoSection::new(
                        "Notes",
                        "Put Entity and Profiles in the same rule: Entity alone gets the \
                         default profile. Every matching rule applies, so one rule per group \
                         is fine. Leaving the group removes the rights at the next login.",
                    ),
                ],
                links: vec![InfoLink::new("Authorization rules", "front/ruleright.php")],
            }
        }
        p { class: "text-base-content/60", "Nothing here yet." }
    }
}
