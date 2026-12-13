use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use maud::Markup;
use oxarr_core::new_id;
use serde::Deserialize;
use time::OffsetDateTime;
use tower_sessions::Session;

use crate::auth::{self, AuthAccount, Credentials, CurrentUser, OxarrAuthSession};
use crate::{ui, AppState};

#[derive(Deserialize)]
pub(crate) struct SetupForm {
    username: String,
    password: String,
    confirm_password: String,
}

#[derive(Deserialize)]
pub(crate) struct LoginForm {
    username: String,
    password: String,
    #[serde(default)]
    next: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ChangePasswordForm {
    current_password: String,
    new_password: String,
    confirm_password: String,
}

#[derive(Deserialize)]
pub(crate) struct LoginQueryParams {
    #[serde(default)]
    next: Option<String>,
}

pub(crate) async fn setup_page(State(state): State<AppState>) -> Response {
    if state.db.count_users().await.unwrap_or(0) > 0 {
        return Redirect::to("/login").into_response();
    }
    ui::setup_page(None).into_response()
}

pub(crate) async fn setup_submit(
    State(state): State<AppState>,
    auth_session: OxarrAuthSession,
    Form(form): Form<SetupForm>,
) -> Response {
    if state.db.count_users().await.unwrap_or(0) > 0 {
        return Redirect::to("/login").into_response();
    }

    let username = match oxarr_core::auth::validate_username(&form.username) {
        Ok(u) => u,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                ui::setup_page(Some(&err.to_string())),
            )
                .into_response();
        }
    };

    if let Err(err) = oxarr_core::auth::validate_password(&form.password) {
        return (
            StatusCode::BAD_REQUEST,
            ui::setup_page(Some(&err.to_string())),
        )
            .into_response();
    }

    if form.password != form.confirm_password {
        return (
            StatusCode::BAD_REQUEST,
            ui::setup_page(Some("Passwords do not match")),
        )
            .into_response();
    }

    let Ok(password_hash) = auth::hash_password_blocking(form.password).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ui::setup_page(Some("Failed to hash password")),
        )
            .into_response();
    };

    match state
        .db
        .create_initial_admin(
            new_id(),
            &username,
            &password_hash,
            OffsetDateTime::now_utc(),
        )
        .await
    {
        Ok(Some(user)) => {
            let account = AuthAccount {
                user,
                password_hash,
            };
            if auth_session.login(&account).await.is_err() {
                return Redirect::to("/login").into_response();
            }
            Redirect::to("/libraries").into_response()
        }
        Ok(None) => Redirect::to("/login").into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ui::setup_page(Some("Failed to create administrator account")),
        )
            .into_response(),
    }
}

pub(crate) async fn login_page(
    State(state): State<AppState>,
    auth_session: OxarrAuthSession,
    Query(query): Query<LoginQueryParams>,
) -> Response {
    if state.db.count_users().await.unwrap_or(0) == 0 {
        return Redirect::to("/setup").into_response();
    }

    let safe_next = query
        .next
        .as_deref()
        .filter(|n| auth::sanitize_next_url(Some(n)) == *n);

    if auth_session.user().await.is_some() {
        return Redirect::to(safe_next.unwrap_or("/libraries")).into_response();
    }

    ui::login_page(None, safe_next).into_response()
}

pub(crate) async fn login_submit(
    State(state): State<AppState>,
    auth_session: OxarrAuthSession,
    Form(form): Form<LoginForm>,
) -> Response {
    if state.db.count_users().await.unwrap_or(0) == 0 {
        return Redirect::to("/setup").into_response();
    }

    let safe_next = form
        .next
        .as_deref()
        .filter(|n| auth::sanitize_next_url(Some(n)) == *n);

    let creds = Credentials {
        username: form.username,
        password: form.password,
    };

    match auth_session.authenticate(creds).await {
        Ok(Some(account)) => {
            if auth_session.login(&account).await.is_err() {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ui::login_page(Some("Failed to establish session"), safe_next),
                )
                    .into_response();
            }
            Redirect::to(auth::sanitize_next_url(safe_next)).into_response()
        }
        Ok(None) => (
            StatusCode::UNAUTHORIZED,
            ui::login_page(Some("Invalid username or password"), safe_next),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ui::login_page(Some("Authentication error"), safe_next),
        )
            .into_response(),
    }
}

pub(crate) async fn logout_submit(auth_session: OxarrAuthSession) -> Response {
    let _ = auth_session.logout().await;
    Redirect::to("/login").into_response()
}

pub(crate) async fn account_page(CurrentUser(user): CurrentUser) -> Markup {
    ui::account_page(&user, None, None)
}

pub(crate) async fn change_own_password(
    State(state): State<AppState>,
    session: Session,
    auth_session: OxarrAuthSession,
    Form(form): Form<ChangePasswordForm>,
) -> Response {
    let Some(current_account) = auth_session.user().await else {
        return (StatusCode::UNAUTHORIZED, "Authentication required").into_response();
    };
    let user = current_account.user;

    if !auth::verify_password_blocking(form.current_password, current_account.password_hash)
        .await
        .unwrap_or(false)
    {
        return (
            StatusCode::BAD_REQUEST,
            ui::account_page(&user, None, Some("Current password is incorrect")),
        )
            .into_response();
    }

    if let Err(err) = oxarr_core::auth::validate_password(&form.new_password) {
        return (
            StatusCode::BAD_REQUEST,
            ui::account_page(&user, None, Some(&err.to_string())),
        )
            .into_response();
    }

    if form.new_password != form.confirm_password {
        return (
            StatusCode::BAD_REQUEST,
            ui::account_page(&user, None, Some("New passwords do not match")),
        )
            .into_response();
    }

    let Ok(new_hash) = auth::hash_password_blocking(form.new_password).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ui::account_page(&user, None, Some("Failed to hash new password")),
        )
            .into_response();
    };

    if !state
        .db
        .update_user_password(user.id, &new_hash, OffsetDateTime::now_utc())
        .await
        .unwrap_or(false)
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ui::account_page(&user, None, Some("Failed to update password")),
        )
            .into_response();
    }

    // Rotate this session's ID and update its stored auth_hash; other sessions holding
    // the previous auth_hash are automatically invalidated by `axum-login`.
    let _ = session.cycle_id().await;
    let updated_account = AuthAccount {
        user: user.clone(),
        password_hash: new_hash,
    };
    let _ = auth_session.login(&updated_account).await;

    ui::account_page(&user, Some("Password updated"), None).into_response()
}
