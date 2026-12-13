use serde::{Deserialize, Serialize};
use strum::{AsRefStr, EnumString, VariantArray};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::entity::EntityKind;

/// Physical media library types configurable on disk.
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
    VariantArray,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case", ascii_case_insensitive)]
pub enum LibraryKind {
    Movie,
    Series,
}

impl LibraryKind {
    pub const fn primary_entity_kind(self) -> EntityKind {
        match self {
            Self::Movie => EntityKind::Movie,
            Self::Series => EntityKind::Series,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    pub id: Uuid,
    pub name: String,
    pub kind: LibraryKind,
    pub root_path: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}
