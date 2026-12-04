//! GLPI inventory telemetry - the view.
//!
//! A launcher and nothing else. The router, layout and global signals live in
//! app.rs and the fetch helpers in api.rs, which is the split RERAG uses: a
//! page that wants data calls api.rs, and a page that wants to navigate names
//! a Route. Neither reaches for reqwest or a URL directly.
mod api;
mod app;
mod components;
mod glpi_link;
mod pages;
mod theme;

thread_local! {
    /// The URL's #fragment as the page was first loaded, without the '#'.
    ///
    /// Read here, before the router starts, because the router rewrites the
    /// address on startup and the fragment does not survive it: by the time a
    /// page has drawn the section a link like /php#php-ini points at, the
    /// address bar says /php. `take_load_hash` hands it out once.
    static LOAD_HASH: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The fragment the page was loaded with, if it is `id` - and then forgets
/// it, so coming back to the page later does not jump again.
pub fn take_load_hash(id: &str) -> bool {
    LOAD_HASH.with(|h| {
        let mut h = h.borrow_mut();
        if h.as_deref() == Some(id) {
            *h = None;
            true
        } else {
            false
        }
    })
}

fn main() {
    let hash = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .and_then(|h| h.strip_prefix('#').map(str::to_string))
        .filter(|h| !h.is_empty());
    LOAD_HASH.with(|h| *h.borrow_mut() = hash);
    dioxus::launch(app::App);
}
