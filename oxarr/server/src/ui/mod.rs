pub mod auth;
pub mod layout;
pub mod libraries;
pub mod media;
pub mod settings;

use oxarr_types::{EntityKind, LibraryKind};
use time::macros::format_description;
use time::OffsetDateTime;

pub use auth::{account_page, login_page, setup_page};
pub use layout::{auth_layout, base_layout};
pub use libraries::libraries_page;
pub use media::{library_media_page, media_cards, media_detail_page};
pub use settings::settings_page;

/// Human-facing UI labels for domain enums.
/// Kept in the UI layer so `oxarr-types` stays pure domain data and future i18n
/// can resolve localized strings without touching shared domain/Wasm contracts.
pub(crate) trait UiLabel {
    fn label(self) -> &'static str;
}

impl UiLabel for LibraryKind {
    fn label(self) -> &'static str {
        match self {
            Self::Movie => "Movies",
            Self::Series => "TV Shows",
        }
    }
}

impl UiLabel for EntityKind {
    fn label(self) -> &'static str {
        match self {
            Self::Movie => "Movie",
            Self::Series => "TV Show",
            Self::Collection => "Collection",
        }
    }
}

pub(crate) fn format_date(dt: OffsetDateTime) -> String {
    let fmt = format_description!("[year]-[month]-[day]");
    dt.format(fmt).unwrap_or_default()
}

pub(crate) fn format_datetime(dt: OffsetDateTime) -> String {
    let fmt = format_description!("[year]-[month]-[day] [hour]:[minute]");
    dt.format(fmt).unwrap_or_default()
}
