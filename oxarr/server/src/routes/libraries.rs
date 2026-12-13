use axum::extract::{Form, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Redirect, Response};
use maud::Markup;
use oxarr_core::new_id;
use oxarr_types::{
    CatalogEntry, CatalogItem, Library, LibraryKind, MediaAsset, MediaInfo, Movie, MovieDetails,
    ProviderMediaMetadata, Series, SeriesDetails, User,
};
use serde::Deserialize;
use time::OffsetDateTime;
use uuid::Uuid;

use super::NoticeQueryParams;
use crate::auth::{AdminUser, CurrentUser};
use crate::{ui, AppState};

#[derive(Deserialize)]
pub(crate) struct CreateLibraryForm {
    name: String,
    root_path: String,
    kind: String,
}

#[derive(Deserialize)]
pub(crate) struct SearchQueryParams {
    #[serde(default)]
    q: String,
}

async fn render_libraries(
    state: &AppState,
    user: &User,
    notice: Option<&str>,
    error: Option<&str>,
) -> Markup {
    let libs = state
        .db
        .list_accessible_libraries(user)
        .await
        .unwrap_or_default();
    ui::libraries_page(&libs, user, notice, error)
}

fn validate_library_form(
    form: &CreateLibraryForm,
) -> Result<(String, String, LibraryKind), &'static str> {
    let name = form.name.trim();
    if name.is_empty() {
        return Err("Library name cannot be empty");
    }
    let root_path = form.root_path.trim();
    if root_path.is_empty() {
        return Err("Root folder path cannot be empty");
    }
    let kind = form
        .kind
        .parse::<LibraryKind>()
        .map_err(|_| "Invalid library media type")?;
    Ok((name.to_owned(), root_path.to_owned(), kind))
}

pub(crate) async fn list_libraries(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Query(query): Query<NoticeQueryParams>,
) -> Markup {
    render_libraries(
        &state,
        &user,
        query.notice.as_deref(),
        query.error.as_deref(),
    )
    .await
}

pub(crate) async fn create_library(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Form(form): Form<CreateLibraryForm>,
) -> Response {
    let (name, root_path, kind) = match validate_library_form(&form) {
        Ok(vals) => vals,
        Err(msg) => {
            return (
                StatusCode::BAD_REQUEST,
                render_libraries(&state, &admin, None, Some(msg)).await,
            )
                .into_response();
        }
    };

    let now = OffsetDateTime::now_utc();
    let lib = Library {
        id: new_id(),
        name,
        kind,
        root_path,
        created_at: now,
        updated_at: now,
    };
    if let Err(err) = state.db.insert_library(&lib).await {
        tracing::warn!(error = %err, "failed to create library");
        return (
            StatusCode::BAD_REQUEST,
            render_libraries(
                &state,
                &admin,
                None,
                Some("Could not create library (name or root path may already exist, or type is unsupported)"),
            )
            .await,
        )
            .into_response();
    }

    Redirect::to("/libraries?notice=Library+created").into_response()
}

pub(crate) async fn update_library(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<Uuid>,
    Form(form): Form<CreateLibraryForm>,
) -> Response {
    let Ok(Some(mut existing)) = state.db.get_library(id).await else {
        return (StatusCode::NOT_FOUND, "Library not found").into_response();
    };

    let (name, root_path, kind) = match validate_library_form(&form) {
        Ok(vals) => vals,
        Err(msg) => {
            return (
                StatusCode::BAD_REQUEST,
                render_libraries(&state, &admin, None, Some(msg)).await,
            )
                .into_response();
        }
    };

    existing.name = name;
    existing.root_path = root_path;
    existing.kind = kind;
    existing.updated_at = OffsetDateTime::now_utc();

    if let Err(err) = state.db.update_library(&existing).await {
        tracing::warn!(library_id = %id, error = %err, "failed to update library");
        return (
            StatusCode::BAD_REQUEST,
            render_libraries(
                &state,
                &admin,
                None,
                Some("Could not update library (name or root path may already exist)"),
            )
            .await,
        )
            .into_response();
    }

    Redirect::to("/libraries?notice=Library+updated").into_response()
}

pub(crate) async fn delete_library(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Path(id): Path<Uuid>,
) -> Response {
    match state.db.delete_library(id).await {
        Ok(true) => Redirect::to("/libraries?notice=Library+deleted").into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "Library not found").into_response(),
        Err(err) => {
            tracing::error!(library_id = %id, error = %err, "failed to delete library");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to delete library",
            )
                .into_response()
        }
    }
}

pub(crate) async fn view_library(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
) -> Response {
    let Ok(Some(lib)) = state.db.get_library(id).await else {
        return (StatusCode::NOT_FOUND, "Library not found").into_response();
    };

    if !state
        .db
        .user_can_access_library(user.id, id)
        .await
        .unwrap_or(false)
    {
        return (StatusCode::FORBIDDEN, "Access denied").into_response();
    }

    let entities = state
        .db
        .list_entities_in_library(id)
        .await
        .unwrap_or_default();

    ui::library_media_page(&lib, &entities, &user).into_response()
}

pub(crate) async fn search_library_media(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
    Query(params): Query<SearchQueryParams>,
) -> Response {
    if !state
        .db
        .user_can_access_library(user.id, id)
        .await
        .unwrap_or(false)
    {
        return (StatusCode::FORBIDDEN, "Access denied").into_response();
    }

    let entities = state
        .db
        .list_entities_in_library(id)
        .await
        .unwrap_or_default();

    let query = params.q.trim().to_lowercase();
    let filtered: Vec<CatalogItem> = if query.is_empty() {
        entities
    } else {
        entities
            .into_iter()
            .filter(|e| e.title().to_lowercase().contains(&query))
            .collect()
    };

    ui::media_cards(&filtered).into_response()
}

pub(crate) async fn media_detail_page(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
) -> Response {
    let Ok(Some(entity)) = state.db.get_entity(id).await else {
        return (StatusCode::NOT_FOUND, "Media title not found").into_response();
    };

    let allowed = match entity.library_id() {
        Some(lib_id) => state
            .db
            .user_can_access_library(user.id, lib_id)
            .await
            .unwrap_or(false),
        None => user.is_admin,
    };
    if !allowed {
        return (StatusCode::FORBIDDEN, "Access denied").into_response();
    }

    let assets = state
        .db
        .list_entity_media_assets(id)
        .await
        .unwrap_or_default();

    ui::media_detail_page(&entity, &assets, &user).into_response()
}

pub(crate) async fn scan_library(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Path(id): Path<Uuid>,
) -> Response {
    let Ok(Some(lib)) = state.db.get_library(id).await else {
        return Html("<button class='btn'>Scan Failed (Not Found)</button>".to_owned())
            .into_response();
    };

    let mut stream = state.scanner.scan_directory(&lib.root_path);
    let db = state.db.clone();
    let aggregator = state.aggregator.clone();
    let lib_kind = lib.kind;

    tokio::spawn(async move {
        while let Some(scanned) = stream.recv().await {
            let entity_id = new_id();
            let entity_kind = lib_kind.primary_entity_kind();
            let agg = match aggregator
                .resolve_and_aggregate(&scanned.parsed.title, scanned.parsed.year, entity_kind)
                .await
            {
                Ok(meta) => meta,
                Err(err) => {
                    tracing::warn!(
                        path = %scanned.path.display(),
                        title = %scanned.parsed.title,
                        error = %err,
                        "metadata lookup failed during library scan"
                    );
                    None
                }
            };

            let now = OffsetDateTime::now_utc();
            let make_entry = |title, external_ids, metadata| CatalogEntry {
                id: entity_id,
                library_id: Some(id),
                title,
                monitored: true,
                external_ids,
                metadata,
                created_at: now,
                updated_at: now,
            };

            let item = match (lib_kind, agg) {
                (LibraryKind::Movie, Some(ProviderMediaMetadata::Movie(meta))) => {
                    CatalogItem::Movie(Movie {
                        entry: make_entry(meta.title, meta.external_ids, meta.metadata),
                        details: meta.details,
                    })
                }
                (LibraryKind::Series, Some(ProviderMediaMetadata::Series(meta))) => {
                    CatalogItem::Series(Series {
                        entry: make_entry(meta.title, meta.external_ids, meta.metadata),
                        details: meta.details,
                    })
                }
                (LibraryKind::Movie, _) => CatalogItem::Movie(Movie {
                    entry: make_entry(
                        scanned.parsed.title,
                        std::collections::BTreeMap::new(),
                        oxarr_types::EntityMetadata::default(),
                    ),
                    details: MovieDetails {
                        year: scanned.parsed.year,
                        ..MovieDetails::default()
                    },
                }),
                (LibraryKind::Series, _) => CatalogItem::Series(Series {
                    entry: make_entry(
                        scanned.parsed.title,
                        std::collections::BTreeMap::new(),
                        oxarr_types::EntityMetadata::default(),
                    ),
                    details: SeriesDetails {
                        year: scanned.parsed.year,
                        ..SeriesDetails::default()
                    },
                }),
            };

            if let Err(err) = db.insert_entity(&item).await {
                tracing::warn!(
                    library_id = %id,
                    path = %scanned.path.display(),
                    error = %err,
                    "failed to persist scanned catalog entity"
                );
                continue;
            }

            let asset = MediaAsset {
                id: new_id(),
                entity_ids: vec![entity_id],
                path: scanned.path.to_string_lossy().to_string(),
                size_bytes: scanned.size_bytes,
                hash_blake3: scanned.hash_blake3,
                matched_classifier_ids: Vec::new(),
                quality_score: None,
                media_info: scanned.probe.map(MediaInfo::from),
                imported_at: OffsetDateTime::now_utc(),
            };
            if let Err(err) = db.insert_media_asset(&asset).await {
                tracing::warn!(
                    library_id = %id,
                    entity_id = %entity_id,
                    path = %asset.path,
                    error = %err,
                    "failed to persist scanned media asset"
                );
            }
        }
    });

    Html(
        "<span class='badge' style='color: var(--success); border-color: var(--success);'>Scanning in background...</span>"
            .to_owned(),
    )
    .into_response()
}
