use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::entity::EntityKind;
use crate::media::{EntityMetadata, MovieDetails, SeriesDetails};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub query: String,
    pub year: Option<u16>,
    pub entity_kind: Option<EntityKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub provider_id: String,
    pub entity_kind: EntityKind,
    pub title: String,
    pub year: Option<u16>,
    pub overview: Option<String>,
    pub poster_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionSummary {
    pub provider_id: String,
    pub title: String,
    pub overview: Option<String>,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovieMetadata {
    pub provider_id: String,
    pub external_ids: BTreeMap<String, String>,
    pub title: String,
    pub metadata: EntityMetadata,
    pub details: MovieDetails,
    pub collection: Option<CollectionSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionMetadata {
    pub provider_id: String,
    pub external_ids: BTreeMap<String, String>,
    pub title: String,
    pub metadata: EntityMetadata,
    pub movies: Vec<SearchResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesMetadata {
    pub provider_id: String,
    pub external_ids: BTreeMap<String, String>,
    pub title: String,
    pub metadata: EntityMetadata,
    pub details: SeriesDetails,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum ProviderMediaMetadata {
    Movie(Box<MovieMetadata>),
    Collection(CollectionMetadata),
    Series(Box<SeriesMetadata>),
}

impl ProviderMediaMetadata {
    pub fn title(&self) -> &str {
        match self {
            Self::Movie(m) => &m.title,
            Self::Collection(c) => &c.title,
            Self::Series(s) => &s.title,
        }
    }

    pub fn external_ids(&self) -> &BTreeMap<String, String> {
        match self {
            Self::Movie(m) => &m.external_ids,
            Self::Collection(c) => &c.external_ids,
            Self::Series(s) => &s.external_ids,
        }
    }

    pub fn external_ids_mut(&mut self) -> &mut BTreeMap<String, String> {
        match self {
            Self::Movie(m) => &mut m.external_ids,
            Self::Collection(c) => &mut c.external_ids,
            Self::Series(s) => &mut s.external_ids,
        }
    }

    pub fn metadata(&self) -> &EntityMetadata {
        match self {
            Self::Movie(m) => &m.metadata,
            Self::Collection(c) => &c.metadata,
            Self::Series(s) => &s.metadata,
        }
    }

    pub fn metadata_mut(&mut self) -> &mut EntityMetadata {
        match self {
            Self::Movie(m) => &mut m.metadata,
            Self::Collection(c) => &mut c.metadata,
            Self::Series(s) => &mut s.metadata,
        }
    }

    pub fn overview(&self) -> Option<&str> {
        self.metadata().overview.as_deref()
    }

    pub fn poster_url(&self) -> Option<&str> {
        self.metadata().poster_url.as_deref()
    }

    pub fn backdrop_url(&self) -> Option<&str> {
        self.metadata().backdrop_url.as_deref()
    }

    pub fn genres(&self) -> &[String] {
        &self.metadata().genres
    }
}
