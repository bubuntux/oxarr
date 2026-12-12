use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use strum::{AsRefStr, EnumString};
use uuid::Uuid;

use crate::media::{Collection, EntityMetadata, ItemHeader, Movie, Series};

/// Discriminant identifying the media kind of a catalog entity.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, AsRefStr,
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

    pub fn header(&self) -> &ItemHeader {
        match self {
            Self::Movie(m) => &m.header,
            Self::Collection(c) => &c.header,
            Self::Series(s) => &s.header,
        }
    }

    pub fn header_mut(&mut self) -> &mut ItemHeader {
        match self {
            Self::Movie(m) => &mut m.header,
            Self::Collection(c) => &mut c.header,
            Self::Series(s) => &mut s.header,
        }
    }

    pub fn id(&self) -> Uuid {
        self.header().id
    }

    pub fn library_id(&self) -> Option<Uuid> {
        self.header().library_id
    }

    pub fn title(&self) -> &str {
        &self.header().title
    }

    pub fn monitored(&self) -> bool {
        self.header().monitored
    }

    pub fn external_ids(&self) -> &BTreeMap<String, String> {
        &self.header().external_ids
    }

    pub fn metadata(&self) -> &EntityMetadata {
        &self.header().metadata
    }

    pub fn original_title(&self) -> Option<&str> {
        match self {
            Self::Movie(m) => m.original_title.as_deref(),
            Self::Series(s) => s.original_title.as_deref(),
            Self::Collection(_) => None,
        }
    }

    pub fn original_language(&self) -> Option<&str> {
        match self {
            Self::Movie(m) => m.original_language.as_deref(),
            Self::Series(s) => s.original_language.as_deref(),
            Self::Collection(_) => None,
        }
    }

    pub fn as_movie(&self) -> Option<&Movie> {
        match self {
            Self::Movie(m) => Some(m),
            _ => None,
        }
    }

    pub fn into_movie(self) -> Result<Movie, Self> {
        match self {
            Self::Movie(m) => Ok(m),
            other => Err(other),
        }
    }

    pub fn as_collection(&self) -> Option<&Collection> {
        match self {
            Self::Collection(c) => Some(c),
            _ => None,
        }
    }

    pub fn into_collection(self) -> Result<Collection, Self> {
        match self {
            Self::Collection(c) => Ok(c),
            other => Err(other),
        }
    }

    pub fn as_series(&self) -> Option<&Series> {
        match self {
            Self::Series(s) => Some(s),
            _ => None,
        }
    }

    pub fn into_series(self) -> Result<Series, Self> {
        match self {
            Self::Series(s) => Ok(s),
            other => Err(other),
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
