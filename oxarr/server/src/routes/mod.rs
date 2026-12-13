pub mod auth;
pub mod libraries;
pub mod settings;

use axum::http::header;
use axum::response::IntoResponse;
use serde::Deserialize;

use crate::ui::layout::LOGO_SVG;

#[derive(Deserialize)]
pub(crate) struct NoticeQueryParams {
    #[serde(default)]
    pub(crate) notice: Option<String>,
    #[serde(default)]
    pub(crate) error: Option<String>,
}

pub(crate) async fn logo_handler() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "public, max-age=604800, immutable"),
        ],
        LOGO_SVG,
    )
}
