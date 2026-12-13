use axum::extract::{Form, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use maud::Markup;
use oxarr_core::new_id;
use oxarr_types::User;
use serde::Deserialize;
use time::OffsetDateTime;
use uuid::Uuid;

use super::NoticeQueryParams;
use crate::auth::{self, AdminUser};
use crate::{ui, AppState};

#[derive(Deserialize)]
pub(crate) struct CreateUserForm {
    username: String,
    password: String,
    #[serde(default)]
    is_admin: bool,
}

#[derive(Deserialize)]
pub(crate) struct ResetPasswordForm {
    password: String,
}

async fn render_settings(
    state: &AppState,
    admin: &User,
    notice: Option<&str>,
    error: Option<&str>,
) -> Markup {
    let users = state.db.list_users().await.unwrap_or_default();
    let libraries = state.db.list_libraries().await.unwrap_or_default();

    let mut users_with_libs = Vec::with_capacity(users.len());
    for u in users {
        let libs = if u.is_admin {
            Vec::new()
        } else {
            state.db.list_user_libraries(u.id).await.unwrap_or_default()
        };
        users_with_libs.push((u, libs));
    }

    ui::settings_page(&users_with_libs, &libraries, admin, notice, error)
}

pub(crate) async fn settings_page(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Query(query): Query<NoticeQueryParams>,
) -> Markup {
    render_settings(
        &state,
        &admin,
        query.notice.as_deref(),
        query.error.as_deref(),
    )
    .await
}

pub(crate) async fn create_user(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Form(form): Form<CreateUserForm>,
) -> Response {
    let username = match oxarr_core::auth::validate_username(&form.username) {
        Ok(u) => u,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                render_settings(&state, &admin, None, Some(&err.to_string())).await,
            )
                .into_response();
        }
    };

    if let Err(err) = oxarr_core::auth::validate_password(&form.password) {
        return (
            StatusCode::BAD_REQUEST,
            render_settings(&state, &admin, None, Some(&err.to_string())).await,
        )
            .into_response();
    }

    let Ok(password_hash) = auth::hash_password_blocking(form.password).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            render_settings(&state, &admin, None, Some("Failed to hash password")).await,
        )
            .into_response();
    };

    if state
        .db
        .insert_user(
            new_id(),
            &username,
            &password_hash,
            form.is_admin,
            OffsetDateTime::now_utc(),
        )
        .await
        .is_err()
    {
        return (
            StatusCode::BAD_REQUEST,
            render_settings(
                &state,
                &admin,
                None,
                Some("Could not create user (username may already exist)"),
            )
            .await,
        )
            .into_response();
    }

    Redirect::to("/settings?notice=User+created").into_response()
}

pub(crate) async fn update_user_libraries(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Path(id): Path<Uuid>,
    body: String,
) -> Response {
    let Ok(library_ids) = auth::parse_library_ids_form(&body) else {
        return (StatusCode::BAD_REQUEST, "Invalid library ID").into_response();
    };

    let Ok(Some(_)) = state.db.get_user(id).await else {
        return (StatusCode::NOT_FOUND, "User not found").into_response();
    };

    if state.db.set_user_libraries(id, &library_ids).await.is_err() {
        return (StatusCode::BAD_REQUEST, "Failed to update library access").into_response();
    }

    Redirect::to("/settings?notice=Library+access+updated").into_response()
}

pub(crate) async fn admin_reset_user_password(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<Uuid>,
    Form(form): Form<ResetPasswordForm>,
) -> Response {
    if let Err(err) = oxarr_core::auth::validate_password(&form.password) {
        return (
            StatusCode::BAD_REQUEST,
            render_settings(&state, &admin, None, Some(&err.to_string())).await,
        )
            .into_response();
    }

    let Ok(password_hash) = auth::hash_password_blocking(form.password).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            render_settings(&state, &admin, None, Some("Failed to hash password")).await,
        )
            .into_response();
    };

    match state
        .db
        .update_user_password(id, &password_hash, OffsetDateTime::now_utc())
        .await
    {
        Ok(true) => Redirect::to("/settings?notice=Password+updated").into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "User not found").into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update password",
        )
            .into_response(),
    }
}

pub(crate) async fn delete_user(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<Uuid>,
) -> Response {
    if id == admin.id {
        return (
            StatusCode::BAD_REQUEST,
            render_settings(
                &state,
                &admin,
                None,
                Some("You cannot delete your own account"),
            )
            .await,
        )
            .into_response();
    }

    let Ok(Some(target)) = state.db.get_user(id).await else {
        return (StatusCode::NOT_FOUND, "User not found").into_response();
    };

    if target.is_admin && state.db.count_admins().await.unwrap_or(0) <= 1 {
        return (
            StatusCode::BAD_REQUEST,
            render_settings(
                &state,
                &admin,
                None,
                Some("Cannot delete the last administrator account"),
            )
            .await,
        )
            .into_response();
    }

    if let Err(err) = state.db.delete_user(id).await {
        tracing::error!(user_id = %id, error = %err, "failed to delete user");
        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete user").into_response();
    }
    Redirect::to("/settings?notice=User+deleted").into_response()
}
