//! Router, layout, and the chrome every page shares.
//!
//! Shaped after RERAG's frontend/fro/src/app.rs: one Route enum, a single
//! #[layout] wrapping the real pages, and a catch-all after #[end_layout] so
//! an unknown path renders a 404 instead of a blank screen.
//!
//! The backend serves this bundle with a ServeDir that falls back to
//! index.html, so a client-side route survives a page reload or a pasted
//! link - without that fallback every path but / would 404 from the server
//! before the router ever ran.
use crate::components::{GlobalErrorBar, Header, LoginScreen, Sidebar, SidebarOpen};
use crate::pages::{
    About, Admin, AdminAuthorizations, AdminEntities, AdminLdap, AdminProfiles, Agents, Db, Home,
    Inv, InvGeneral, InvHardware, InvIcons, InvNetwork, InvRefused, InvSoftware, Logs, Netw,
    NetwProxy, PageNotFound, Perf, PerfHistory, PerfNginx, PerfPhp, Php, Reports, Rights, Rules,
    Screens, Sec, Setup, Status, TemplateForm, TemplateMessage, TemplateRow, TemplateValues,
    Triggers,
};
use dioxus::prelude::*;
use dioxus_router::{use_route, Outlet, Routable, Router};

#[derive(Routable, Clone, PartialEq)]
#[rustfmt::skip]
pub enum Route {
    #[layout(Layout)]
        // The front door: a map of the thirteen pages plus the logout
        // settings. `/` was the Agents table until the app grew twelve more
        // pages and the landing page stopped being a reasonable place to
        // land; Agents is still the first entry in the navigation.
        #[route("/")]
        Home {},
        // Before Agents in the header: settings-shaped pages, as tiles.
        #[route("/setup")]
        Setup {},
        #[route("/agents")]
        Agents {},
        // Was its own page; merged into /inv/hardware. Kept as a redirect
        // so bookmarks and pasted links still land somewhere.
        #[redirect("/computers", || Route::InvHardware {})]
        #[route("/status")]
        Status {},
        // After Status, matching the header.
        #[route("/admin")]
        Admin {},
        // The Admin page's links, under it like Rules.
        #[route("/admin/entities")]
        AdminEntities {},
        #[route("/admin/profiles")]
        AdminProfiles {},
        #[route("/admin/ldap")]
        AdminLdap {},
        #[route("/admin/authorizations")]
        AdminAuthorizations {},
        // Tab and sub-tab in the URL, same reasoning as /db: the sidebar can
        // only link to a view the URL names, and the How-to tab's two halves
        // are worth linking to - a panel on one sends the reader to the other.
        #[route("/screens?:tab&:sub")]
        Screens { tab: String, sub: String },
        // The four things GLPI calls a template, one page each. Flat routes
        // and no top-nav entry: they are reached from the Screens page, which
        // is where the question arises. Same shape as the /inv children.
        #[route("/templates/row")]
        TemplateRow {},
        #[route("/templates/values")]
        TemplateValues {},
        #[route("/templates/form")]
        TemplateForm {},
        #[route("/templates/message")]
        TemplateMessage {},
        // The inventory section: a landing page and five views under it.
        // Flat routes rather than nested - the navigation is the sidebar,
        // built from nav.rs, so there is nothing a nested layout would
        // factor out. General is first, matching GLPI's own asset tabs.
        #[route("/inv")]
        Inv {},
        #[route("/inv/general")]
        InvGeneral {},
        #[route("/inv/hardware")]
        InvHardware {},
        #[route("/inv/software")]
        InvSoftware {},
        #[route("/inv/network")]
        InvNetwork {},
        #[route("/inv/refused")]
        InvRefused {},
        // Not in the sidebar: reached only from the "icons" link on the
        // Dropdowns tile in /inv/general, which is where its question comes up.
        #[route("/inv/icons")]
        InvIcons {},
        #[route("/rights?:tab")]
        Rights { tab: String },
        // Under Admin, reached from its Rules tile. Was DB's rules tab,
        // then a header page of its own.
        #[route("/admin/rules")]
        Rules {},
        // Under Admin beside Rules: the Trigger maker (swcat plugin triggers).
        #[route("/admin/triggers")]
        Triggers {},
        // Two arguments: the page strip and the one strip inside it. The
        // sub-strips on Maria and api-read are in different tabs, so they
        // never both apply and can share `sub`. The third level - Rsql's own
        // strip inside api-read - stays page state; it is a detail of one
        // sub-tab rather than a place you would link someone to.
        #[route("/db?:tab&:sub")]
        Db { tab: String, sub: String },
        // Between DB and Netw, matching the header.
        #[route("/php")]
        Php {},
        #[route("/netw")]
        Netw {},
        // A sibling route rather than a tab, the same shape the /perf and
        // /inv children have: it is one subject read on its own, and the
        // whole point of the page is that someone can be sent to it.
        #[route("/netw/proxy")]
        NetwProxy {},
        #[route("/sec")]
        Sec {},
        // The tab is in the URL as a query argument, so a particular log is
        // linkable and survives a reload. Query rather than a path segment:
        // the strip is built from whatever files exist, so a path would turn
        // a missing file into a 404 instead of a fallback to the first tab.
        // GLPI's own speed, not this dashboard's. No arguments: there is
        // one reading and it is taken when the page is opened.
        #[route("/perf")]
        Perf {},
        // The history's own page. A sibling route rather than a tab on
        // /perf, for the same reason the inv views are: /perf is a reading
        // taken when it opens and this is a record of readings already
        // taken, so they answer different questions and one of them is
        // worth linking someone to on its own.
        // The window rides in the URL rather than in local state: a reading
        // someone wants to show someone else is the reason this page exists
        // apart from /perf at all, and "the week, not the day" is part of
        // what they would be pointing at.
        #[route("/perf/history?:window")]
        PerfHistory { window: String },
        // PHP's own history, beside MariaDB's. Two routes rather than one
        // with a subject parameter: they are fed by different samplers with
        // different failure modes - one survives this process being down
        // and the other does not - and a page that quietly swapped between
        // them would hide which.
        #[route("/perf/php?:window")]
        PerfPhp { window: String },
        // No window parameter: nothing here is sampled over time. Two
        // timings taken on open and a config file read, which is all nginx
        // will say without a stub_status location somebody has to add.
        #[route("/perf/nginx")]
        PerfNginx {},
        // After Perf and before Logs, matching the header. No arguments: the
        // page is a list of saved definitions, and which one you are editing
        // is state inside it rather than somewhere to send someone - until
        // the builder exists there is nothing to carry anyway.
        #[route("/reports")]
        Reports {},
        #[route("/logs?:log")]
        Logs { log: String },
        #[route("/about")]
        About {},
    #[end_layout]
    #[route("/:..segments")]
    PageNotFound { segments: Vec<String> },
}

impl Route {
    /// The browser tab's text for this page.
    ///
    /// An exhaustive match on purpose: a new route does not compile until it
    /// is given a title here, which is the only way "every page has one" stays
    /// true without anyone remembering to check. The names follow whatever the
    /// nav calls the page rather than its heading, so the tab and the thing
    /// clicked to reach it agree.
    pub fn title(&self) -> &'static str {
        match self {
            Route::Home {} => "Home",
            Route::Setup {} => "Setup",
            Route::Agents {} => "Agents",
            Route::Status {} => "Status",
            Route::Admin {} => "Admin",
            Route::AdminEntities {} => "Entities",
            Route::AdminProfiles {} => "Profiles",
            Route::AdminLdap {} => "LDAP",
            Route::AdminAuthorizations {} => "Relation Entity-Profile",
            Route::Screens { .. } => "Screens",
            Route::TemplateRow {} => "Flagged row",
            Route::TemplateValues {} => "Template values",
            Route::TemplateForm {} => "Template form",
            Route::TemplateMessage {} => "Template message",
            Route::Inv {} => "Inv",
            Route::InvGeneral {} => "General",
            Route::InvHardware {} => "Hardware",
            Route::InvSoftware {} => "Software",
            Route::InvNetwork {} => "Network",
            Route::InvRefused {} => "Refused",
            Route::InvIcons {} => "Icons",
            Route::Rights { .. } => "Rights",
            Route::Rules {} => "Rules",
            Route::Triggers {} => "Triggers",
            Route::Db { .. } => "DB",
            Route::Php {} => "PHP",
            Route::Netw {} => "Netw",
            Route::NetwProxy {} => "proxy",
            Route::Sec {} => "Security",
            Route::Perf {} => "Perf",
            Route::PerfHistory { .. } => "History",
            Route::PerfPhp { .. } => "PHP",
            Route::PerfNginx {} => "nginx",
            Route::Reports {} => "Reports",
            Route::Logs { .. } => "Logs",
            Route::About {} => "About",
            Route::PageNotFound { .. } => "Not found",
        }
    }
}

/// Sets the browser tab's title from the current route.
///
/// Rendered in `Layout` and again in the 404, for the same reason the
/// stylesheet is declared in `App`: the catch-all sits outside the layout by
/// design, and a page with no title would silently keep the previous one -
/// the tab would name wherever you had just been.
///
/// Page name first, app name after: a tab strip truncates from the right, so
/// the distinguishing half has to lead.
#[component]
pub fn PageTitle() -> Element {
    let route = use_route::<Route>();

    // web-sys rather than `document::Title { .. }` or Dioxus's own
    // `document().set_title()`. Both of those were tried here and neither
    // changed the tab: the component accepts only two exact rsx template
    // shapes and logs to the console when its children match neither, and
    // set_title defers through queue_effect. This is the same
    // window().document() route theme.rs already takes, set synchronously
    // during render, with no abstraction left to fail silently.
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        doc.set_title(&format!("{} \u{b7} GLPI inventory", route.title()));
    }

    rsx! {}
}

/// Who is signed in, shared by App, the login screen and the header's
/// sign-out link. `None` until the backend has been asked once.
#[derive(Clone, Copy)]
pub struct SignedIn(pub Signal<Option<crate::api::Me>>);

#[component]
pub fn App() -> Element {
    // Re-apply a stored theme choice once, before the first paint. Nothing
    // runs when none is stored: dark is the stylesheet's default, so the
    // absence of a data-theme attribute is already correct.
    use_hook(crate::theme::restore);

    // Fetched once here so every info panel can link into GLPI.
    crate::glpi_link::provide();

    // Who is signed in to this app (backend/src/auth.rs). None until the
    // first answer. Re-checked every minute, so a session that expires or a
    // backend restart (sessions are in memory) brings the login screen back
    // instead of leaving every page failing with 401.
    //
    // A failed check (backend down) is NOT treated as signed out: the app
    // renders, and the global error bar says the backend is unreachable,
    // which is the true and more useful message.
    let mut me = use_context_provider(|| SignedIn(Signal::new(None::<crate::api::Me>))).0;
    use_future(move || async move {
        loop {
            match crate::api::fetch_me().await {
                Ok(m) => me.set(Some(m)),
                Err(_) if me().is_none() => me.set(Some(crate::api::Me {
                    required: false,
                    username: None,
                })),
                Err(_) => {}
            }
            gloo_timers::future::TimeoutFuture::new(60_000).await;
        }
    });

    rsx! {
        // Declared here rather than in Layout so the 404 - which sits outside
        // the layout by design - is styled like everything else.
        //
        // output.css is GENERATED from index.css plus the class names found in
        // these .rs files; `just css-build` regenerates it and the frontend
        // recipes depend on that. Editing it directly is overwritten silently.
        document::Stylesheet { href: asset!("/assets/styling/output.css") }
        match me() {
            None => rsx! {},
            Some(m) if m.signed_out() => rsx! { LoginScreen {} },
            Some(_) => rsx! { Router::<Route> {} },
        }
    }
}

#[component]
fn Layout() -> Element {
    // Provided here so the header's toggle and the sidebar itself share one
    // piece of state, restored from the last visit.
    use_context_provider(|| SidebarOpen(Signal::new(crate::components::sidebar::remembered())));

    rsx! {
        PageTitle {}
        // A full-bleed application surface, not a centred document. The
        // frame owns the background so every page - including the 404 - sits
        // on the same colour, and min-h-screen keeps it covering the viewport
        // when a page is short.
        div { class: "flex min-h-screen flex-col bg-base-200 text-base-content",
            GlobalErrorBar {}
            Header {}
            // Sidebar and page side by side, under the sticky header. The
            // sidebar is a sibling of the content rather than an overlay, so
            // opening it reflows the page instead of covering it - on a
            // 1080-tall screen the vertical room matters more than the width
            // this costs.
            div { class: "flex flex-1 items-start",
                Sidebar {}
                main { class: "min-w-0 flex-1 px-4 py-4", Outlet::<Route> {} }
            }
        }
    }
}
