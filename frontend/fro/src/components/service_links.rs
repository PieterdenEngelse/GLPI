//! status · restart · journal: this app's own systemd unit, from the top of
//! the home page. Each link opens a window with the command's output:
//!
//!   systemctl --user status glpi-inv      # running? since when?
//!   systemctl --user restart glpi-inv     # after editing the env file
//!   journalctl --user -u glpi-inv -f      # live log
//!
//! The journal window follows the log the way `-f` does, by asking the
//! backend for what came after the last line every two seconds while it is
//! open. Restart needs a second click inside its window, and its own backend
//! flag (GLPI_INV_SERVICE_RESTART) - it stops the process serving this page.
use crate::api;
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Status,
    Restart,
    Journal,
}

/// How often the journal window asks for new lines.
const JOURNAL_POLL_MS: u32 = 2_000;
/// Lines kept in the journal window; older ones scroll off.
const JOURNAL_KEEP: usize = 2_000;

#[component]
pub fn ServiceLinks() -> Element {
    let mut open = use_signal(|| None::<Which>);

    rsx! {
        div { class: "flex flex-wrap items-center gap-x-4 gap-y-1 text-sm",
            span { class: "text-base-content/60", "glpi-inv service:" }
            button { class: "link link-primary", onclick: move |_| open.set(Some(Which::Status)), "status" }
            button { class: "link link-primary", onclick: move |_| open.set(Some(Which::Restart)), "restart" }
            button { class: "link link-primary", onclick: move |_| open.set(Some(Which::Journal)), "journal" }
        }

        if let Some(w) = open() {
            div {
                class: "fixed inset-0 z-[100] flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm",
                onclick: move |_| open.set(None),
                tabindex: "-1",
                onmounted: move |e: Event<MountedData>| async move {
                    let _ = e.set_focus(true).await;
                },
                onkeydown: move |e: Event<KeyboardData>| {
                    if e.key() == Key::Escape {
                        open.set(None);
                    }
                },
                div {
                    class: "flex max-h-[90vh] w-full max-w-5xl flex-col rounded-box border border-base-300 bg-base-100 p-5 shadow-2xl",
                    onclick: move |e: Event<MouseData>| e.stop_propagation(),
                    div { class: "mb-3 flex items-start justify-between gap-3",
                        h3 { class: "text-base font-semibold",
                            match w {
                                Which::Status => "glpi-inv: status",
                                Which::Restart => "glpi-inv: restart",
                                Which::Journal => "glpi-inv: journal (live)",
                            }
                        }
                        button { class: "btn btn-ghost btn-sm", onclick: move |_| open.set(None), "Close" }
                    }
                    // Each window is its own component, so closing it drops
                    // its futures - the journal stops polling with it.
                    match w {
                        Which::Status => rsx! { StatusWindow {} },
                        Which::Restart => rsx! { RestartWindow {} },
                        Which::Journal => rsx! { JournalWindow {} },
                    }
                }
            }
        }
    }
}

/// The command as typed, then its output. Scrolls inside itself: this is
/// output, not an explanation, and long output is normal.
#[component]
fn Terminal(command: String, output: String) -> Element {
    rsx! {
        pre { class: "min-h-0 flex-1 overflow-auto rounded bg-base-200 p-3 font-mono text-xs leading-relaxed whitespace-pre",
            span { class: "text-base-content/50", "$ {command}\n" }
            "{output}"
        }
    }
}

#[component]
fn StatusWindow() -> Element {
    let mut status = use_resource(api::fetch_service_status);
    rsx! {
        match &*status.read_unchecked() {
            None => rsx! { p { class: "text-sm text-base-content/60", "Asking systemd\u{2026}" } },
            Some(Err(e)) => rsx! { p { class: "text-sm text-error", "{e}" } },
            Some(Ok(s)) => rsx! {
                if !s.this_process {
                    p { class: "mb-2 text-xs text-warning",
                        "This page is served by a backend that is not glpi-inv.service (a dev run). \
                         The status below is the installed service's."
                    }
                }
                Terminal { command: s.command.clone(), output: s.output.clone() }
            },
        }
        div { class: "mt-3",
            button { class: "btn btn-sm", onclick: move |_| status.restart(), "Refresh" }
        }
    }
}

#[derive(Clone, PartialEq)]
enum RestartState {
    Idle,
    Queued(String),
    Waiting(u32),
    Back(api::ServiceStatus),
    Failed(String),
}

#[component]
fn RestartWindow() -> Element {
    let before = use_resource(api::fetch_service_status);
    let mut state = use_signal(|| RestartState::Idle);

    let start = move |old_pid: u32| {
        spawn(async move {
            match api::restart_service().await {
                Err(e) => state.set(RestartState::Failed(e)),
                Ok(cmd) => {
                    state.set(RestartState::Queued(cmd));
                    // The new process is up once systemd reports a different
                    // main PID. Errors while waiting are expected: for a
                    // moment nothing is listening.
                    for second in 1..=30 {
                        gloo_timers::future::TimeoutFuture::new(1_000).await;
                        state.set(RestartState::Waiting(second));
                        if let Ok(s) = api::fetch_service_status().await {
                            if s.main_pid != 0 && s.main_pid != old_pid {
                                state.set(RestartState::Back(s));
                                return;
                            }
                        }
                    }
                    state.set(RestartState::Failed(
                        "No new process after 30 seconds. Open status or journal to see why."
                            .into(),
                    ));
                }
            }
        });
    };

    rsx! {
        p { class: "mb-3 max-w-prose text-sm text-base-content/80",
            "Runs systemctl --user restart glpi-inv. Use it after editing ~/.config/glpi-inv/env: \
             the service reads that file only when it starts. This page loses its backend for a \
             few seconds and reconnects by itself."
        }
        match &*before.read_unchecked() {
            None => rsx! { p { class: "text-sm text-base-content/60", "Asking systemd\u{2026}" } },
            Some(Err(e)) => rsx! { p { class: "text-sm text-error", "{e}" } },
            Some(Ok(s)) => {
                let s = s.clone();
                rsx! {
                    p { class: "mb-3 text-xs text-base-content/60",
                        "Running since {s.active_since}, main PID {s.main_pid}."
                    }
                    if !s.this_process {
                        p { class: "mb-2 text-xs text-warning",
                            "This page is served by a dev backend, not by glpi-inv.service. \
                             Restart would restart the installed service, not this one."
                        }
                    }
                    if !s.restart_enabled {
                        p { class: "mb-3 text-sm text-warning",
                            "Restart is off in this backend. Add GLPI_INV_SERVICE_RESTART=1 to \
                             ~/.config/glpi-inv/env and restart it once by hand."
                        }
                    }
                    match state() {
                        RestartState::Idle => rsx! {
                            button {
                                class: "btn btn-warning btn-sm w-fit",
                                disabled: !s.restart_enabled,
                                onclick: move |_| start(s.main_pid),
                                "Restart glpi-inv"
                            }
                        },
                        RestartState::Queued(cmd) => rsx! { p { class: "text-sm", "Queued: {cmd}" } },
                        RestartState::Waiting(n) => rsx! {
                            p { class: "flex items-center gap-2 text-sm",
                                span { class: "loading loading-spinner loading-sm" }
                                "Waiting for the new process\u{2026} {n}s"
                            }
                        },
                        RestartState::Back(new) => rsx! {
                            p { class: "mb-2 text-sm text-success",
                                "Restarted: main PID {s.main_pid} \u{2192} {new.main_pid}."
                            }
                            Terminal { command: new.command.clone(), output: new.output.clone() }
                        },
                        RestartState::Failed(e) => rsx! { p { class: "text-sm text-error", "{e}" } },
                    }
                }
            }
        }
    }
}

#[component]
fn JournalWindow() -> Element {
    let mut lines = use_signal(Vec::<String>::new);
    let mut command = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);

    use_future(move || async move {
        let mut cursor: Option<String> = None;
        loop {
            match api::fetch_service_journal(cursor.as_deref()).await {
                Ok(j) => {
                    error.set(None);
                    if command().is_empty() {
                        command.set(j.command.clone());
                    }
                    if !j.lines.is_empty() {
                        let mut all = lines.write();
                        all.extend(j.lines);
                        let excess = all.len().saturating_sub(JOURNAL_KEEP);
                        all.drain(..excess);
                    }
                    if j.cursor.is_some() {
                        cursor = j.cursor;
                    }
                }
                // Kept quiet in the log itself: a restart makes these
                // normal for a few seconds.
                Err(e) => error.set(Some(e)),
            }
            gloo_timers::future::TimeoutFuture::new(JOURNAL_POLL_MS).await;
        }
    });

    rsx! {
        if let Some(e) = error() {
            p { class: "mb-2 text-xs text-warning", "Not reading: {e}. Retrying." }
        }
        // column-reverse keeps the newest line in view as lines arrive,
        // like a terminal following a log.
        div { class: "flex min-h-0 flex-1 flex-col-reverse overflow-auto rounded bg-base-200 p-3",
            pre { class: "font-mono text-xs leading-relaxed whitespace-pre",
                span { class: "text-base-content/50", "$ {command}\n" }
                "{lines.read().join(\"\\n\")}"
            }
        }
    }
}
