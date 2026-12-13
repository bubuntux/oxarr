use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityMetadata {
    pub overview: Option<String>,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub genres: Vec<String>,
}

/// Shared movie-specific metadata used by both local `Movie` catalog records and provider payloads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovieDetails {
    pub original_title: Option<String>,
    /// BCP-47 / ISO-639 language tag of the original work (e.g. `"en"`, `"ja"`, `"ko"`).
    pub original_language: Option<String>,
    pub year: Option<u16>,
    pub in_cinemas_date: Option<Date>,
    pub digital_release_date: Option<Date>,
    pub physical_release_date: Option<Date>,
    pub runtime_minutes: Option<u32>,
    pub certification: Option<String>,
    pub studio: Option<String>,
}

/// Shared series-specific metadata used by both local `Series` catalog records and provider payloads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesDetails {
    pub original_title: Option<String>,
    /// BCP-47 / ISO-639 language tag of the original work (e.g. `"en"`, `"ja"`, `"ko"`).
    pub original_language: Option<String>,
    pub year: Option<u16>,
    pub status: Option<String>,
    pub network: Option<String>,
}

/// Shared catalog identity and presentation fields common to all catalog items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: Uuid,
    pub library_id: Option<Uuid>,
    pub title: String,
    pub monitored: bool,
    /// External provider -> identifier map (e.g. `{"tmdb": "603", "imdb": "tt0133093"}`).
    pub external_ids: BTreeMap<String, String>,
    pub metadata: EntityMetadata,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Movie {
    pub entry: CatalogEntry,
    pub details: MovieDetails,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub entry: CatalogEntry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Series {
    pub entry: CatalogEntry,
    pub details: SeriesDetails,
}
