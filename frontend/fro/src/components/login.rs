//! The sign-in screen, shown instead of the whole app while the backend's
//! `/api/me` answers 401. Not a Route: nothing else may render until the
//! user is in, and a route would leave the header and sidebar reachable.
use crate::api;
use crate::app::SignedIn;
use dioxus::prelude::*;

#[component]
pub fn LoginScreen() -> Element {
    let SignedIn(mut me) = use_context::<SignedIn>();
    let mut username = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);

    let submit = move |e: FormEvent| {
        e.prevent_default();
        if busy() {
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            match api::login(username().trim(), &password()).await {
                Ok(name) => {
                    password.set(String::new());
                    me.set(Some(api::Me {
                        required: true,
                        username: Some(name),
                    }));
                }
                Err(msg) => {
                    password.set(String::new());
                    error.set(Some(msg));
                }
            }
            busy.set(false);
        });
    };

    rsx! {
        div { class: "flex min-h-screen items-center justify-center bg-base-200 px-4 text-base-content",
            form {
                class: "card w-full max-w-sm bg-base-100 shadow",
                onsubmit: submit,
                div { class: "card-body gap-3",
                    h1 { class: "card-title", "GLPI inventory" }
                    p { class: "text-sm text-base-content/70",
                        "Sign in with your company directory (LDAP) name and password."
                    }
                    label { class: "form-control",
                        span { class: "label-text mb-1", "Name" }
                        input {
                            class: "input input-bordered w-full",
                            name: "username",
                            autocomplete: "username",
                            autofocus: true,
                            value: "{username}",
                            oninput: move |e| username.set(e.value()),
                        }
                    }
                    label { class: "form-control",
                        span { class: "label-text mb-1", "Password" }
                        input {
                            class: "input input-bordered w-full",
                            r#type: "password",
                            name: "password",
                            autocomplete: "current-password",
                            value: "{password}",
                            oninput: move |e| password.set(e.value()),
                        }
                    }
                    if let Some(msg) = error() {
                        div { class: "alert alert-error text-sm", "{msg}" }
                    }
                    button {
                        class: "btn btn-primary",
                        r#type: "submit",
                        disabled: busy() || username().trim().is_empty() || password().is_empty(),
                        if busy() { "Signing in\u{2026}" } else { "Sign in" }
                    }
                }
            }
        }
    }
}

/// "Signed in as NAME" and a sign-out link, at the foot of the sidebar.
/// Renders nothing when the backend has no login configured.
#[component]
pub fn SignOut() -> Element {
    let SignedIn(mut me) = use_context::<SignedIn>();
    let Some(name) = me().and_then(|m| m.username) else {
        return rsx! {};
    };
    rsx! {
        div { class: "mt-4 border-t border-base-300 px-3 pt-3 text-xs text-base-content/70",
            "Signed in as {name}"
            button {
                class: "link link-primary mt-1 block",
                onclick: move |_| {
                    spawn(async move {
                        api::logout().await;
                        me.set(Some(api::Me { required: true, username: None }));
                    });
                },
                "Sign out"
            }
        }
    }
}
