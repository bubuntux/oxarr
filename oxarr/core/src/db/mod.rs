mod assets;
mod classifiers;
mod collections;
mod entities;
mod libraries;
mod models;
mod sessions;
mod users;

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context, Result};
use oxarr_migration::{Migrator, MigratorTrait};
use sea_orm::sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous,
};
use sea_orm::{DatabaseConnection, SqlxSqliteConnector};
use uuid::Uuid;

#[derive(Clone)]
pub struct Database {
    conn: DatabaseConnection,
}

impl Database {
    /// Opens a file-backed SQLite pool in WAL mode and runs embedded SeaORM migrations.
    /// Creates any missing parent directories for file-backed SQLite URLs.
    pub async fn connect(database_url: &str) -> Result<Self> {
        ensure_sqlite_parent_dir(database_url)?;

        let connect_options = base_connect_options(database_url)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal);

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(connect_options)
            .await
            .with_context(|| format!("failed to connect to SQLite database '{database_url}'"))?;

        let conn = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool);
        let db = Self { conn };
        db.run_migrations().await?;
        Ok(db)
    }

    /// Opens a single-connection in-memory SQLite database and runs embedded SeaORM migrations.
    pub async fn connect_in_memory() -> Result<Self> {
        let connect_options = base_connect_options("sqlite::memory:")?;

        // Keep a single non-expiring connection so the `:memory:` database persists for the pool's lifetime.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(connect_options)
            .await
            .context("failed to open in-memory SQLite database")?;

        let conn = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool);
        let db = Self { conn };
        db.run_migrations().await?;
        Ok(db)
    }

    pub fn conn(&self) -> &DatabaseConnection {
        &self.conn
    }

    pub async fn run_migrations(&self) -> Result<()> {
        Migrator::up(&self.conn, None)
            .await
            .context("failed to run embedded SeaORM migrations")?;
        Ok(())
    }
}

fn ensure_sqlite_parent_dir(database_url: &str) -> Result<()> {
    let without_scheme = database_url
        .strip_prefix("sqlite://")
        .or_else(|| database_url.strip_prefix("sqlite:"))
        .unwrap_or(database_url);
    let path_part = without_scheme
        .split_once('?')
        .map_or(without_scheme, |(path, _)| path);

    if path_part.is_empty() || path_part == ":memory:" {
        return Ok(());
    }

    if let Some(parent) = Path::new(path_part).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!(
                    "failed to create parent directory '{}' for SQLite database",
                    parent.display()
                )
            })?;
        }
    }

    Ok(())
}

fn base_connect_options(database_url: &str) -> Result<SqliteConnectOptions> {
    SqliteConnectOptions::from_str(database_url)
        .with_context(|| format!("invalid SQLite connection URL '{database_url}'"))
        .map(|opts| {
            opts.foreign_keys(true)
                .busy_timeout(Duration::from_secs(5))
                .pragma("recursive_triggers", "ON")
                .pragma("temp_store", "MEMORY")
                .pragma("cache_size", "-16384")
        })
}

/// Generates a new time-ordered `UUIDv7` identifier for catalog records.
pub fn new_id() -> Uuid {
    Uuid::now_v7()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use oxarr_types::{
        CatalogEntry, CatalogItem, Classifier, ClassifierCondition, ClassifierRule, Collection,
        EntityKind, EntityMetadata, Library, LibraryKind, MatchMode, MediaAsset, MediaInfo,
        MediaStream, MediaStreamKind, Movie, MovieDetails, TextField, TextMatch,
    };
    use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};
    use time::{Date, Month, OffsetDateTime};

    use super::*;

    fn sample_timestamp() -> OffsetDateTime {
        let now = OffsetDateTime::now_utc();
        now.replace_nanosecond((now.nanosecond() / 1_000_000) * 1_000_000)
            .expect("truncate subsecs")
    }

    fn sample_entry(id: Uuid, title: &str, now: OffsetDateTime) -> CatalogEntry {
        CatalogEntry {
            id,
            library_id: None,
            title: title.to_owned(),
            monitored: true,
            external_ids: BTreeMap::new(),
            metadata: EntityMetadata::default(),
            created_at: now,
            updated_at: now,
        }
    }

    fn sample_movie(id: Uuid, title: &str, year: Option<u16>, now: OffsetDateTime) -> Movie {
        Movie {
            entry: sample_entry(id, title, now),
            details: MovieDetails {
                year,
                ..MovieDetails::default()
            },
        }
    }

    #[tokio::test]
    async fn file_backed_connect_enables_wal_foreign_keys_and_recursive_triggers() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let db_path = temp_dir.path().join("nested/state/oxarr.db");
        let db_url = format!("sqlite://{}", db_path.display());

        let db = Database::connect(&db_url).await.expect("connect file db");
        assert!(db_path.exists());

        let journal_row = db
            .conn()
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Sqlite,
                "PRAGMA journal_mode;",
            ))
            .await
            .unwrap()
            .unwrap();
        let journal_mode: String = journal_row.try_get_by_index(0).unwrap();
        assert_eq!(journal_mode.to_lowercase(), "wal");

        let fk_row = db
            .conn()
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Sqlite,
                "PRAGMA foreign_keys;",
            ))
            .await
            .unwrap()
            .unwrap();
        let foreign_keys: i64 = fk_row.try_get_by_index(0).unwrap();
        assert_eq!(foreign_keys, 1);

        let rt_row = db
            .conn()
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Sqlite,
                "PRAGMA recursive_triggers;",
            ))
            .await
            .unwrap()
            .unwrap();
        let recursive_triggers: i64 = rt_row.try_get_by_index(0).unwrap();
        assert_eq!(recursive_triggers, 1);
    }

    #[tokio::test]
    async fn movies_collections_and_asset_cascades() {
        let db = Database::connect_in_memory()
            .await
            .expect("connect memory db");
        let now = sample_timestamp();

        let classifier_2160p = Classifier {
            id: new_id(),
            name: "2160p".to_owned(),
            rules: vec![ClassifierRule {
                condition: ClassifierCondition::Text {
                    field: TextField::ReleaseTitle,
                    matcher: TextMatch::Regex(r"\b(2160p|4k|uhd)\b".to_owned()),
                },
                negate: false,
            }],
            match_mode: MatchMode::All,
            created_at: now,
            updated_at: now,
        };
        db.insert_classifier(&classifier_2160p).await.unwrap();

        let movie_lib = Library {
            id: new_id(),
            name: "Movies".to_owned(),
            kind: LibraryKind::Movie,
            root_path: "/media/movies".to_owned(),
            created_at: now,
            updated_at: now,
        };
        db.insert_library(&movie_lib).await.unwrap();

        let collection_id = new_id();
        let mut matrix_collection = Collection {
            entry: sample_entry(collection_id, "The Matrix Collection", now),
        };
        matrix_collection.entry.library_id = Some(movie_lib.id);
        matrix_collection.entry.external_ids =
            BTreeMap::from([("tmdb".to_owned(), "2344".to_owned())]);

        let matrix_1_id = new_id();
        let mut matrix_1 = sample_movie(matrix_1_id, "The Matrix", Some(1999), now);
        matrix_1.entry.library_id = Some(movie_lib.id);
        matrix_1.details.original_language = Some("en".to_owned());
        matrix_1.details.in_cinemas_date = Date::from_calendar_date(1999, Month::March, 31).ok();
        matrix_1.details.physical_release_date =
            Date::from_calendar_date(1999, Month::September, 21).ok();
        matrix_1.details.runtime_minutes = Some(136);
        matrix_1.details.certification = Some("R".to_owned());
        matrix_1.details.studio = Some("Warner Bros.".to_owned());
        matrix_1.entry.metadata.genres = vec!["Sci-Fi".to_owned(), "Action".to_owned()];
        matrix_1.entry.external_ids = BTreeMap::from([
            ("tmdb".to_owned(), "603".to_owned()),
            ("imdb".to_owned(), "tt0133093".to_owned()),
        ]);

        let matrix_2_id = new_id();
        let mut matrix_2 = sample_movie(matrix_2_id, "The Matrix Reloaded", Some(2003), now);
        matrix_2.entry.library_id = Some(movie_lib.id);
        matrix_2.details.in_cinemas_date = Date::from_calendar_date(2003, Month::May, 15).ok();

        let standalone_id = new_id();
        let mut standalone = sample_movie(standalone_id, "Inception", Some(2010), now);
        standalone.entry.library_id = Some(movie_lib.id);

        db.insert_entities_batch(&[
            CatalogItem::from(matrix_collection.clone()),
            CatalogItem::from(matrix_2.clone()),
            CatalogItem::from(matrix_1.clone()),
            CatalogItem::from(standalone),
        ])
        .await
        .expect("insert collection and movies");

        assert_eq!(
            db.get_entity_by_external_id(EntityKind::Movie, "imdb", "tt0133093")
                .await
                .unwrap()
                .map(|e| e.id()),
            Some(matrix_1_id)
        );

        // Typed FK check on collection_movies: adding a Collection as a movie_id must fail
        assert!(db
            .add_movie_to_collection(collection_id, collection_id)
            .await
            .is_err());

        db.add_movie_to_collection(collection_id, matrix_2_id)
            .await
            .unwrap();
        db.add_movie_to_collection(collection_id, matrix_1_id)
            .await
            .unwrap();
        db.add_movie_to_collection(collection_id, matrix_1_id)
            .await
            .unwrap();

        let col_movies = db.list_collection_movies(collection_id).await.unwrap();
        assert_eq!(
            col_movies.iter().map(|m| m.entry.id).collect::<Vec<_>>(),
            vec![matrix_1_id, matrix_2_id],
            "collection movies must sort chronologically"
        );
        assert_eq!(
            db.list_movie_collections(matrix_1_id).await.unwrap(),
            vec![matrix_collection]
        );

        // Deleting a Collection preserves its Movies
        assert!(db.delete_entity(collection_id).await.unwrap());
        assert!(db.get_entity(matrix_1_id).await.unwrap().is_some());

        // M:N MediaAsset: shared across two entities survives deleting the first, and auto-cleans on the last
        let asset = MediaAsset {
            id: new_id(),
            entity_ids: vec![matrix_1_id, matrix_2_id],
            path: "/media/movies/The Matrix Double Feature.mkv".to_owned(),
            size_bytes: 42_000_000_000,
            hash_blake3: Some(
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
            ),
            matched_classifier_ids: vec![classifier_2160p.id],
            quality_score: Some(5500),
            media_info: Some(MediaInfo {
                container: Some("matroska".to_owned()),
                duration_ms: Some(16_440_000),
                bit_rate: None,
                streams: vec![MediaStream {
                    index: 0,
                    codec: Some("hevc".to_owned()),
                    language: Some("eng".to_owned()),
                    title: None,
                    is_default: true,
                    is_forced: false,
                    kind: MediaStreamKind::Video {
                        width: Some(3840),
                        height: Some(2160),
                        frame_rate: Some("24/1".to_owned()),
                        pix_fmt: Some("yuv420p10le".to_owned()),
                        color_transfer: None,
                        color_primaries: None,
                        bit_rate: None,
                    },
                }],
                chapters: Vec::new(),
            }),
            imported_at: now,
        };
        db.insert_media_asset(&asset).await.unwrap();
        assert_eq!(
            db.get_media_asset(asset.id).await.unwrap(),
            Some(asset.clone())
        );

        // Deleting matrix_1 keeps shared asset alive for matrix_2
        assert!(db.delete_entity(matrix_1_id).await.unwrap());
        let surviving_asset = db.get_media_asset(asset.id).await.unwrap().unwrap();
        assert_eq!(surviving_asset.entity_ids, vec![matrix_2_id]);

        // Deleting matrix_2 removes the last link and triggers orphan cleanup of the asset
        assert!(db.delete_entity(matrix_2_id).await.unwrap());
        assert!(db.get_media_asset(asset.id).await.unwrap().is_none());

        // Migration rollback (`down`) also executes cleanly
        Migrator::down(db.conn(), None)
            .await
            .expect("migrator down");
    }

    #[tokio::test]
    async fn enforces_scoped_external_ids() {
        let db = Database::connect_in_memory()
            .await
            .expect("connect memory db");
        let now = sample_timestamp();

        let mut movie_1 = sample_movie(new_id(), "The Matrix", Some(1999), now);
        movie_1.entry.external_ids = BTreeMap::from([("tmdb".to_owned(), "603".to_owned())]);
        let movie_1_item = CatalogItem::from(movie_1);
        db.insert_entity(&movie_1_item)
            .await
            .expect("insert first movie");

        // Same TMDB integer ID ("603") on Collection must succeed (separate namespace per entity_kind)
        let mut collection_603 = Collection {
            entry: sample_entry(new_id(), "Collection 603", now),
        };
        collection_603.entry.external_ids = BTreeMap::from([("tmdb".to_owned(), "603".to_owned())]);
        db.insert_entity(&CatalogItem::from(collection_603))
            .await
            .expect("collection tmdb:603 coexists with movie tmdb:603");

        assert_eq!(
            db.find_entities_by_external_id("tmdb", "603")
                .await
                .unwrap()
                .len(),
            2
        );

        // Duplicate (entity_kind = movie, provider = tmdb, external_id = 603) must fail and roll back
        let mut duplicate_movie_ext = movie_1_item;
        duplicate_movie_ext.entry_mut().id = new_id();
        duplicate_movie_ext.entry_mut().title = "The Matrix Duplicate".to_owned();
        assert!(db.insert_entity(&duplicate_movie_ext).await.is_err());
        assert!(db
            .get_entity(duplicate_movie_ext.id())
            .await
            .expect("rolled back entity lookup")
            .is_none());
    }

    #[tokio::test]
    async fn user_management_and_library_access_control() {
        let db = Database::connect_in_memory()
            .await
            .expect("connect memory db");
        let now = sample_timestamp();

        let admin = db
            .insert_user(new_id(), "admin", "argon2_hash_admin", true, now)
            .await
            .unwrap();
        let user = db
            .insert_user(new_id(), "alice", "argon2_hash_alice", false, now)
            .await
            .unwrap();

        let lib_movies = Library {
            id: new_id(),
            name: "Movies".to_owned(),
            kind: LibraryKind::Movie,
            root_path: "/media/movies".to_owned(),
            created_at: now,
            updated_at: now,
        };
        let lib_kids = Library {
            id: new_id(),
            name: "Kids".to_owned(),
            kind: LibraryKind::Movie,
            root_path: "/media/kids".to_owned(),
            created_at: now,
            updated_at: now,
        };
        db.insert_library(&lib_movies).await.unwrap();
        db.insert_library(&lib_kids).await.unwrap();

        // Admin has universal access
        assert!(db
            .user_can_access_library(admin.id, lib_movies.id)
            .await
            .unwrap());
        assert!(db
            .user_can_access_library(admin.id, lib_kids.id)
            .await
            .unwrap());

        // Regular user has no access by default
        assert!(!db
            .user_can_access_library(user.id, lib_movies.id)
            .await
            .unwrap());
        assert!(!db
            .user_can_access_library(user.id, lib_kids.id)
            .await
            .unwrap());

        // Grant access to Kids only
        db.grant_library_access(user.id, lib_kids.id).await.unwrap();
        assert!(!db
            .user_can_access_library(user.id, lib_movies.id)
            .await
            .unwrap());
        assert!(db
            .user_can_access_library(user.id, lib_kids.id)
            .await
            .unwrap());

        assert_eq!(
            db.list_user_libraries(user.id).await.unwrap(),
            vec![lib_kids.id]
        );

        // Revoke access
        assert!(db
            .revoke_library_access(user.id, lib_kids.id)
            .await
            .unwrap());
        assert!(!db
            .user_can_access_library(user.id, lib_kids.id)
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn initial_admin_and_session_lifecycle() {
        let db = Database::connect_in_memory()
            .await
            .expect("connect memory db");
        let now = sample_timestamp();

        assert_eq!(db.count_users().await.unwrap(), 0);
        assert_eq!(db.count_admins().await.unwrap(), 0);

        let admin = db
            .create_initial_admin(new_id(), "admin", "hash1", now)
            .await
            .unwrap()
            .expect("initial admin should be created when users table is empty");
        assert!(admin.is_admin);
        assert_eq!(db.count_users().await.unwrap(), 1);
        assert_eq!(db.count_admins().await.unwrap(), 1);

        // Subsequent create_initial_admin must fail cleanly once any user exists
        let second = db
            .create_initial_admin(new_id(), "admin2", "hash2", now)
            .await
            .unwrap();
        assert!(second.is_none());

        let (fetched_user, fetched_hash) = db
            .get_user_with_password_hash(admin.id)
            .await
            .unwrap()
            .expect("user by id with password hash");
        assert_eq!(fetched_user.id, admin.id);
        assert_eq!(fetched_hash, "hash1");

        // Sessions: insert, conflict check, upsert, load, expire, delete
        let now_unix = now.unix_timestamp();
        assert!(db
            .insert_session("sess-1", r#"{"a":1}"#, now_unix + 3600)
            .await
            .unwrap());
        assert!(!db
            .insert_session("sess-1", r#"{"a":2}"#, now_unix + 3600)
            .await
            .unwrap());
        assert_eq!(
            db.get_session("sess-1", now_unix).await.unwrap().as_deref(),
            Some(r#"{"a":1}"#)
        );

        db.upsert_session("sess-1", r#"{"a":3}"#, now_unix + 7200)
            .await
            .unwrap();
        assert_eq!(
            db.get_session("sess-1", now_unix).await.unwrap().as_deref(),
            Some(r#"{"a":3}"#)
        );

        db.insert_session("sess-expired", r#"{"old":true}"#, now_unix - 10)
            .await
            .unwrap();
        assert_eq!(
            db.get_session("sess-expired", now_unix).await.unwrap(),
            None
        );

        let pruned = db.delete_expired_sessions(now_unix).await.unwrap();
        assert_eq!(pruned, 1);

        assert!(db.delete_session("sess-1").await.unwrap());
        assert!(!db.delete_session("sess-1").await.unwrap());
        assert_eq!(db.get_session("sess-1", now_unix).await.unwrap(), None);

        // Password update & delete user
        assert!(db
            .update_user_password(admin.id, "hash_updated", now)
            .await
            .unwrap());
        let (_, stored_hash) = db.get_user_by_username("admin").await.unwrap().unwrap();
        assert_eq!(stored_hash, "hash_updated");

        assert!(db.delete_user(admin.id).await.unwrap());
        assert_eq!(db.count_users().await.unwrap(), 0);
        assert!(db
            .get_user_with_password_hash(admin.id)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn set_user_libraries_and_list_accessible_libraries() {
        let db = Database::connect_in_memory()
            .await
            .expect("connect memory db");
        let now = sample_timestamp();

        let admin = db
            .insert_user(new_id(), "admin", "h1", true, now)
            .await
            .unwrap();
        let alice = db
            .insert_user(new_id(), "alice", "h2", false, now)
            .await
            .unwrap();

        let lib_a = Library {
            id: new_id(),
            name: "Alpha".to_owned(),
            kind: LibraryKind::Movie,
            root_path: "/media/alpha".to_owned(),
            created_at: now,
            updated_at: now,
        };
        let lib_b = Library {
            id: new_id(),
            name: "Beta".to_owned(),
            kind: LibraryKind::Movie,
            root_path: "/media/beta".to_owned(),
            created_at: now,
            updated_at: now,
        };
        db.insert_library(&lib_a).await.unwrap();
        db.insert_library(&lib_b).await.unwrap();

        assert_eq!(db.list_accessible_libraries(&admin).await.unwrap().len(), 2);
        assert!(db
            .list_accessible_libraries(&alice)
            .await
            .unwrap()
            .is_empty());

        db.set_user_libraries(alice.id, &[lib_b.id, lib_b.id])
            .await
            .unwrap();
        let alice_libs = db.list_accessible_libraries(&alice).await.unwrap();
        assert_eq!(
            alice_libs.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![lib_b.id]
        );

        // Replacing with lib_a removes lib_b
        db.set_user_libraries(alice.id, &[lib_a.id]).await.unwrap();
        let alice_libs = db.list_accessible_libraries(&alice).await.unwrap();
        assert_eq!(
            alice_libs.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![lib_a.id]
        );

        // Clearing all access
        db.set_user_libraries(alice.id, &[]).await.unwrap();
        assert!(db
            .list_accessible_libraries(&alice)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn update_and_cascade_delete_non_empty_library() {
        let db = Database::connect_in_memory()
            .await
            .expect("connect memory db");
        let now = sample_timestamp();

        let mut lib = Library {
            id: new_id(),
            name: "Movies".to_owned(),
            kind: LibraryKind::Movie,
            root_path: "/media/movies".to_owned(),
            created_at: now,
            updated_at: now,
        };
        db.insert_library(&lib).await.unwrap();

        lib.name = "4K Movies".to_owned();
        lib.root_path = "/media/movies-4k".to_owned();
        assert!(db.update_library(&lib).await.unwrap());
        let fetched = db.get_library(lib.id).await.unwrap().unwrap();
        assert_eq!(fetched.name, "4K Movies");
        assert_eq!(fetched.root_path, "/media/movies-4k");

        let mut movie = sample_movie(new_id(), "Dune", Some(2021), now);
        movie.entry.library_id = Some(lib.id);
        let movie_id = movie.entry.id;
        db.insert_entity(&CatalogItem::from(movie)).await.unwrap();

        let asset = MediaAsset {
            id: new_id(),
            entity_ids: vec![movie_id],
            path: "/media/movies-4k/Dune.2021.mkv".to_owned(),
            size_bytes: 1_000_000,
            hash_blake3: None,
            matched_classifier_ids: Vec::new(),
            quality_score: None,
            media_info: None,
            imported_at: now,
        };
        db.insert_media_asset(&asset).await.unwrap();

        let alice = db
            .insert_user(new_id(), "alice", "h", false, now)
            .await
            .unwrap();
        db.grant_library_access(alice.id, lib.id).await.unwrap();

        assert!(db.delete_library(lib.id).await.unwrap());
        assert!(db.get_library(lib.id).await.unwrap().is_none());
        assert!(db.get_entity(movie_id).await.unwrap().is_none());
        assert!(db.get_media_asset(asset.id).await.unwrap().is_none());
        assert!(db.list_user_libraries(alice.id).await.unwrap().is_empty());
    }
}
