//! Info buttons, to RERAG's spec.
//!
//! Constants, geometry and colour are copied from RERAG's CLAUDE.md rather
//! than redesigned, so the two apps' info buttons are the same object:
//!
//!   PARAM_ICON_BUTTON_CLASS  w-6 h-6 min-w-6 min-h-6 shrink-0 rounded ...
//!   PARAM_ICON_BUTTON_STYLE  background-color:#7C2A02;border:1px solid #7C2A02;
//!   INFO_ICON_SVG_CLASS      w-5 h-5 text-white
//!
//! #7C2A02 is the Rust brand colour and is used flat in both themes on
//! purpose: it is a fixed brand mark, not semantic colour, so it must not
//! follow the light/dark tokens the rest of the app uses.
//!
//! VOICE - also RERAG's rule. These are written for someone using the app,
//! who has no idea it is split into pieces. Say "the app", never "the
//! backend", "the frontend" or "the server". User-visible technical terms
//! (GLPI, entities, profiles, ports) are fine; words from the source code
//! are not.
use dioxus::prelude::*;

pub const PARAM_ICON_BUTTON_CLASS: &str =
    "w-6 h-6 min-w-6 min-h-6 shrink-0 rounded flex items-center justify-center cursor-pointer hover:opacity-80";
pub const PARAM_ICON_BUTTON_STYLE: &str = "background-color:#7C2A02;border:1px solid #7C2A02;";
pub const INFO_ICON_SVG_CLASS: &str = "w-5 h-5 text-white";

/// The icon itself. Geometry is RERAG's: circle r=9, stem from y=8 to y=14,
/// and a separate filled dot at cy=6.3 - an "i" drawn rather than typeset, so
/// it stays centred at any size without depending on a font.
#[component]
pub fn InfoIcon() -> Element {
    rsx! {
        svg {
            xmlns: "http://www.w3.org/2000/svg",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.5",
            class: "{INFO_ICON_SVG_CLASS}",
            circle { cx: "12", cy: "12", r: "9" }
            line { x1: "12", y1: "8", x2: "12", y2: "14", stroke_width: "1.5" }
            circle { cx: "12", cy: "6.3", r: "1", fill: "currentColor", stroke: "none" }
        }
    }
}

/// One tab inside an info panel.
#[derive(Clone, PartialEq)]
pub struct InfoSection {
    pub heading: String,
    pub body: String,
    /// Two-column rows drawn after the body, for a list of names and what
    /// each means - a column legend - which as prose is a wall of colons.
    pub table: Vec<(String, String)>,
    /// Text after the table, when there is one.
    pub after: String,
}

impl InfoSection {
    pub fn new(heading: &str, body: &str) -> Self {
        Self {
            heading: heading.into(),
            body: body.into(),
            table: vec![],
            after: String::new(),
        }
    }

    pub fn with_table(mut self, rows: &[(&str, &str)], after: &str) -> Self {
        self.table = rows
            .iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect();
        self.after = after.into();
        self
    }
}

/// A section's body: paragraphs split on a blank line, then its table and the
/// text after it. Shared by the stacked and the tabbed layout so the two
/// cannot drift.
#[component]
fn SectionBody(section: InfoSection) -> Element {
    let paras = |t: &str| -> Vec<String> {
        t.split("\n\n")
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect()
    };
    rsx! {
        for (i , para) in paras(&section.body).into_iter().enumerate() {
            p { key: "b{i}", class: "mt-1 text-sm leading-relaxed text-base-content/80", "{para}" }
        }
        if !section.table.is_empty() {
            table { class: "table table-sm mt-2 text-sm",
                tbody {
                    for (name , meaning) in section.table.iter() {
                        tr { key: "{name}",
                            td { class: "align-top whitespace-nowrap font-medium", "{name}" }
                            td { class: "align-top text-base-content/80", "{meaning}" }
                        }
                    }
                }
            }
        }
        for (i , para) in paras(&section.after).into_iter().enumerate() {
            p { key: "a{i}", class: "mt-2 text-sm leading-relaxed text-base-content/80", "{para}" }
        }
    }
}

/// A link into GLPI's own screens, given as a path relative to GLPI's base
/// URL rather than an absolute address - the base is whatever this install is
/// configured against, and hardcoding localhost would be wrong the moment
/// GLPI moves.
#[derive(Clone, PartialEq)]
pub struct InfoLink {
    pub label: String,
    pub path: String,
}

impl InfoLink {
    pub fn new(label: &str, path: &str) -> Self {
        Self {
            label: label.into(),
            path: path.into(),
        }
    }
}

// How many panels are currently holding the page still.
//
// COUNTED, not a boolean, and this is the whole subtlety. Every `InfoButton`
// on a page runs its effect when it mounts, with its own panel closed. A
// plain "set or clear" would mean any button appearing or disappearing - a
// row arriving from a fetch, a tab switching - released a lock some other
// open panel was relying on, and the page behind it would start scrolling
// again with nothing to explain why. Only the 0 -> 1 and 1 -> 0 edges touch
// the DOM.
//
// A thread local rather than a global signal because nothing renders from
// it: wasm is single threaded, and this is bookkeeping, not state the UI
// reads.
thread_local! {
    /// How many panels are currently holding the page still.
    static PANELS_HOLDING_SCROLL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Freeze or release the page behind an open panel.
///
/// Without this the page keeps its own scrollbar beside the panel and the
/// wheel scrolls what is behind it, which reads as the panel itself moving.
///
/// Every failure collapses to doing nothing, like the rest of this crate's
/// DOM access: a page that scrolls when it should not is a far smaller
/// problem than a panel that refuses to open.
/// Call once per acquire and once per release - never twice for the same
/// panel, which is what the per-button flag in `InfoButton` guarantees.
fn lock_page_scroll(locked: bool) {
    let edge = PANELS_HOLDING_SCROLL.with(|n| {
        let before = n.get();
        // Saturating, so a release that somehow arrives unpaired cannot wrap
        // to usize::MAX and leave the page locked for good.
        let after = if locked {
            before + 1
        } else {
            before.saturating_sub(1)
        };
        n.set(after);
        (before, after)
    });

    // Nothing to do unless this is the first hold or the last release.
    if !matches!(edge, (0, 1) | (1, 0)) {
        return;
    }

    let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    else {
        return;
    };
    if locked {
        let _ = root.set_attribute("data-scroll-locked", "");
    } else {
        let _ = root.remove_attribute("data-scroll-locked");
    }
}

/// A button that explains the thing it sits next to.
///
/// A NOTE ON THE PROSE HERE. output.css is generated by scanning these files
/// for anything that looks like a class name, and the scanner does not know a
/// comment from markup. Two sentences below once used the obvious word for
/// this kind of overlay, and daisyUI's entire component of that name - ten
/// rules the app never uses, since it builds the overlay by hand - landed in
/// the stylesheet, 2.4 KB of it. They say "dialog" instead, on purpose.
///
/// `body` is the short answer and always shows. `sections` are the longer
/// ones. `links` land in GLPI itself, because most of what these explain is
/// ultimately changed there, not here.
///
/// SECTIONS ARE STACKED, NOT TABBED, unless one of two things holds (pde's
/// rule, 2026-11-30). A tab hides text the reader could otherwise just read,
/// so it has to buy something:
///
/// 1. The stacked panel does not fit the screen. Measured on open, never
///    guessed: the panel renders stacked, and if its content is taller than
///    the box it was given it switches to tabs. So a long panel on a short
///    window gets tabs and the same panel on a tall window does not.
/// 2. The sections are fundamentally different subjects - `distinct_subjects`,
///    which the author sets. Facets of one thing stack; separate topics that
///    happen to share a button tab.
///
/// Owns its own open state, so adding one is a single element with no signal
/// to thread through the caller.
#[component]
pub fn InfoButton(
    title: String,
    body: String,
    #[props(default = vec![])] sections: Vec<InfoSection>,
    #[props(default = vec![])] links: Vec<InfoLink>,
    /// Draws the trigger as a named text link instead of the icon.
    ///
    /// For the one explanation that is about a whole page rather than the
    /// figure beside it. The icon works when it sits next to the thing it
    /// explains - there is no doubt what it refers to - but a page-level
    /// icon floating above the tabs refers to nothing in particular and is
    /// found only by hovering it. A named link says what it will tell you.
    #[props(default = None)]
    label: Option<String>,
    /// The sections are separate subjects rather than facets of one, so they
    /// tab even when they would fit stacked. Rule 2 above.
    #[props(default = false)]
    distinct_subjects: bool,
) -> Element {
    let mut open = use_signal(|| false);
    let mut tab = use_signal(|| 0usize);
    // Rule 1: did the stacked layout overflow when the panel opened? Reset on
    // every opening, because the window may have changed size in between.
    let mut overflowed = use_signal(|| false);

    // Whether THIS button is one of the panels holding the page still.
    // Deliberately a plain cell and not a signal: the effect below must not
    // re-run because of it, and nothing renders from it.
    let holding = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(false)));

    // Follows the panel's own state rather than being toggled at the click
    // sites, so there is no path that opens it without locking. Acting only
    // on a change keeps mounting with a closed panel - which every button on
    // the page does - from counting as a release of someone else's lock.
    use_effect({
        let holding = holding.clone();
        move || {
            let wants = open();
            if wants != holding.get() {
                holding.set(wants);
                lock_page_scroll(wants);
            }
        }
    });

    // And released if this button is torn down while still open - a route
    // change with a panel up would otherwise leave the whole app unable to
    // scroll, with nothing on screen to explain it.
    use_drop({
        let holding = holding.clone();
        move || {
            if holding.get() {
                holding.set(false);
                lock_page_scroll(false);
            }
        }
    });

    // Resolved here, not in the loop: the context read is the same for every
    // link and the base may still be empty while health is in flight.
    let resolved: Vec<(String, Option<String>)> = links
        .iter()
        .map(|l| (l.label.clone(), crate::glpi_link::link(&l.path)))
        .collect();

    rsx! {
        // Both triggers do the same thing and reset to the first tab, so a
        // second opening does not start wherever the last reader left off.
        match label {
            Some(l) => rsx! {
                button {
                    class: "link link-primary text-sm",
                    onclick: move |_| {
                        tab.set(0);
                        overflowed.set(false);
                        open.set(true);
                    },
                    "{l}"
                }
            },
            None => rsx! {
                button {
                    class: "{PARAM_ICON_BUTTON_CLASS}",
                    style: "{PARAM_ICON_BUTTON_STYLE}",
                    title: "What this is",
                    aria_label: "What \"{title}\" means",
                    onclick: move |_| {
                        tab.set(0);
                        overflowed.set(false);
                        open.set(true);
                    },
                    InfoIcon {}
                }
            },
        }

        if open() {
            div {
                // Centred with symmetric padding rather than pinned below a
                // fixed 5rem offset: that offset spent height the panel then
                // had to scroll to get back.
                class: "fixed inset-0 z-[100] flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm",
                onclick: move |_| open.set(false),

                // Escape closes it, like every other dialog a reader has used.
                // Three things are needed and all three are easy to miss: the
                // overlay must be focusable (tabindex -1, so it takes focus
                // without entering the tab order), it must actually be given
                // focus on mount, and the handler sits here rather than on the
                // inner panel so it still fires after a click has moved focus
                // onto one of the section tabs inside.
                tabindex: "-1",
                onmounted: move |e: Event<MountedData>| async move {
                    // A focus failure costs the key handler, not the modal, so
                    // it is swallowed rather than surfaced.
                    let _ = e.set_focus(true).await;
                },
                onkeydown: move |e: Event<KeyboardData>| {
                    if e.key() == Key::Escape {
                        open.set(false);
                    }
                },
                div {
                    // WIDTH IS WHY THESE SCROLLED. A 32rem column makes a
                    // 500-character section six or seven lines longer than it
                    // needs to be, so the panel overflowed vertically while
                    // most of a wide screen sat empty beside it. It widens with
                    // the viewport instead, and the cap is 90vh rather than
                    // 80vh so the last 10% is usable too.
                    //
                    // overflow-y-auto stays as the fallback, not the plan: on a
                    // short window something has to give, and scrolling beats
                    // clipping. With room, nothing should need it.
                    //
                    // overflow-x-hidden is NOT symmetric with that, and is
                    // deliberate. `overflow-y: auto` alone does not leave the
                    // other axis visible - CSS computes `overflow-x: visible`
                    // to `auto` when its partner is not visible - so the modal
                    // grew a horizontal scrollbar of its own whenever anything
                    // inside was too wide, which is never wanted: body text
                    // wraps, and the one element that can legitimately exceed
                    // the width (the tab strip) carries its own scroller and
                    // stays reachable. Without this the reader gets two
                    // horizontal scrollbars stacked, and the outer one moves
                    // the whole panel.
                    // Widens once more at xl. The rule here is that a modal
                    // scrolling means it is too NARROW, not that its text is
                    // too long: the longest body on this page needed 690px of
                    // height at 768px wide and fitted at 1024. Cutting the
                    // text instead would have been answering a layout problem
                    // by deleting content.
                    // whitespace-normal: EVERY panel opened from a stat tile
                    // clipped its own text without it, and the cause is not
                    // in this file. daisyUI sets `white-space: nowrap` on
                    // `.stat-title`, StatTile renders the button inside that
                    // div, and `white-space` inherits - `position: fixed`
                    // moves where the panel is drawn, never where it sits in
                    // the document. So the body became one unwrapped line and
                    // `overflow-x-hidden` below cut it off mid-sentence, with
                    // no scrollbar to say anything was missing: measured at
                    // 3259px of text in a 982px box. Set here rather than on
                    // each paragraph so the body, every section and the links
                    // are covered by one declaration, and panels opened from
                    // a panel header - which never inherited it - are
                    // unaffected. stat_tile.rs carries the same note for
                    // `.stat-desc`, which is the same trap one level up.
                    class: "max-h-[90vh] w-full max-w-lg overflow-x-hidden overflow-y-auto whitespace-normal rounded-box border border-base-300 bg-base-100 p-5 shadow-2xl sm:max-w-2xl lg:max-w-3xl xl:max-w-5xl",
                    onclick: move |e: Event<MouseData>| e.stop_propagation(),
                    // Rule 1, measured. Runs once per opening, against the
                    // stacked layout: the content height is compared with the
                    // box max-h-[90vh] allowed it. Only a panel with sections
                    // can fix an overflow by tabbing, so nothing else checks.
                    // A failed read leaves it stacked - scrolling is the
                    // existing fallback, not a broken panel.
                    onmounted: move |e: Event<MountedData>| async move {
                        if overflowed() {
                            return;
                        }
                        if let (Ok(content), Ok(rect)) = (e.get_scroll_size().await, e.get_client_rect().await) {
                            // +1 absorbs sub-pixel rounding between the two reads.
                            if content.height > rect.height() + 1.0 {
                                overflowed.set(true);
                            }
                        }
                    },

                    div { class: "mb-3 flex items-start justify-between gap-3",
                        h3 { class: "text-base font-semibold", "{title}" }
                        button {
                            class: "btn btn-ghost btn-sm",
                            onclick: move |_| open.set(false),
                            "Close"
                        }
                    }

                    // Paragraphs, not one block, split on a blank line. The
                    // longest bodies here run past 1800 characters and a
                    // single <p> of that is a wall - but the house rule
                    // forbids a tab strip for hiding text the reader could
                    // already see, so the structure has to live in the body.
                    // Bodies without a blank line render exactly as before,
                    // which is all but one of them.
                    //
                    // mt-3 rather than a space-y-* wrapper deliberately:
                    // space-y-3 is not in the generated stylesheet, and a
                    // class that only appears after the next css-build fails
                    // silently as a styling mistake rather than a stale one.
                    for (i , para) in body
                        .split("\n\n")
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                        .enumerate()
                    {
                        p {
                            key: "{i}",
                            class: if i == 0 {
                                "text-sm leading-relaxed text-base-content/80"
                            } else {
                                "mt-3 text-sm leading-relaxed text-base-content/80"
                            },
                            "{para}"
                        }
                    }

                    if !sections.is_empty() && !distinct_subjects && !overflowed() {
                        // Stacked: every section visible, each under its own
                        // heading, so nothing needs a click to be read.
                        for s in sections.iter() {
                            h4 { key: "{s.heading}", class: "mt-4 text-sm font-semibold", "{s.heading}" }
                            SectionBody { section: s.clone() }
                        }
                    } else if !sections.is_empty() {
                        // Scrollable rather than wrapping: a panel with several
                        // sections would otherwise push its last tabs past the
                        // edge of the modal, where they are unreachable.
                        div {
                            role: "tablist",
                            class: "tabs tabs-border mt-4 flex-nowrap overflow-x-auto",
                            for (i, s) in sections.iter().enumerate() {
                                button {
                                    key: "{s.heading}",
                                    role: "tab",
                                    class: if tab() == i { "tab tab-active" } else { "tab" },
                                    onclick: move |_| tab.set(i),
                                    "{s.heading}"
                                }
                            }
                        }
                        if let Some(s) = sections.get(tab()) {
                            div { class: "mt-2", SectionBody { section: s.clone() } }
                        }
                    }

                    if !resolved.is_empty() {
                        div { class: "mt-5 border-t border-base-300 pt-3",
                            div { class: "mb-1 text-xs font-medium text-base-content/60", "In GLPI" }
                            ul { class: "space-y-1",
                                for (label, href) in resolved.iter() {
                                    li { key: "{label}",
                                        if let Some(h) = href {
                                            a {
                                                class: "link link-primary text-sm",
                                                href: "{h}",
                                                // GLPI is a separate application; opening it
                                                // in place would lose whatever the reader was
                                                // looking at here.
                                                target: "_blank",
                                                rel: "noopener noreferrer",
                                                "{label} ↗"
                                            }
                                        } else {
                                            span { class: "text-sm text-base-content/50", "{label}" }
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
