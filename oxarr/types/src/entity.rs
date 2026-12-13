use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use strum::{AsRefStr, EnumString};
use uuid::Uuid;

use crate::media::{CatalogEntry, Collection, EntityMetadata, Movie, Series};

/// Discriminant identifying the media kind of a catalog entity.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    AsRefStr,
    EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case", ascii_case_insensitive)]
pub enum EntityKind {
    Movie,
    Collection,
    Series,
}

/// A typed catalog item used where heterogeneous media records are handled together
/// (library grids, global search, Jellyfin `/Items`, and generic persistence).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum CatalogItem {
    Movie(Movie),
    Collection(Collection),
    Series(Series),
}

impl CatalogItem {
    pub fn kind(&self) -> EntityKind {
        match self {
            Self::Movie(_) => EntityKind::Movie,
            Self::Collection(_) => EntityKind::Collection,
            Self::Series(_) => EntityKind::Series,
        }
    }

    pub fn entry(&self) -> &CatalogEntry {
        match self {
            Self::Movie(m) => &m.entry,
            Self::Collection(c) => &c.entry,
            Self::Series(s) => &s.entry,
        }
    }

    pub fn entry_mut(&mut self) -> &mut CatalogEntry {
        match self {
            Self::Movie(m) => &mut m.entry,
            Self::Collection(c) => &mut c.entry,
            Self::Series(s) => &mut s.entry,
        }
    }

    pub fn id(&self) -> Uuid {
        self.entry().id
    }

    pub fn library_id(&self) -> Option<Uuid> {
        self.entry().library_id
    }

    pub fn title(&self) -> &str {
        &self.entry().title
    }

    pub fn monitored(&self) -> bool {
        self.entry().monitored
    }

    pub fn external_ids(&self) -> &BTreeMap<String, String> {
        &self.entry().external_ids
    }

    pub fn metadata(&self) -> &EntityMetadata {
        &self.entry().metadata
    }

    pub fn original_title(&self) -> Option<&str> {
        match self {
            Self::Movie(m) => m.details.original_title.as_deref(),
            Self::Series(s) => s.details.original_title.as_deref(),
            Self::Collection(_) => None,
        }
    }

    pub fn original_language(&self) -> Option<&str> {
        match self {
            Self::Movie(m) => m.details.original_language.as_deref(),
            Self::Series(s) => s.details.original_language.as_deref(),
            Self::Collection(_) => None,
        }
    }

    pub fn as_movie(&self) -> Option<&Movie> {
        match self {
            Self::Movie(m) => Some(m),
            _ => None,
        }
    }

    pub fn into_movie(self) -> Result<Movie, Box<Self>> {
        match self {
            Self::Movie(m) => Ok(m),
            other => Err(Box::new(other)),
        }
    }

    pub fn as_collection(&self) -> Option<&Collection> {
        match self {
            Self::Collection(c) => Some(c),
            _ => None,
        }
    }

    pub fn into_collection(self) -> Result<Collection, Box<Self>> {
        match self {
            Self::Collection(c) => Ok(c),
            other => Err(Box::new(other)),
        }
    }

    pub fn as_series(&self) -> Option<&Series> {
        match self {
            Self::Series(s) => Some(s),
            _ => None,
        }
    }

    pub fn into_series(self) -> Result<Series, Box<Self>> {
        match self {
            Self::Series(s) => Ok(s),
            other => Err(Box::new(other)),
        }
    }
}

impl From<Movie> for CatalogItem {
    fn from(movie: Movie) -> Self {
        Self::Movie(movie)
    }
}

impl From<Collection> for CatalogItem {
    fn from(collection: Collection) -> Self {
        Self::Collection(collection)
    }
}

impl From<Series> for CatalogItem {
    fn from(series: Series) -> Self {
        Self::Series(series)
    }
}
