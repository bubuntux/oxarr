pub mod asset;
pub mod entity;
pub mod library;
pub mod media;
pub mod provider;
pub mod quality;
pub mod user;

pub use asset::{MediaAsset, MediaChapter, MediaInfo, MediaStream, MediaStreamKind};
pub use entity::{CatalogItem, EntityKind};
pub use library::{Library, LibraryKind};
pub use media::{
    CatalogEntry, Collection, EntityMetadata, Movie, MovieDetails, Series, SeriesDetails,
};
pub use provider::{
    CollectionMetadata, CollectionSummary, MovieMetadata, ProviderMediaMetadata, SearchQuery,
    SearchResult, SeriesMetadata,
};
pub use quality::{
    Classifier, ClassifierCondition, ClassifierRule, MatchMode, NumericField, TextField, TextMatch,
};
pub use strum::VariantArray;
pub use user::User;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use time::OffsetDateTime;
    use uuid::Uuid;

    fn sample_entry(title: &str) -> CatalogEntry {
        let now = OffsetDateTime::now_utc();
        CatalogEntry {
            id: Uuid::nil(),
            library_id: None,
            title: title.to_owned(),
            monitored: true,
            external_ids: BTreeMap::new(),
            metadata: EntityMetadata::default(),
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn entity_kind_json_round_trip() {
        for kind in [
            EntityKind::Movie,
            EntityKind::Collection,
            EntityKind::Series,
        ] {
            let encoded = serde_json::to_string(&kind).expect("serialize entity kind");
            let decoded: EntityKind =
                serde_json::from_str(&encoded).expect("deserialize entity kind");
            assert_eq!(decoded, kind);
        }
    }

    #[test]
    fn library_kind_json_round_trip() {
        for &kind in LibraryKind::VARIANTS {
            let encoded = serde_json::to_string(&kind).expect("serialize library kind");
            let decoded: LibraryKind =
                serde_json::from_str(&encoded).expect("deserialize library kind");
            assert_eq!(decoded, kind);
            assert_eq!(kind.as_ref().parse::<LibraryKind>(), Ok(kind));
        }
    }

    #[test]
    fn catalog_item_json_round_trip() {
        let movie = CatalogItem::from(Movie {
            entry: sample_entry("The Matrix"),
            details: MovieDetails {
                original_language: Some("en".to_owned()),
                year: Some(1999),
                runtime_minutes: Some(136),
                certification: Some("R".to_owned()),
                studio: Some("Warner Bros.".to_owned()),
                ..MovieDetails::default()
            },
        });

        let collection = CatalogItem::from(Collection {
            entry: sample_entry("The Matrix Collection"),
        });

        let series = CatalogItem::from(Series {
            entry: sample_entry("Breaking Bad"),
            details: SeriesDetails {
                original_language: Some("en".to_owned()),
                year: Some(2008),
                status: Some("Ended".to_owned()),
                network: Some("AMC".to_owned()),
                ..SeriesDetails::default()
            },
        });

        assert_eq!(movie.kind(), EntityKind::Movie);
        assert_eq!(collection.kind(), EntityKind::Collection);
        assert_eq!(series.kind(), EntityKind::Series);

        for item in [movie, collection, series] {
            let json = serde_json::to_string(&item).expect("serialize CatalogItem");
            let decoded: CatalogItem =
                serde_json::from_str(&json).expect("deserialize CatalogItem");
            assert_eq!(decoded, item);
        }
    }

    #[test]
    fn classifier_json_round_trip() {
        let classifier = Classifier {
            id: Uuid::nil(),
            name: "Remux 2160p".to_owned(),
            rules: vec![
                ClassifierRule {
                    condition: ClassifierCondition::Text {
                        field: TextField::Source,
                        matcher: TextMatch::Exact("remux".to_owned()),
                    },
                    negate: false,
                },
                ClassifierRule {
                    condition: ClassifierCondition::Numeric {
                        field: NumericField::Height,
                        min: Some(2160),
                        max: None,
                    },
                    negate: false,
                },
            ],
            match_mode: MatchMode::All,
            created_at: OffsetDateTime::now_utc(),
            updated_at: OffsetDateTime::now_utc(),
        };

        let json = serde_json::to_string(&classifier).expect("serialize Classifier");
        let decoded: Classifier = serde_json::from_str(&json).expect("deserialize Classifier");
        assert_eq!(decoded, classifier);
    }
}
