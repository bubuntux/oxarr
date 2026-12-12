use std::collections::BTreeMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use oxarr_types::{
    CatalogEntry, CatalogItem, Collection, EntityKind, Movie, MovieDetails, Series, SeriesDetails,
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseTransaction, EntityTrait, LoaderTrait,
    QueryFilter, QueryOrder, Set, TransactionTrait,
};
use uuid::Uuid;

use super::models::enums::DbEntityKind;
use super::models::json_types::DbEntityMetadata;
use super::models::{collection, entity, entity_external_id, movie};
use super::Database;

pub(super) async fn hydrate_entities<C: ConnectionTrait>(
    conn: &C,
    base_models: Vec<entity::Model>,
) -> Result<Vec<CatalogItem>> {
    if base_models.is_empty() {
        return Ok(Vec::new());
    }

    let has_movies = base_models.iter().any(|m| m.kind == DbEntityKind::Movie);
    let has_collections = base_models
        .iter()
        .any(|m| m.kind == DbEntityKind::Collection);

    let movie_models = if has_movies {
        base_models.load_one(movie::Entity, conn).await?
    } else {
        vec![None; base_models.len()]
    };

    let collection_models = if has_collections {
        base_models.load_one(collection::Entity, conn).await?
    } else {
        vec![None; base_models.len()]
    };

    let ext_id_groups = base_models
        .load_many(entity_external_id::Entity, conn)
        .await?;

    let mut out = Vec::with_capacity(base_models.len());

    for (((base, movie_opt), collection_opt), ext_rows) in base_models
        .into_iter()
        .zip(movie_models)
        .zip(collection_models)
        .zip(ext_id_groups)
    {
        let id = base.id;
        let external_ids: BTreeMap<String, String> = ext_rows
            .into_iter()
            .map(|row| (row.provider, row.external_id))
            .collect();

        let entry = CatalogEntry {
            id,
            library_id: base.library_id,
            title: base.title,
            monitored: base.monitored,
            external_ids,
            metadata: base.metadata_json.0,
            created_at: base.created_at,
            updated_at: base.updated_at,
        };

        let item = match base.kind {
            DbEntityKind::Movie => {
                let m = movie_opt
                    .with_context(|| format!("missing movies row for movie entity {id}"))?;
                let year = m
                    .year
                    .map(u16::try_from)
                    .transpose()
                    .with_context(|| format!("out-of-range year on movie {id}"))?;
                let runtime_minutes = m
                    .runtime_minutes
                    .map(u32::try_from)
                    .transpose()
                    .with_context(|| format!("negative runtime_minutes on movie {id}"))?;
                CatalogItem::Movie(Movie {
                    entry,
                    details: MovieDetails {
                        original_title: base.original_title,
                        original_language: base.original_language,
                        year,
                        in_cinemas_date: m.in_cinemas_date,
                        digital_release_date: m.digital_release_date,
                        physical_release_date: m.physical_release_date,
                        runtime_minutes,
                        certification: m.certification,
                        studio: m.studio,
                    },
                })
            }
            DbEntityKind::Collection => {
                let _c = collection_opt.with_context(|| {
                    format!("missing collections row for collection entity {id}")
                })?;
                CatalogItem::Collection(Collection { entry })
            }
            DbEntityKind::Series => CatalogItem::Series(Series {
                entry,
                details: SeriesDetails {
                    original_title: base.original_title,
                    original_language: base.original_language,
                    ..SeriesDetails::default()
                },
            }),
        };

        out.push(item);
    }

    Ok(out)
}

async fn insert_subtype_in_tx(tx: &DatabaseTransaction, item: &CatalogItem) -> Result<()> {
    let entity_id = item.id();
    match item {
        CatalogItem::Movie(m) => {
            let d = &m.details;
            let runtime_minutes = d
                .runtime_minutes
                .map(i32::try_from)
                .transpose()
                .context("movie runtime_minutes exceeds i32::MAX")?;
            let active = movie::ActiveModel {
                entity_id: Set(entity_id),
                year: Set(d.year.map(i32::from)),
                in_cinemas_date: Set(d.in_cinemas_date),
                digital_release_date: Set(d.digital_release_date),
                physical_release_date: Set(d.physical_release_date),
                runtime_minutes: Set(runtime_minutes),
                certification: Set(d.certification.clone()),
                studio: Set(d.studio.clone()),
            };
            movie::Entity::insert(active)
                .exec(tx)
                .await
                .with_context(|| format!("failed to insert movie details for {entity_id}"))?;
        }
        CatalogItem::Collection(_) => {
            let active = collection::ActiveModel {
                entity_id: Set(entity_id),
            };
            collection::Entity::insert(active)
                .exec(tx)
                .await
                .with_context(|| format!("failed to insert collection details for {entity_id}"))?;
        }
        CatalogItem::Series(_) => {}
    }
    Ok(())
}

async fn insert_external_ids_in_tx(
    tx: &DatabaseTransaction,
    entity_id: Uuid,
    kind: EntityKind,
    external_ids: &BTreeMap<String, String>,
) -> Result<()> {
    let entity_kind: DbEntityKind = kind.into();
    for (provider, external_id) in external_ids {
        let active = entity_external_id::ActiveModel {
            entity_id: Set(entity_id),
            provider: Set(provider.clone()),
            entity_kind: Set(entity_kind),
            external_id: Set(external_id.clone()),
        };
        entity_external_id::Entity::insert(active)
            .exec(tx)
            .await
            .with_context(|| {
                format!(
                    "failed to insert external_id '{provider}:{external_id}' for entity {entity_id}"
                )
            })?;
    }
    Ok(())
}

async fn insert_item_in_tx(tx: &DatabaseTransaction, item: &CatalogItem) -> Result<()> {
    let entry = item.entry();
    let kind = item.kind();

    let base = entity::ActiveModel {
        id: Set(entry.id),
        library_id: Set(entry.library_id),
        kind: Set(kind.into()),
        title: Set(entry.title.clone()),
        original_title: Set(item.original_title().map(str::to_owned)),
        original_language: Set(item.original_language().map(str::to_owned)),
        monitored: Set(entry.monitored),
        metadata_json: Set(DbEntityMetadata(entry.metadata.clone())),
        created_at: Set(entry.created_at),
        updated_at: Set(entry.updated_at),
    };

    entity::Entity::insert(base)
        .exec(tx)
        .await
        .with_context(|| format!("failed to insert entity base record for {}", entry.id))?;

    insert_subtype_in_tx(tx, item).await?;
    insert_external_ids_in_tx(tx, entry.id, kind, &entry.external_ids).await?;
    Ok(())
}

impl Database {
    /// Inserts a catalog item, its subtype record (movies/collections), and its external IDs
    /// atomically inside a transaction.
    pub async fn insert_entity(&self, item: &CatalogItem) -> Result<()> {
        let tx = self.conn.begin().await?;
        insert_item_in_tx(&tx, item).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Inserts multiple catalog items in a single atomic database transaction.
    pub async fn insert_entities_batch(&self, items: &[CatalogItem]) -> Result<()> {
        let tx = self.conn.begin().await?;
        for item in items {
            insert_item_in_tx(&tx, item).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Fetches a catalog item by ID, including its subtype row and external IDs.
    pub async fn get_entity(&self, id: Uuid) -> Result<Option<CatalogItem>> {
        let Some(base) = entity::Entity::find_by_id(id)
            .one(&self.conn)
            .await
            .with_context(|| format!("failed to get entity {id}"))?
        else {
            return Ok(None);
        };

        let hydrated = hydrate_entities(&self.conn, vec![base]).await?;
        Ok(hydrated.into_iter().next())
    }

    /// Resolves a catalog item given a provider identifier scoped to its kind.
    pub async fn get_entity_by_external_id(
        &self,
        kind: EntityKind,
        provider: &str,
        external_id: &str,
    ) -> Result<Option<CatalogItem>> {
        let db_kind = DbEntityKind::from(kind);
        let row = entity_external_id::Entity::find()
            .filter(entity_external_id::Column::Provider.eq(provider))
            .filter(entity_external_id::Column::EntityKind.eq(db_kind))
            .filter(entity_external_id::Column::ExternalId.eq(external_id))
            .one(&self.conn)
            .await
            .with_context(|| {
                format!("failed to query external id {provider}:{kind:?}:{external_id}")
            })?;

        let Some(row) = row else {
            return Ok(None);
        };

        self.get_entity(row.entity_id).await
    }

    /// Finds all catalog items associated with a provider identifier regardless of `EntityKind`.
    pub async fn find_entities_by_external_id(
        &self,
        provider: &str,
        external_id: &str,
    ) -> Result<Vec<CatalogItem>> {
        let ext_rows = entity_external_id::Entity::find()
            .filter(entity_external_id::Column::Provider.eq(provider))
            .filter(entity_external_id::Column::ExternalId.eq(external_id))
            .all(&self.conn)
            .await
            .with_context(|| {
                format!("failed to query entities for external id {provider}:{external_id}")
            })?;

        if ext_rows.is_empty() {
            return Ok(Vec::new());
        }

        let ids: Vec<Uuid> = ext_rows.into_iter().map(|r| r.entity_id).collect();
        let base_models = entity::Entity::find()
            .filter(entity::Column::Id.is_in(ids))
            .all(&self.conn)
            .await?;

        hydrate_entities(&self.conn, base_models).await
    }

    /// Lists catalog items in a library, ordered by title and id.
    pub async fn list_entities_in_library(&self, library_id: Uuid) -> Result<Vec<CatalogItem>> {
        let models = entity::Entity::find()
            .filter(entity::Column::LibraryId.eq(library_id))
            .order_by_asc(entity::Column::Title)
            .order_by_asc(entity::Column::Id)
            .all(&self.conn)
            .await
            .with_context(|| format!("failed to list entities in library {library_id}"))?;

        hydrate_entities(&self.conn, models).await
    }

    /// Updates an existing catalog item of the same `EntityKind`. Returns `Ok(false)` if no row
    /// with `(id, kind)` exists.
    pub async fn update_entity(&self, item: &CatalogItem) -> Result<bool> {
        let tx = self.conn.begin().await?;
        let entry = item.entry();
        let kind = item.kind();

        let Some(existing) = entity::Entity::find_by_id(entry.id)
            .filter(entity::Column::Kind.eq(DbEntityKind::from(kind)))
            .one(&tx)
            .await?
        else {
            return Ok(false);
        };

        let mut active: entity::ActiveModel = existing.into();
        active.library_id = Set(entry.library_id);
        active.title = Set(entry.title.clone());
        active.original_title = Set(item.original_title().map(str::to_owned));
        active.original_language = Set(item.original_language().map(str::to_owned));
        active.monitored = Set(entry.monitored);
        active.metadata_json = Set(DbEntityMetadata(entry.metadata.clone()));
        active.updated_at = Set(entry.updated_at);
        active.update(&tx).await?;

        match item {
            CatalogItem::Movie(m) => {
                let d = &m.details;
                let runtime_minutes = d
                    .runtime_minutes
                    .map(i32::try_from)
                    .transpose()
                    .context("movie runtime_minutes exceeds i32::MAX")?;
                let active_movie = movie::ActiveModel {
                    entity_id: Set(entry.id),
                    year: Set(d.year.map(i32::from)),
                    in_cinemas_date: Set(d.in_cinemas_date),
                    digital_release_date: Set(d.digital_release_date),
                    physical_release_date: Set(d.physical_release_date),
                    runtime_minutes: Set(runtime_minutes),
                    certification: Set(d.certification.clone()),
                    studio: Set(d.studio.clone()),
                };
                active_movie.update(&tx).await?;
            }
            CatalogItem::Collection(_) => {
                let active_col = collection::ActiveModel {
                    entity_id: Set(entry.id),
                };
                active_col.update(&tx).await?;
            }
            CatalogItem::Series(_) => {}
        }

        entity_external_id::Entity::delete_many()
            .filter(entity_external_id::Column::EntityId.eq(entry.id))
            .exec(&tx)
            .await?;
        insert_external_ids_in_tx(&tx, entry.id, kind, &entry.external_ids).await?;

        tx.commit().await?;
        Ok(true)
    }

    pub async fn set_entity_monitored(
        &self,
        id: Uuid,
        monitored: bool,
        updated_at: DateTime<Utc>,
    ) -> Result<bool> {
        let Some(existing) = entity::Entity::find_by_id(id).one(&self.conn).await? else {
            return Ok(false);
        };

        let mut active: entity::ActiveModel = existing.into();
        active.monitored = Set(monitored);
        active.updated_at = Set(updated_at);
        active
            .update(&self.conn)
            .await
            .with_context(|| format!("failed to update monitored state on entity {id}"))?;

        Ok(true)
    }

    pub async fn delete_entity(&self, id: Uuid) -> Result<bool> {
        let res = entity::Entity::delete_by_id(id)
            .exec(&self.conn)
            .await
            .with_context(|| format!("failed to delete entity {id}"))?;

        Ok(res.rows_affected > 0)
    }
}
