//! The web bundle compiled into the binary (`embed-ui`, installer plan 2.1).
//!
//! Same answers as the ServeDir path in `router`: a file that exists is
//! served with its type, anything else gets index.html so client-side routes
//! work, and `cache_control` is applied by the caller exactly as for a
//! directory - so the cache rules cannot differ between the two.
use axum::{
    body::Body,
    http::{header::CONTENT_TYPE, StatusCode, Uri},
    response::{IntoResponse, Response},
};

#[derive(rust_embed::Embed)]
#[folder = "$GLPI_INV_UI_DIR"]
struct Ui;

/// Whether the embedded bundle has a page at all. A build pointed at an
/// empty directory compiles fine and would serve nothing.
pub fn present() -> bool {
    Ui::get("index.html").is_some()
}

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let file = (!path.is_empty())
        .then(|| Ui::get(path))
        .flatten()
        .or_else(|| Ui::get("index.html"));
    match file {
        Some(f) => (
            [(CONTENT_TYPE, f.metadata.mimetype().to_string())],
            Body::from(f.data.into_owned()),
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "this build embeds no web bundle").into_response(),
    }
}
