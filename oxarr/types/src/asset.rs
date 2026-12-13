use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// Technical container, stream, and chapter specifications probed from a media file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_rate: Option<u64>,
    #[serde(default)]
    pub streams: Vec<MediaStream>,
    #[serde(default)]
    pub chapters: Vec<MediaChapter>,
}

/// A single elementary stream within a media container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaStream {
    pub index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub is_forced: bool,
    pub kind: MediaStreamKind,
}

/// Stream-type-specific technical parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MediaStreamKind {
    Video {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame_rate: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pix_fmt: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color_transfer: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color_primaries: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bit_rate: Option<u64>,
    },
    Audio {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channels: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel_layout: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sample_rate_hz: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bit_rate: Option<u64>,
    },
    Subtitle,
    Data,
    Attachment,
    Unknown,
}

/// A chapter marker inside a media container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaChapter {
    pub start_ms: u64,
    pub end_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaAsset {
    pub id: Uuid,
    /// Catalog entities satisfied by this file (1 movie, or multiple episodes for `S01E01E02.mkv`).
    pub entity_ids: Vec<Uuid>,
    pub path: String,
    pub size_bytes: u64,
    /// Cryptographic BLAKE3 content hash (256-bit hex string) for deduplication, integrity checks, and content addressing.
    pub hash_blake3: Option<String>,
    /// Classifier IDs matched by this asset against configured classifiers.
    pub matched_classifier_ids: Vec<Uuid>,
    pub quality_score: Option<i32>,
    /// Probed container, stream, and chapter details used by Jellyfin `/PlaybackInfo` and format matching.
    pub media_info: Option<MediaInfo>,
    #[serde(with = "time::serde::rfc3339")]
    pub imported_at: OffsetDateTime,
}
