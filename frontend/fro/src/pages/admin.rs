//! Admin: a page of tiles, one per area of GLPI administration. Same tile
//! shape as Setup. The Rules tile links to the Rules page, which lives
//! under this one.
//!
//! On top, a `logout` link that opens the logout settings (LogoutTile) in a
//! window. They were a tile on the home page; here they are one click away
//! instead of always on screen.
use crate::app::Route;
use crate::components::LogoutTile;
use dioxus::prelude::*;
use dioxus_router::Link;

#[component]
pub fn Admin() -> Element {
    let mut logout_open = use_signal(|| false);

    rsx! {
        div { class: "flex flex-col gap-4",
            div { class: "text-sm",
                button { class: "link link-primary", onclick: move |_| logout_open.set(true), "logout" }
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
