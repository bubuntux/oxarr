use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// How multiple rules within a [`Classifier`] are combined.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchMode {
    /// Every rule must match (logical AND).
    #[default]
    All,
    /// At least one rule must match (logical OR).
    Any,
}

/// Typed numeric properties extracted from parsed releases or probed media assets.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumericField {
    SizeBytes,
    Width,
    Height,
    AudioChannels,
    BitRate,
    RuntimeMinutes,
    Year,
    Custom(String),
}

/// Typed text properties extracted from parsed releases or probed media assets.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextField {
    ReleaseTitle,
    FilePath,
    Indexer,
    IndexerFlag,
    Container,
    VideoCodec,
    AudioCodec,
    Source,
    ReleaseGroup,
    Language,
    Edition,
    Resolution,
    Provider,
    Custom(String),
}

/// How a text value is matched against a [`TextField`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value", rename_all = "snake_case")]
pub enum TextMatch {
    Exact(String),
    Contains(String),
    Regex(String),
}

/// Atomic condition specification for matching releases or media files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClassifierCondition {
    /// Numeric range comparison against a media or release numeric field.
    Numeric {
        field: NumericField,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<i64>,
    },
    /// Text match against a media or release text field.
    Text {
        field: TextField,
        matcher: TextMatch,
    },
}

/// A single condition paired with an optional negation flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifierRule {
    pub condition: ClassifierCondition,
    #[serde(default)]
    pub negate: bool,
}

/// A named classification label (e.g. "2160p", "Dolby Vision", "TrueHD Atmos", "Remux").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classifier {
    pub id: Uuid,
    pub name: String,
    pub rules: Vec<ClassifierRule>,
    pub match_mode: MatchMode,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}
