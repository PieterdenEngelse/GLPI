//! PHP: GLPI's PHP side.
use crate::api::{self, FpmPool, IniResponse, IniSetting};
use crate::components::FetchError;
use dioxus::prelude::*;

// Generated from GLPI 12.0.1's src/ by grep, not maintained by hand:
//   OWN:  files with `function rawSearchOptions(` - a type's own fields
//   ONLY: files with `function rawSearchOptionsToAdd(` or
//         `getSearchOptionsToAdd(` and no rawSearchOptions() of their own -
//         they only add fields to other types.
// A later GLPI release changes both lists; regenerate rather than edit.
const OWN: &[&str] = &[
    "src/Agent.php",
    "src/APIClient.php",
    "src/Appliance.php",
    "src/AuthLDAP.php",
    "src/AuthMail.php",
    "src/BlacklistedMailContent.php",
    "src/Blacklist.php",
    "src/Budget.php",
    "src/Cable.php",
    "src/CartridgeItem.php",
    "src/Certificate.php",
    "src/Change.php",
    "src/Cluster.php",
    "src/CommonDBRelation.php",
    "src/CommonDBTM.php",
    "src/CommonDCModelDropdown.php",
    "src/CommonDevice.php",
    "src/CommonDropdown.php",
    "src/CommonITILCost.php",
    "src/CommonItilObject_Item.php",
    "src/CommonITILRecurrent.php",
    "src/CommonITILTask.php",
    "src/CommonITILValidation.php",
    "src/CommonTreeDropdown.php",
    "src/Computer.php",
    "src/Config.php",
    "src/ConsumableItem.php",
    "src/Consumable.php",
    "src/Contact.php",
    "src/ContractCost.php",
    "src/Contract_Item.php",
    "src/Contract.php",
    "src/CronTask.php",
    "src/DatabaseInstance.php",
    "src/Database.php",
    "src/Datacenter.php",
    "src/DCRoom.php",
    "src/DefaultFilter.php",
    "src/DeviceBattery.php",
    "src/DeviceCamera.php",
    "src/DeviceCase.php",
    "src/DeviceControl.php",
    "src/DeviceDrive.php",
    "src/DeviceFirmware.php",
    "src/DeviceGeneric.php",
    "src/DeviceGraphicCard.php",
    "src/DeviceHardDrive.php",
    "src/DeviceMemory.php",
    "src/DeviceMotherboard.php",
    "src/DeviceNetworkCard.php",
    "src/DevicePci.php",
    "src/DevicePowerSupply.php",
    "src/DeviceProcessor.php",
    "src/DeviceSensor.php",
    "src/DeviceSimcard.php",
    "src/DeviceSoundCard.php",
    "src/DisplayPreference.php",
    "src/Document.php",
    "src/DocumentType.php",
    "src/Domain_Item.php",
    "src/Domain.php",
    "src/DomainRecord.php",
    "src/Enclosure.php",
    "src/Entity.php",
    "src/Fieldblacklist.php",
    "src/FieldUnicity.php",
    "src/FQDN.php",
    "src/Glpi/Asset/AssetModel.php",
    "src/Glpi/Asset/Asset.php",
    "src/Glpi/Asset/AssetType.php",
    "src/Glpi/CustomObject/AbstractDefinition.php",
    "src/Glpi/Dropdown/Dropdown.php",
    "src/Glpi/Event.php",
    "src/Glpi/Features/PlanningEvent.php",
    "src/Glpi/Form/AnswersSet.php",
    "src/Glpi/Form/Category.php",
    "src/Glpi/Form/Form.php",
    "src/Glpi/Socket.php",
    "src/Group.php",
    "src/Group_User.php",
    "src/Holiday.php",
    "src/Infocom.php",
    "src/IPNetwork.php",
    "src/ItemAntivirus.php",
    "src/Item_Devices.php",
    "src/Item_Disk.php",
    "src/Item_OperatingSystem.php",
    "src/Item_RemoteManagement.php",
    "src/Item_SoftwareLicense.php",
    "src/Item_SoftwareVersion.php",
    "src/ItemVirtualMachine.php",
    "src/ITILCategory.php",
    "src/ITILFollowup.php",
    "src/ITILFollowupTemplate.php",
    "src/ITILSolution.php",
    "src/ITILValidationTemplate.php",
    "src/KnowbaseItem.php",
    "src/LevelAgreementLevel.php",
    "src/LevelAgreement.php",
    "src/LineOperator.php",
    "src/Line.php",
    "src/Link.php",
    "src/Location.php",
    "src/Lockedfield.php",
    "src/MailCollector.php",
    "src/Monitor.php",
    "src/NetworkAlias.php",
    "src/NetworkEquipment.php",
    "src/NetworkName.php",
    "src/NetworkPortEthernet.php",
    "src/NetworkPortFiberchannel.php",
    "src/NetworkPort.php",
    "src/NetworkPortType.php",
    "src/NetworkPortWifi.php",
    "src/NotificationMailingSetting.php",
    "src/Notification.php",
    "src/NotificationTemplate.php",
    "src/NotificationTemplateTranslation.php",
    "src/NotImportedEmail.php",
    "src/OAuthClient.php",
    "src/OlaLevelAction.php",
    "src/OlaLevelCriteria.php",
    "src/PassiveDCEquipment.php",
    "src/PCIVendor.php",
    "src/PDU.php",
    "src/PendingReason.php",
    "src/Peripheral.php",
    "src/Phone.php",
    "src/PlanningExternalEvent.php",
    "src/PlanningExternalEventTemplate.php",
    "src/Plugin.php",
    "src/Plug.php",
    "src/Printer.php",
    "src/Problem.php",
    "src/Profile.php",
    "src/Profile_User.php",
    "src/ProjectCost.php",
    "src/Project.php",
    "src/ProjectState.php",
    "src/ProjectTask.php",
    "src/ProjectTaskTemplate.php",
    "src/QueuedNotification.php",
    "src/QueuedWebhook.php",
    "src/Rack.php",
    "src/RefusedEquipment.php",
    "src/Reminder.php",
    "src/RequestType.php",
    "src/ReservationItem.php",
    "src/RSSFeed.php",
    "src/RuleAction.php",
    "src/RuleCriteria.php",
    "src/Rule.php",
    "src/RuleRightParameter.php",
    "src/SavedSearch.php",
    "src/SlaLevelAction.php",
    "src/SlaLevelCriteria.php",
    "src/SLM.php",
    "src/SNMPCredential.php",
    "src/SoftwareLicense.php",
    "src/Software.php",
    "src/SoftwareVersion.php",
    "src/SolutionTemplate.php",
    "src/SolutionType.php",
    "src/State.php",
    "src/Supplier.php",
    "src/TaskCategory.php",
    "src/TaskTemplate.php",
    "src/Ticket.php",
    "src/Transfer.php",
    "src/Unmanaged.php",
    "src/USBVendor.php",
    "src/User.php",
    "src/ValidationStep.php",
    "src/Vlan.php",
    "src/Webhook.php",
    "src/WifiNetwork.php",
];
const ONLY: &[&str] = &[
    "src/BarcodeManager.php",
    "src/CommonITILSatisfaction.php",
    "src/Glpi/Asset/Asset_PeripheralAsset.php",
    "src/ManualLink.php",
    "src/Notepad.php",
    "src/ObjectLock.php",
    "src/Printer_CartridgeInfo.php",
];

// The categories tile. Counted in GLPI 12.0.1 by find/grep, vendor/ and lib/
// left out. "Parent" is the DIRECT parent in the `class X extends Y` line:
// Computer counts under its own parent, not under CommonDBTM further up.
const BY_DIR: &[(&str, u32, &str)] = &[
    (
        "src/",
        1743,
        "the classes; everything else calls into these",
    ),
    (
        "install/",
        330,
        "install/migrations/, one migration per version step",
    ),
    (
        "front/",
        325,
        "page entry points, such as computer.php and config.form.php",
    ),
    ("ajax/", 119, "endpoints that pages call in the background"),
    (
        "dependency_injection/, routes/",
        8,
        "how the app is wired together",
    ),
    ("plugins/", 4, "installed plugins"),
    ("inc/", 2, "leftover bootstrap files"),
    (
        "public/index.php",
        1,
        "the front controller every request goes through",
    ),
];
const BY_KIND: &[(&str, u32)] = &[
    ("classes extending another class", 1197),
    ("classes extending nothing", 380),
    ("interfaces", 83),
    ("traits", 41),
    ("enums", 36),
];
const BY_PARENT: &[(&str, u32, &str)] = &[
    (
        "AbstractController",
        113,
        "HTTP controllers: the newer routes, including API v2",
    ),
    ("CommonDBTM", 92, "item types: a table with its own screens"),
    ("Rule…", 75, "rules and dictionaries"),
    ("CommonDropdown", 71, "dropdowns: types, models, states"),
    (
        "CommonDBRelation",
        68,
        "links between two items, such as Group_Ticket",
    ),
    ("CommonDBChild", 67, "child records owned by one item"),
    ("AbstractCommand", 46, "command-line commands"),
    ("AbstractCapacity", 28, "custom-asset capacities"),
    ("NotificationTarget", 21, "notifications"),
    (
        "CommonGLPI",
        21,
        "screens with no table, such as Stat and Report",
    ),
    ("CommonDevice", 18, "hardware component definitions"),
    ("Item_Devices", 18, "hardware components linked to an asset"),
    ("CommonDeviceModel", 17, "hardware component models"),
    (
        "InventoryAsset",
        17,
        "inventory import, one per report section",
    ),
    ("CommonTreeDropdown", 15, "dropdowns with a hierarchy"),
    (
        "anything else",
        570,
        "helpers, exceptions, and smaller families",
    ),
];

/// The five access levels, most changeable first: PHP's bitmask, name, and
/// where a setting at that level can be changed.
const INI_GROUPS: &[(u8, &str, &str)] = &[
    (
        7,
        "PHP_INI_ALL",
        "Anywhere: php.ini, the PHP-FPM pool, .user.ini, or ini_set() while a script runs.",
    ),
    (1, "PHP_INI_USER", "Only ini_set() while a script runs."),
    (
        2,
        "PHP_INI_PERDIR",
        "php.ini, the PHP-FPM pool, or a directory's .user.ini. Not ini_set().",
    ),
    (
        6,
        "PHP_INI_PERDIR + PHP_INI_SYSTEM",
        "php.ini, the PHP-FPM pool, or a directory's .user.ini. Not ini_set().",
    ),
    (
        4,
        "PHP_INI_SYSTEM",
        "Only php.ini or the PHP-FPM pool, and a PHP-FPM restart to take effect.",
    ),
];

#[component]
pub fn Php() -> Element {
    rsx! {
        // Jump links, the same plain #anchors the Database and Security
        // pages use.
        div { class: "mb-4 text-sm",
            a { class: "link link-primary", href: "#php-categories", "PHP files by category" }
            " \u{b7} "
            a { class: "link link-primary", href: "#php-search-options", "Files that define search options" }
            " \u{b7} "
            a { class: "link link-primary", href: "#php-pools", "Pools" }
            " \u{b7} "
            a { class: "link link-primary", href: "#php-ini", "php.ini settings" }
        }
        section {
            id: "php-categories",
            class: "scroll-mt-16 mb-4 rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
            div { class: "text-sm font-semibold", "PHP files by category" }
            HashScroll { id: "php-categories" }
            p { class: "mt-1 text-xs text-base-content/60",
                "GLPI 12.0.1, without vendor/ and lib/. By directory, then src/ by kind of file and by the class each one extends."
            }
            div { class: "mt-2 grid gap-4 lg:grid-cols-2",
                div {
                    div { class: "text-xs font-medium text-base-content/60", "By directory" }
                    table { class: "table table-sm text-sm",
                        tbody {
                            for (d , n , what) in BY_DIR.iter() {
                                tr { key: "{d}",
                                    td { class: "align-top whitespace-nowrap font-mono text-xs", "{d}" }
                                    td { class: "align-top text-right", "{n}" }
                                    td { class: "align-top text-base-content/80", "{what}" }
                                }
                            }
                        }
                    }
                    div { class: "mt-3 text-xs font-medium text-base-content/60", "src/ by kind of file" }
                    table { class: "table table-sm text-sm",
                        tbody {
                            for (k , n) in BY_KIND.iter() {
                                tr { key: "{k}",
                                    td { class: "align-top", "{k}" }
                                    td { class: "align-top text-right", "{n}" }
                                }
                            }
                        }
                    }
                }
                div {
                    div { class: "text-xs font-medium text-base-content/60",
                        "src/ classes by the class they extend directly"
                    }
                    table { class: "table table-sm text-sm",
                        tbody {
                            for (p , n , what) in BY_PARENT.iter() {
                                tr { key: "{p}",
                                    td { class: "align-top whitespace-nowrap font-mono text-xs", "{p}" }
                                    td { class: "align-top text-right", "{n}" }
                                    td { class: "align-top text-base-content/80", "{what}" }
                                }
                            }
                        }
                    }
                }
            }
        }
        section {
            id: "php-search-options",
            class: "scroll-mt-16 mb-4 rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
            div { class: "text-sm font-semibold", "Files that define search options" }
            HashScroll { id: "php-search-options" }
            p { class: "mt-1 text-xs text-base-content/60",
                "GLPI 12.0.1. {OWN.len()} files define rawSearchOptions(), a type's own fields."
            }
            FileList { files: OWN }
            p { class: "mt-3 text-xs text-base-content/60",
                "{ONLY.len()} more only add fields to other types, through rawSearchOptionsToAdd()."
            }
            FileList { files: ONLY }
        }
        section {
            id: "php-pools",
            class: "scroll-mt-16 mb-4 rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
            div { class: "text-sm font-semibold", "Pools" }
            PoolsBody {}
        }
        section {
            id: "php-ini",
            class: "scroll-mt-16 rounded-box border border-base-300 bg-base-100 p-3 shadow-sm",
            div { class: "text-sm font-semibold", "php.ini settings" }
            IniBody {}
        }
    }
}

#[component]
fn FileList(files: &'static [&'static str]) -> Element {
    rsx! {
        ul { class: "mt-2 font-mono text-xs text-base-content/80 sm:columns-2 lg:columns-3 xl:columns-4",
            for f in files.iter() {
                li { key: "{f}", class: "break-inside-avoid", "{f}" }
            }
        }
    }
}

/// What a pool setting does, in a line. Empty for one not listed.
fn explain(key: &str) -> &'static str {
    match key {
        "listen" => "Where nginx sends PHP requests.",
        "listen.owner" | "listen.group" => "Who may connect to that socket: nginx's account.",
        "user" | "group" => "The account the workers run as.",
        "pm" => {
            "How workers are managed. dynamic: kept between the spare limits, up to the maximum."
        }
        "pm.max_children" => "The most requests handled at once. Further requests wait in a queue.",
        "pm.start_servers" => "Workers started with the pool.",
        "pm.min_spare_servers" => "Idle workers kept at least.",
        "pm.max_spare_servers" => "Idle workers kept at most; extra ones are stopped.",
        "catch_workers_output" => "PHP errors go to the journal too, not only to GLPI's own log.",
        "request_terminate_timeout" => "Ends a request after this long and frees its worker.",
        "pm.max_requests" => "Restarts a worker after this many requests.",
        "pm.status_path" => "A status page showing busy and idle workers and the queue.",
        "request_slowlog_timeout" => "Logs a stack trace for any request slower than this.",
        "slowlog" => "The file those slow-request stack traces go to.",
        "pm.max_spawn_rate" => "How many workers dynamic mode may start at once.",
        "pm.process_idle_timeout" => "With pm = ondemand: how long an idle worker lives.",
        _ => "",
    }
}

/// What it means that a watched setting is absent. FPM's defaults: 0 (off)
/// for the timeouts and max_requests, no status page.
fn unset_means(key: &str) -> &'static str {
    match key {
        "request_terminate_timeout" => "A stuck request can hold its worker indefinitely.",
        "pm.max_requests" => {
            "Workers are never recycled, so a slow memory leak grows until FPM restarts."
        }
        "pm.status_path" => "Busy versus idle workers and the queue length cannot be seen.",
        "request_slowlog_timeout" => "Slow requests are not logged.",
        _ => "",
    }
}

#[component]
fn PoolsBody() -> Element {
    let mut pools = use_resource(|| async move { api::fetch_fpm_pools().await });
    // The setting whose modal is open, as (pool, setting).
    let mut open = use_signal(|| Option::<(String, String)>::None);

    rsx! {
        match &*pools.read_unchecked() {
            Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
            None => rsx! { p { class: "mt-1 text-sm text-base-content/60", "Loading…" } },
            Some(Ok(f)) => rsx! {
                HashScroll { id: "php-pools" }
                p { class: "mt-1 text-xs text-base-content/60",
                    "PHP-FPM's pools as the running server was configured, not as glpi.nix says: "
                    "a setting in the repo that is missing here has not been deployed yet. "
                    "Click a blue setting to "
                    if f.writable { "change it" } else { "see how it can be changed" }
                    ". Marked * = changed here, waiting for a nixos-rebuild switch."
                }
                if !f.running {
                    p { class: "mt-2 text-sm text-warning", "No PHP-FPM master process is running." }
                }
                if let Some(e) = &f.config_error {
                    p { class: "mt-2 text-sm text-warning", "Could not read the config: {e}" }
                }
                for p in f.pools.iter() {
                    PoolView {
                        key: "{p.name}",
                        pool: p.clone(),
                        on_open: move |pair| open.set(Some(pair)),
                    }
                }
                if let Some((pool, name)) = open() {
                    if let Some(p) = f.pools.iter().find(|p| p.name == pool) {
                        PoolModal {
                            pool: p.clone(),
                            name,
                            writable: f.writable,
                            configured: f.configured,
                            path: f.path.clone().unwrap_or_default(),
                            on_close: move |_| open.set(None),
                            on_saved: move |_| pools.restart(),
                        }
                    }
                }
                if let Some(path) = &f.config_path {
                    p { class: "mt-3 break-all font-mono text-xs text-base-content/60", "{path}" }
                }
            },
        }
    }
}

#[component]
fn PoolView(pool: FpmPool, on_open: EventHandler<(String, String)>) -> Element {
    let max = pool
        .settings
        .iter()
        .find(|(k, _)| k == "pm.max_children")
        .map(|(_, v)| v.clone());
    let wanted = |k: &str| {
        pool.wanted
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
    };
    // Overrides for settings the pool does not set at all and the Not set
    // list does not name, so a pending one is never invisible.
    let extra: Vec<String> = pool
        .wanted
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !pool.settings.iter().any(|(n, _)| n == k) && !pool.unset.contains(k))
        .collect();
    let unset: Vec<String> = pool.unset.iter().cloned().chain(extra).collect();

    rsx! {
        div { class: "mt-3",
            div { class: "text-sm",
                span { class: "font-mono font-semibold", "{pool.name}" }
                span { class: "text-base-content/70",
                    " \u{b7} {pool.workers} worker processes now, busy and idle together"
                    if let Some(m) = &max { ", at most {m}" }
                }
            }
            table { class: "table table-sm mt-1 text-sm",
                tbody {
                    for (k , v) in pool.settings.iter() {
                        tr { key: "{k}",
                            td { class: "align-top whitespace-nowrap font-mono text-xs",
                                PoolName { pool: pool.name.clone(), name: k.clone(), editable: pool.editable.contains(k), pending: wanted(k).is_some(), on_open }
                            }
                            td { class: "align-top whitespace-nowrap font-mono text-xs",
                                "{v}"
                                if let Some(w) = wanted(k) {
                                    if w != *v { span { class: "text-warning", " \u{2192} {w}" } }
                                }
                            }
                            td { class: "align-top text-base-content/80", "{explain(k)}" }
                        }
                    }
                }
            }
            if !unset.is_empty() {
                div { class: "mt-3 text-xs font-medium text-base-content/60", "Not set" }
                table { class: "table table-sm text-sm",
                    tbody {
                        for k in unset.iter() {
                            tr { key: "{k}",
                                td { class: "align-top whitespace-nowrap font-mono text-xs",
                                    PoolName { pool: pool.name.clone(), name: k.clone(), editable: pool.editable.contains(k), pending: wanted(k).is_some(), on_open }
                                    if let Some(w) = wanted(k) {
                                        span { class: "text-warning", " \u{2192} {w}" }
                                    }
                                }
                                td { class: "align-top text-base-content/80",
                                    "{explain(k)} {unset_means(k)}"
                                }
                            }
                        }
                    }
                }
            }
            if pool.env_count > 0 {
                p { class: "mt-2 text-xs text-base-content/60",
                    "{pool.env_count} environment variables are set for this pool. Their values are "
                    "not shown: they can hold credentials."
                }
            }
        }
    }
}

/// A pool setting's name: a blue link when the Pools tile may change it,
/// plain text otherwise.
#[component]
fn PoolName(
    pool: String,
    name: String,
    editable: bool,
    pending: bool,
    on_open: EventHandler<(String, String)>,
) -> Element {
    let star = if pending { " *" } else { "" };
    rsx! {
        if editable {
            button {
                class: "link link-primary text-left",
                onclick: move |_| on_open.call((pool.clone(), name.clone())),
                "{name}{star}"
            }
        } else {
            span { title: "Not changeable here: it would cut nginx off from PHP.", "{name}" }
        }
    }
}

#[component]
fn PoolModal(
    pool: FpmPool,
    name: String,
    writable: bool,
    configured: bool,
    path: String,
    on_close: EventHandler<()>,
    on_saved: EventHandler<()>,
) -> Element {
    let live = pool
        .settings
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.clone());
    let wanted = pool
        .wanted
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.clone());
    let start = wanted.clone().or(live.clone()).unwrap_or_default();
    let mut draft = use_signal(move || start);
    let mut error = use_signal(|| Option::<String>::None);
    let n1 = name.clone();
    let n2 = name.clone();

    rsx! {
        div {
            class: "fixed inset-0 z-[100] flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm",
            onclick: move |_| on_close.call(()),
            tabindex: "-1",
            onmounted: move |e: Event<MountedData>| async move {
                let _ = e.set_focus(true).await;
            },
            onkeydown: move |e: Event<KeyboardData>| {
                if e.key() == Key::Escape {
                    on_close.call(());
                }
            },
            div {
                class: "max-h-[90vh] w-full max-w-lg overflow-x-hidden overflow-y-auto whitespace-normal rounded-box border border-base-300 bg-base-100 p-5 shadow-2xl sm:max-w-2xl",
                onclick: move |e| e.stop_propagation(),
                div { class: "flex items-start justify-between gap-3",
                    h3 { class: "break-all font-mono text-base font-semibold", "{name}" }
                    button { class: "btn btn-ghost btn-sm", onclick: move |_| on_close.call(()), "Close" }
                }
                p { class: "mt-1 text-xs text-base-content/60",
                    "PHP-FPM pool "
                    span { class: "font-mono", "{pool.name}" }
                }
                p { class: "mt-3 text-sm text-base-content/80", "{explain(&name)}" }
                div { class: "mt-3 text-sm",
                    span { class: "text-base-content/60", "Value now: " }
                    match &live {
                        Some(v) => rsx! { span { class: "font-mono", "{v}" } },
                        None => rsx! { span { class: "text-base-content/50", "not set. {unset_means(&name)}" } },
                    }
                }
                if let Some(w) = &wanted {
                    p { class: "mt-2 text-sm",
                        span { class: "text-base-content/60", "Changed here to: " }
                        span { class: "font-mono", "{w}" }
                        span { class: "text-base-content/60", ". A nixos-rebuild switch applies it." }
                    }
                }

                if writable {
                    if let Some(e) = error() {
                        div { class: "mt-3 rounded border border-error/40 bg-error/10 p-3 text-sm text-error", "{e}" }
                    }
                    div { class: "mt-3 flex flex-wrap items-center gap-2",
                        input {
                            class: "input input-sm input-bordered min-w-0 flex-1 font-mono",
                            value: "{draft}",
                            oninput: move |e| draft.set(e.value()),
                        }
                        button {
                            class: "btn btn-sm btn-primary",
                            onclick: move |_| {
                                let n = n1.clone();
                                async move {
                                    match api::set_fpm_setting(&n, Some(&draft())).await {
                                        Ok(()) => { error.set(None); on_saved.call(()); }
                                        Err(e) => error.set(Some(e)),
                                    }
                                }
                            },
                            "Save"
                        }
                        if wanted.is_some() {
                            button {
                                class: "btn btn-ghost btn-sm",
                                onclick: move |_| {
                                    let n = n2.clone();
                                    async move {
                                        match api::set_fpm_setting(&n, None).await {
                                            Ok(()) => { error.set(None); on_saved.call(()); }
                                            Err(e) => error.set(Some(e)),
                                        }
                                    }
                                },
                                "Undo change"
                            }
                        }
                    }
                    p { class: "mt-2 text-xs text-base-content/60",
                        "Saving writes "
                        span { class: "font-mono", "{path}" }
                        " as an override of glpi.nix. Nothing changes until a nixos-rebuild "
                        "switch, which restarts PHP-FPM. Combinations PHP-FPM would refuse to start "
                        "with are refused here first."
                    }
                } else {
                    p { class: "mt-3 text-xs text-base-content/60",
                        if configured {
                            "Changeable once the app runs with GLPI_INV_FPM_WRITES=1."
                        } else {
                            "Changeable once a tuning file is configured (GLPI_INV_PHP_TUNING) and the "
                            "app runs with GLPI_INV_FPM_WRITES=1."
                        }
                    }
                }

                a {
                    class: "link link-primary mt-4 inline-block text-xs",
                    href: "https://www.php.net/manual/en/install.fpm.configuration.php",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    "PHP manual: PHP-FPM pool settings ↗"
                }
            }
        }
    }
}

/// What the Owner of a setting means for whoever opens it.
fn owner_note(owner: &str) -> &'static str {
    match owner {
        "pool" => "Not set by glpi.nix, so this app's tuning file can set it.",
        "package" => {
            "Set in glpi.nix (php.buildEnv extraConfig), which PHP loads last and which \
                      wins over this app's file. Change it there."
        }
        "logout" => {
            "One of the Logout tile's session settings: change it there, under its own \
                     permission."
        }
        "user-only" => "Only a running script can set this (ini_set). php.ini cannot.",
        _ => "",
    }
}

#[component]
fn IniBody() -> Element {
    let mut ini = use_resource(|| async move { api::fetch_php_ini().await });
    let mut open = use_signal(|| Option::<String>::None);

    rsx! {
        match &*ini.read_unchecked() {
            Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
            None => rsx! { p { class: "mt-1 text-sm text-base-content/60", "Loading…" } },
            Some(Ok(r)) => match &r.report {
                None => rsx! {
                    p { class: "mt-2 text-sm text-warning",
                        "Could not read PHP's settings: {r.error.clone().unwrap_or_default()}"
                    }
                },
                Some(rep) => rsx! {
                    HashScroll { id: "php-ini" }
                    p { class: "mt-1 text-xs text-base-content/60",
                        "Read live from GLPI's PHP {rep.php_version.clone().unwrap_or_default()}: "
                        "{rep.settings.len()} settings, grouped by where each one can be changed. "
                        "Click a name to see its value"
                        if r.writable { " and change it" }
                        ". Blue = this app can change it; grey = set elsewhere, the modal says where. "
                        "Marked * = changed here, waiting for a nixos-rebuild switch."
                    }
                    for (bits , level , where_) in INI_GROUPS.iter() {
                        {
                            let names: Vec<&IniSetting> =
                                rep.settings.iter().filter(|s| s.access == *bits).collect();
                            rsx! {
                                div { key: "{level}", class: "mt-3",
                                    div { class: "text-sm",
                                        span { class: "font-mono font-semibold", "{level}" }
                                        span { class: "text-base-content/70", " \u{b7} {names.len()}" }
                                    }
                                    p { class: "text-xs text-base-content/60", "{where_}" }
                                    ul { class: "mt-2 font-mono text-xs sm:columns-2 lg:columns-3 xl:columns-4",
                                        for s in names {
                                            li { key: "{s.name}", class: "break-inside-avoid",
                                                button {
                                                    // Visibly a link, so it reads as clickable: blue where this
                                                    // app can change it, plain underlined where the modal
                                                    // only explains who can.
                                                    class: if s.owner == "pool" {
                                                        "link link-primary text-left"
                                                    } else {
                                                        "link text-left text-base-content/60"
                                                    },
                                                    onclick: {
                                                        let n = s.name.clone();
                                                        move |_| open.set(Some(n.clone()))
                                                    },
                                                    "{s.name}"
                                                    if s.wanted.is_some() { " *" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(name) = open() {
                        if let Some(s) = rep.settings.iter().find(|s| s.name == name) {
                            IniModal {
                                setting: s.clone(),
                                resp: r.clone(),
                                on_close: move |_| open.set(None),
                                on_saved: move |_| ini.restart(),
                            }
                        }
                    }
                },
            },
        }
    }
}

#[component]
fn IniModal(
    setting: IniSetting,
    resp: IniResponse,
    on_close: EventHandler<()>,
    on_saved: EventHandler<()>,
) -> Element {
    let s = setting;
    let level = INI_GROUPS
        .iter()
        .find(|g| g.0 == s.access)
        .map(|g| (g.1, g.2))
        .unwrap_or(("", ""));
    let start = s.wanted.clone().unwrap_or_else(|| s.value.clone());
    let mut draft = use_signal(move || start);
    let mut error = use_signal(|| Option::<String>::None);
    let editable = s.owner == "pool" && resp.writable;
    let name = s.name.clone();
    let name2 = s.name.clone();

    rsx! {
        div {
            class: "fixed inset-0 z-[100] flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm",
            onclick: move |_| on_close.call(()),
            tabindex: "-1",
            onmounted: move |e: Event<MountedData>| async move {
                let _ = e.set_focus(true).await;
            },
            onkeydown: move |e: Event<KeyboardData>| {
                if e.key() == Key::Escape {
                    on_close.call(());
                }
            },
            div {
                class: "max-h-[90vh] w-full max-w-lg overflow-x-hidden overflow-y-auto whitespace-normal rounded-box border border-base-300 bg-base-100 p-5 shadow-2xl sm:max-w-2xl",
                onclick: move |e| e.stop_propagation(),
                div { class: "flex items-start justify-between gap-3",
                    h3 { class: "break-all font-mono text-base font-semibold", "{s.name}" }
                    button { class: "btn btn-ghost btn-sm", onclick: move |_| on_close.call(()), "Close" }
                }
                p { class: "mt-1 text-xs text-base-content/60",
                    span { class: "font-mono", "{level.0}" }
                    " \u{b7} {level.1}"
                }

                div { class: "mt-4 text-sm",
                    span { class: "text-base-content/60", "Value now: " }
                    if s.value.is_empty() {
                        span { class: "text-base-content/50", "(empty)" }
                    } else {
                        span { class: "break-all font-mono", "{s.value}" }
                    }
                }
                if s.from_files {
                    p { class: "mt-1 text-xs text-base-content/60",
                        "Read from the ini files rather than from PHP itself: the command-line PHP "
                        "this app reads with forces its own value for this setting, and PHP-FPM does not."
                    }
                }
                if let Some(w) = &s.wanted {
                    p { class: "mt-2 text-sm",
                        span { class: "text-base-content/60", "Changed here to: " }
                        span { class: "break-all font-mono", "{w}" }
                        span { class: "text-base-content/60", ". A nixos-rebuild switch applies it." }
                    }
                }
                p { class: "mt-3 text-sm text-base-content/80", "{owner_note(&s.owner)}" }

                if editable {
                    if let Some(e) = error() {
                        div { class: "mt-3 rounded border border-error/40 bg-error/10 p-3 text-sm text-error", "{e}" }
                    }
                    div { class: "mt-3 flex flex-wrap items-center gap-2",
                        input {
                            class: "input input-sm input-bordered min-w-0 flex-1 font-mono",
                            value: "{draft}",
                            oninput: move |e| draft.set(e.value()),
                        }
                        button {
                            class: "btn btn-sm btn-primary",
                            onclick: move |_| {
                                let n = name.clone();
                                async move {
                                    match api::set_php_ini(&n, Some(&draft())).await {
                                        Ok(()) => { error.set(None); on_saved.call(()); }
                                        Err(e) => error.set(Some(e)),
                                    }
                                }
                            },
                            "Save"
                        }
                        if s.wanted.is_some() {
                            button {
                                class: "btn btn-ghost btn-sm",
                                onclick: move |_| {
                                    let n = name2.clone();
                                    async move {
                                        match api::set_php_ini(&n, None).await {
                                            Ok(()) => { error.set(None); on_saved.call(()); }
                                            Err(e) => error.set(Some(e)),
                                        }
                                    }
                                },
                                "Undo change"
                            }
                        }
                    }
                    p { class: "mt-2 text-xs text-base-content/60",
                        "Saving writes "
                        span { class: "font-mono", "{resp.path.clone().unwrap_or_default()}" }
                        ". Nothing changes in PHP until a nixos-rebuild switch. PHP checks the "
                        "value itself when it restarts and reports a bad one in the journal."
                    }
                } else if s.owner == "pool" {
                    p { class: "mt-3 text-xs text-base-content/60",
                        if resp.configured {
                            "Editable once the app runs with GLPI_INV_PHP_INI_WRITES=1."
                        } else {
                            "Editable once a tuning file is configured (GLPI_INV_PHP_TUNING) and the "
                            "app runs with GLPI_INV_PHP_INI_WRITES=1."
                        }
                    }
                }

                a {
                    class: "link link-primary mt-4 inline-block text-xs",
                    href: "https://www.php.net/manual/en/ini.list.php",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    "PHP manual: list of php.ini directives ↗"
                }
            }
        }
    }
}

/// Scrolls to the section with this id when the URL's #fragment names it.
///
/// The browser makes that jump itself only while loading the document, and
/// the tiles here are drawn later, some only after a fetch. So each section
/// carries one of these where its content appears: it mounts when the
/// section has something to show, and then does the jump the browser could
/// not. Clicking a jump link afterwards is the browser's own job again.
#[component]
fn HashScroll(id: &'static str) -> Element {
    rsx! {
        span {
            class: "hidden",
            onmounted: move |_| {
                // The fragment as first loaded, not as the address bar shows
                // it now: the router has removed it by this point (main.rs).
                if crate::take_load_hash(id) {
                    if let Some(el) = web_sys::window()
                        .and_then(|w| w.document())
                        .and_then(|d| d.get_element_by_id(id))
                    {
                        el.scroll_into_view();
                    }
                }
            },
        }
    }
}
