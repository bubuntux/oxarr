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
pub use media::{Collection, EntityMetadata, ItemHeader, Movie, Series};
pub use provider::{
    CollectionMetadata, CollectionSummary, MovieMetadata, ProviderMediaMetadata, SearchQuery,
    SearchResult, SeriesMetadata,
};
pub use quality::{Classifier, ClassifierCondition};
pub use strum::VariantArray;
pub use user::User;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn sample_header(title: &str) -> ItemHeader {
        let now = Utc::now();
        ItemHeader {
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
        for kind in [EntityKind::Movie, EntityKind::Collection, EntityKind::Series] {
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
            header: sample_header("The Matrix"),
            original_title: None,
            original_language: Some("en".to_owned()),
            year: Some(1999),
            in_cinemas_date: None,
            digital_release_date: None,
            physical_release_date: None,
            runtime_minutes: Some(136),
            certification: Some("R".to_owned()),
            studio: Some("Warner Bros.".to_owned()),
        });

        let collection = CatalogItem::from(Collection {
            header: sample_header("The Matrix Collection"),
        });

        let series = CatalogItem::from(Series {
            header: sample_header("Breaking Bad"),
            original_title: None,
            original_language: Some("en".to_owned()),
            year: Some(2008),
            status: Some("Ended".to_owned()),
            network: Some("AMC".to_owned()),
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
            conditions: vec![
                ClassifierCondition::TextProperty {
                    property: "source".to_owned(),
                    pattern: "remux".to_owned(),
                    negate: false,
                },
                ClassifierCondition::NumericProperty {
                    property: "height".to_owned(),
                    min: Some(2160),
                    max: None,
                },
            ],
            match_all: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let json = serde_json::to_string(&classifier).expect("serialize Classifier");
        let decoded: Classifier = serde_json::from_str(&json).expect("deserialize Classifier");
        assert_eq!(decoded, classifier);
    }
}
