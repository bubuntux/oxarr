pub mod auth;
pub mod routes;
pub mod ui;

use std::io::IsTerminal;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::response::Redirect;
use axum::routing::{get, post};
use axum::Router;
use oxarr_core::{Database, LibraryScanner, MetadataAggregator, TmdbProvider, TvMazeProvider};
use tower_http::trace::TraceLayer;
use tower_sessions::session_store::ExpiredDeletion;
use tracing_subscriber::EnvFilter;

use crate::auth::SeaOrmSessionStore;

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) db: Database,
    pub(crate) scanner: Arc<LibraryScanner>,
    pub(crate) aggregator: Arc<MetadataAggregator>,
}

pub(crate) fn build_app_with_store(state: AppState) -> (Router, SeaOrmSessionStore) {
    let (auth_layer, session_store) = auth::build_auth_layer(state.db.clone());

    let protected = Router::new()
        .route("/", get(|| async { Redirect::to("/libraries") }))
        .route(
            "/libraries",
            get(routes::libraries::list_libraries).post(routes::libraries::create_library),
        )
        .route("/libraries/{id}", get(routes::libraries::view_library))
        .route(
            "/libraries/{id}/edit",
            post(routes::libraries::update_library),
        )
        .route(
            "/libraries/{id}/delete",
            post(routes::libraries::delete_library),
        )
        .route(
            "/libraries/{id}/search",
            get(routes::libraries::search_library_media),
        )
        .route(
            "/libraries/{id}/scan",
            post(routes::libraries::scan_library),
        )
        .route("/media/{id}", get(routes::libraries::media_detail_page))
        .route("/account", get(routes::auth::account_page))
        .route("/account/password", post(routes::auth::change_own_password))
        .route("/settings", get(routes::settings::settings_page))
        .route("/settings/users", post(routes::settings::create_user))
        .route(
            "/settings/users/{id}/libraries",
            post(routes::settings::update_user_libraries),
        )
        .route(
            "/settings/users/{id}/password",
            post(routes::settings::admin_reset_user_password),
        )
        .route(
            "/settings/users/{id}/delete",
            post(routes::settings::delete_user),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ));

    let router = Router::new()
        .route("/logo.svg", get(routes::logo_handler))
        .route("/favicon.ico", get(routes::logo_handler))
        .route("/favicon.svg", get(routes::logo_handler))
        .route(
            "/setup",
            get(routes::auth::setup_page).post(routes::auth::setup_submit),
        )
        .route(
            "/login",
            get(routes::auth::login_page).post(routes::auth::login_submit),
        )
        .route("/logout", post(routes::auth::logout_submit))
        .merge(protected)
        .layer(auth_layer)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    (router, session_store)
}

#[cfg(test)]
pub(crate) fn build_app(state: AppState) -> Router {
    build_app_with_store(state).0
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let use_ansi = should_use_ansi();

    tracing_subscriber::fmt()
        .compact()
        .with_target(false)
        .with_ansi(use_ansi)
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("oxarr=debug,tower_http=debug,info")),
        )
        .init();

    let db_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| default_database_url());
    let db = Database::connect(&db_url).await?;
    let user_count = db.count_users().await.unwrap_or(0);

    let mut aggregator = MetadataAggregator::new();
    let tmdb_key = std::env::var("TMDB_API_KEY").ok();
    aggregator.add_provider(Arc::new(TmdbProvider::new(tmdb_key)));
    aggregator.add_provider(Arc::new(TvMazeProvider::new()));
    let aggregator = Arc::new(aggregator);

    let state = AppState {
        db,
        scanner: Arc::new(LibraryScanner::default()),
        aggregator,
    };

    let (app, session_store) = build_app_with_store(state);

    if let Err(err) = session_store.delete_expired().await {
        tracing::warn!(error = %err, "failed to prune expired sessions on startup");
    }
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3600));
        interval.tick().await;
        loop {
            interval.tick().await;
            if let Err(err) = session_store.delete_expired().await {
                tracing::warn!(error = %err, "failed to prune expired sessions");
            }
        }
    });

    let host: IpAddr = std::env::var("OXARR_HOST")
        .or_else(|_| std::env::var("HOST"))
        .unwrap_or_else(|_| "0.0.0.0".to_string())
        .parse()
        .unwrap_or_else(|_| IpAddr::from([0, 0, 0, 0]));

    let port: u16 = std::env::var("OXARR_PORT")
        .or_else(|_| std::env::var("PORT"))
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    let addr = SocketAddr::new(host, port);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let bound_addr = listener.local_addr()?;

    eprintln!();
    eprintln!("  🦀 oxarr server ready");
    if bound_addr.ip().is_unspecified() {
        eprintln!("  ➜  Local:    http://localhost:{}/", bound_addr.port());
        eprintln!("  ➜  Network:  http://{bound_addr}/");
    } else {
        eprintln!("  ➜  Ready at: http://{bound_addr}/");
    }
    eprintln!("  ➜  Database: {db_url}");
    if user_count == 0 {
        eprintln!("  ➜  Setup:    create initial admin account at /setup");
    }
    eprintln!();

    tracing::info!("oxarr daemon running on http://{bound_addr}");
    axum::serve(listener, app).await?;

    Ok(())
}

fn default_database_url() -> String {
    default_database_url_from(
        std::env::var("OXARR_DATA_DIR").ok().as_deref(),
        std::env::var("XDG_DATA_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

fn default_database_url_from(
    oxarr_data_dir: Option<&str>,
    xdg_data_home: Option<&str>,
    home: Option<&str>,
) -> String {
    let base_dir = if let Some(dir) = oxarr_data_dir.filter(|s| !s.trim().is_empty()) {
        std::path::PathBuf::from(dir)
    } else if let Some(xdg) = xdg_data_home.filter(|s| !s.trim().is_empty()) {
        std::path::PathBuf::from(xdg).join("oxarr")
    } else if let Some(home_dir) = home.filter(|s| !s.trim().is_empty()) {
        std::path::PathBuf::from(home_dir)
            .join(".local")
            .join("share")
            .join("oxarr")
    } else {
        std::path::PathBuf::from(".oxarr")
    };

    format!("sqlite://{}?mode=rwc", base_dir.join("oxarr.db").display())
}

fn should_use_ansi() -> bool {
    if std::env::var("NO_COLOR").is_ok() {
        return false;
    }
    if let Ok(force) = std::env::var("CLICOLOR_FORCE") {
        return force != "0";
    }
    if let Ok(clicolor) = std::env::var("CLICOLOR") {
        if clicolor == "0" {
            return false;
        }
    }
    std::io::stderr().is_terminal()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routes::logo_handler;
    use crate::ui::layout::LOGO_SVG;
    use axum::body::{to_bytes, Body};
    use axum::http::{header, Method, Request, StatusCode};
    use axum::response::{IntoResponse, Response};
    use oxarr_core::new_id;
    use oxarr_types::{CatalogEntry, CatalogItem, MediaAsset, Movie, MovieDetails};
    use time::OffsetDateTime;
    use tower::ServiceExt;

    async fn test_app() -> (Router, Database) {
        let db = Database::connect_in_memory()
            .await
            .expect("connect in-memory sqlite");
        let state = AppState {
            db: db.clone(),
            scanner: Arc::new(LibraryScanner::default()),
            aggregator: Arc::new(MetadataAggregator::new()),
        };
        (build_app(state), db)
    }

    async fn send(app: &Router, req: Request<Body>) -> Response {
        app.clone().oneshot(req).await.expect("service call")
    }

    async fn body_string(resp: Response) -> String {
        let bytes = to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .expect("read body");
        String::from_utf8(bytes.to_vec()).expect("utf8 body")
    }

    fn extract_cookie_pair(resp: &Response) -> String {
        for raw_val in resp.headers().get_all(header::SET_COOKIE) {
            if let Ok(raw) = raw_val.to_str() {
                if raw.starts_with("oxarr_session=") {
                    return raw.split(';').next().unwrap().trim().to_owned();
                }
            }
        }
        panic!("oxarr_session Set-Cookie header missing");
    }

    fn post_form(uri: &str, form_body: &str, cookie: Option<&str>) -> Request<Body> {
        let mut builder = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        builder.body(Body::from(form_body.to_owned())).unwrap()
    }

    fn get_req(uri: &str, cookie: Option<&str>) -> Request<Body> {
        let mut builder = Request::builder().method(Method::GET).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        builder.body(Body::empty()).unwrap()
    }

    async fn bootstrap_admin(app: &Router) -> String {
        let resp = send(
            app,
            post_form(
                "/setup",
                "username=admin&password=adminpassword1&confirm_password=adminpassword1",
                None,
            ),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/libraries");
        extract_cookie_pair(&resp)
    }

    #[test]
    fn resolves_default_database_url_precedence() {
        assert_eq!(
            default_database_url_from(Some("/srv/oxarr"), Some("/xdg"), Some("/home/u")),
            "sqlite:///srv/oxarr/oxarr.db?mode=rwc"
        );
        assert_eq!(
            default_database_url_from(None, Some("/xdg"), Some("/home/u")),
            "sqlite:///xdg/oxarr/oxarr.db?mode=rwc"
        );
        assert_eq!(
            default_database_url_from(None, Some(""), Some("/home/u")),
            "sqlite:///home/u/.local/share/oxarr/oxarr.db?mode=rwc"
        );
        assert_eq!(
            default_database_url_from(None, None, None),
            "sqlite://.oxarr/oxarr.db?mode=rwc"
        );
    }

    #[tokio::test]
    async fn test_logo_and_favicon_endpoint() {
        let resp = logo_handler().await.into_response();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "image/svg+xml"
        );
        assert_eq!(
            resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "public, max-age=604800, immutable"
        );
        assert!(LOGO_SVG.contains("<svg"));
        assert!(LOGO_SVG.contains("</svg>"));

        let (app, _) = test_app().await;
        let unauth_logo = send(&app, get_req("/logo.svg", None)).await;
        assert_eq!(unauth_logo.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn first_run_setup_flow_and_lockout() {
        let (app, db) = test_app().await;

        let libs_resp = send(&app, get_req("/libraries", None)).await;
        assert_eq!(libs_resp.status(), StatusCode::SEE_OTHER);
        assert_eq!(libs_resp.headers().get(header::LOCATION).unwrap(), "/setup");

        let login_resp = send(&app, get_req("/login", None)).await;
        assert_eq!(login_resp.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            login_resp.headers().get(header::LOCATION).unwrap(),
            "/setup"
        );

        // Short password rejected with 400
        let short_resp = send(
            &app,
            post_form(
                "/setup",
                "username=admin&password=short&confirm_password=short",
                None,
            ),
        )
        .await;
        assert_eq!(short_resp.status(), StatusCode::BAD_REQUEST);

        // Mismatched confirm rejected with 400
        let mismatch_resp = send(
            &app,
            post_form(
                "/setup",
                "username=admin&password=adminpassword1&confirm_password=adminpassword2",
                None,
            ),
        )
        .await;
        assert_eq!(mismatch_resp.status(), StatusCode::BAD_REQUEST);

        // Successful setup sets HttpOnly cookie and creates admin
        let resp = send(
            &app,
            post_form(
                "/setup",
                "username=admin&password=adminpassword1&confirm_password=adminpassword1",
                None,
            ),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/libraries");
        let set_cookie = resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(set_cookie.contains("oxarr_session="));
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        assert_eq!(db.count_users().await.unwrap(), 1);

        // Subsequent setup requests redirect to /login
        let setup_again_get = send(&app, get_req("/setup", None)).await;
        assert_eq!(setup_again_get.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            setup_again_get.headers().get(header::LOCATION).unwrap(),
            "/login"
        );

        let setup_again_post = send(
            &app,
            post_form(
                "/setup",
                "username=evil&password=adminpassword1&confirm_password=adminpassword1",
                None,
            ),
        )
        .await;
        assert_eq!(setup_again_post.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            setup_again_post.headers().get(header::LOCATION).unwrap(),
            "/login"
        );
        assert_eq!(db.count_users().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn login_logout_and_htmx_redirect() {
        let (app, _) = test_app().await;
        let admin_cookie = bootstrap_admin(&app).await;

        // Authenticated request succeeds
        let ok_resp = send(&app, get_req("/libraries", Some(&admin_cookie))).await;
        assert_eq!(ok_resp.status(), StatusCode::OK);

        // Logout clears cookie and flushes session from SeaORM store
        let logout_resp = send(&app, post_form("/logout", "", Some(&admin_cookie))).await;
        assert_eq!(logout_resp.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            logout_resp.headers().get(header::LOCATION).unwrap(),
            "/login"
        );
        let cleared = logout_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(cleared.contains("oxarr_session=;"));

        // Old cookie is now rejected
        let after_logout = send(&app, get_req("/libraries", Some(&admin_cookie))).await;
        assert_eq!(after_logout.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            after_logout.headers().get(header::LOCATION).unwrap(),
            "/login"
        );

        // Unauthenticated htmx request returns HX-Redirect
        let htmx_req = Request::builder()
            .method(Method::GET)
            .uri("/libraries")
            .header("HX-Request", "true")
            .body(Body::empty())
            .unwrap();
        let htmx_resp = send(&app, htmx_req).await;
        assert_eq!(htmx_resp.status(), StatusCode::OK);
        assert_eq!(htmx_resp.headers().get("HX-Redirect").unwrap(), "/login");

        // Wrong password rejected with 401
        let bad_login = send(
            &app,
            post_form("/login", "username=admin&password=wrongpassword", None),
        )
        .await;
        assert_eq!(bad_login.status(), StatusCode::UNAUTHORIZED);

        // Valid login succeeds and honors next redirect
        let good_login = send(
            &app,
            post_form(
                "/login",
                "username=admin&password=adminpassword1&next=%2Fsettings",
                None,
            ),
        )
        .await;
        assert_eq!(good_login.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            good_login.headers().get(header::LOCATION).unwrap(),
            "/settings"
        );
        let new_cookie = extract_cookie_pair(&good_login);
        let settings_resp = send(&app, get_req("/settings", Some(&new_cookie))).await;
        assert_eq!(settings_resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn rbac_library_grants_and_admin_endpoints() {
        let (app, db) = test_app().await;
        let admin_cookie = bootstrap_admin(&app).await;

        // Create two libraries as admin
        let create_a = send(
            &app,
            post_form(
                "/libraries",
                "name=Movies&root_path=%2Fmedia%2Fmovies&kind=movie",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(create_a.status(), StatusCode::SEE_OTHER);

        let create_b = send(
            &app,
            post_form(
                "/libraries",
                "name=Private&root_path=%2Fmedia%2Fprivate&kind=movie",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(create_b.status(), StatusCode::SEE_OTHER);

        let libs = db.list_libraries().await.unwrap();
        let movies_lib = libs.iter().find(|l| l.name == "Movies").unwrap().clone();
        let private_lib = libs.iter().find(|l| l.name == "Private").unwrap().clone();

        // Admin creates standard user alice
        let create_alice = send(
            &app,
            post_form(
                "/settings/users",
                "username=alice&password=alicepassword1",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(create_alice.status(), StatusCode::SEE_OTHER);

        let (alice, _) = db.get_user_by_username("alice").await.unwrap().unwrap();
        assert!(!alice.is_admin);

        // Grant alice access to Movies (and verify repeated library_ids form parsing too)
        let grant_both = send(
            &app,
            post_form(
                &format!("/settings/users/{}/libraries", alice.id),
                &format!(
                    "library_ids={}&library_ids={}",
                    movies_lib.id, private_lib.id
                ),
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(grant_both.status(), StatusCode::SEE_OTHER);
        assert_eq!(db.list_user_libraries(alice.id).await.unwrap().len(), 2);

        // Narrow alice access to only Movies
        let grant_movies = send(
            &app,
            post_form(
                &format!("/settings/users/{}/libraries", alice.id),
                &format!("library_ids={}", movies_lib.id),
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(grant_movies.status(), StatusCode::SEE_OTHER);

        // Log in as alice
        let alice_login = send(
            &app,
            post_form("/login", "username=alice&password=alicepassword1", None),
        )
        .await;
        assert_eq!(alice_login.status(), StatusCode::SEE_OTHER);
        let alice_cookie = extract_cookie_pair(&alice_login);

        // Alice sees only Movies on /libraries
        let alice_libs_resp = send(&app, get_req("/libraries", Some(&alice_cookie))).await;
        assert_eq!(alice_libs_resp.status(), StatusCode::OK);
        let html = body_string(alice_libs_resp).await;
        assert!(html.contains("Movies"));
        assert!(!html.contains("Private"));
        assert!(!html.contains("+ Add Library"));

        // Alice can view granted library, denied on ungranted library
        let allowed_view = send(
            &app,
            get_req(
                &format!("/libraries/{}", movies_lib.id),
                Some(&alice_cookie),
            ),
        )
        .await;
        assert_eq!(allowed_view.status(), StatusCode::OK);

        let denied_view = send(
            &app,
            get_req(
                &format!("/libraries/{}", private_lib.id),
                Some(&alice_cookie),
            ),
        )
        .await;
        assert_eq!(denied_view.status(), StatusCode::FORBIDDEN);

        // Alice forbidden from admin routes
        assert_eq!(
            send(&app, get_req("/settings", Some(&alice_cookie)))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(
                &app,
                post_form(
                    "/libraries",
                    "name=Nope&root_path=%2Ftmp%2Fnope&kind=movie",
                    Some(&alice_cookie),
                ),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(
                &app,
                post_form(
                    &format!("/libraries/{}/scan", movies_lib.id),
                    "",
                    Some(&alice_cookie),
                ),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );

        // Admin resets alice's password -> alice's existing session is auto-invalidated
        // via `axum-login`'s `session_auth_hash()` comparison.
        let reset_pw = send(
            &app,
            post_form(
                &format!("/settings/users/{}/password", alice.id),
                "password=alicepassword2",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(reset_pw.status(), StatusCode::SEE_OTHER);

        let alice_after_reset = send(&app, get_req("/libraries", Some(&alice_cookie))).await;
        assert_eq!(alice_after_reset.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            alice_after_reset.headers().get(header::LOCATION).unwrap(),
            "/login"
        );

        // Empty library_ids clears access cleanly
        let clear_access = send(
            &app,
            post_form(
                &format!("/settings/users/{}/libraries", alice.id),
                "",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(clear_access.status(), StatusCode::SEE_OTHER);
        assert!(db.list_user_libraries(alice.id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn password_change_invalidates_other_sessions_and_self_delete_guard() {
        let (app, db) = test_app().await;
        let admin_cookie = bootstrap_admin(&app).await;
        let (admin, _) = db.get_user_by_username("admin").await.unwrap().unwrap();

        // Second independent browser session for admin
        let second_login = send(
            &app,
            post_form("/login", "username=admin&password=adminpassword1", None),
        )
        .await;
        assert_eq!(second_login.status(), StatusCode::SEE_OTHER);
        let second_cookie = extract_cookie_pair(&second_login);

        // Admin cannot delete themselves
        let self_delete = send(
            &app,
            post_form(
                &format!("/settings/users/{}/delete", admin.id),
                "",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(self_delete.status(), StatusCode::BAD_REQUEST);
        assert_eq!(db.count_users().await.unwrap(), 1);

        // Admin changes own password via /account/password
        let change_pw = send(
            &app,
            post_form(
                "/account/password",
                "current_password=adminpassword1&new_password=newpassword99&confirm_password=newpassword99",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(change_pw.status(), StatusCode::OK);
        let rotated_cookie = extract_cookie_pair(&change_pw);

        // Old session ID and the second independent session are both rejected
        let old_session_check = send(&app, get_req("/libraries", Some(&admin_cookie))).await;
        assert_eq!(old_session_check.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            old_session_check.headers().get(header::LOCATION).unwrap(),
            "/login"
        );

        let second_session_check = send(&app, get_req("/libraries", Some(&second_cookie))).await;
        assert_eq!(second_session_check.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            second_session_check
                .headers()
                .get(header::LOCATION)
                .unwrap(),
            "/login"
        );

        // Rotated session works
        assert_eq!(
            send(&app, get_req("/libraries", Some(&rotated_cookie)))
                .await
                .status(),
            StatusCode::OK
        );

        // Old password fails login, new password succeeds
        assert_eq!(
            send(
                &app,
                post_form("/login", "username=admin&password=adminpassword1", None),
            )
            .await
            .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(
                &app,
                post_form("/login", "username=admin&password=newpassword99", None),
            )
            .await
            .status(),
            StatusCode::SEE_OTHER
        );
    }

    #[tokio::test]
    async fn library_edit_and_delete_permissions_and_cascade() {
        let (app, db) = test_app().await;
        let admin_cookie = bootstrap_admin(&app).await;

        let create_resp = send(
            &app,
            post_form(
                "/libraries",
                "name=Movies&root_path=%2Fmedia%2Fmovies&kind=movie",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(create_resp.status(), StatusCode::SEE_OTHER);

        let lib = db.list_libraries().await.unwrap().pop().unwrap();

        // Create standard user alice and verify she cannot edit or delete libraries
        assert_eq!(
            send(
                &app,
                post_form(
                    "/settings/users",
                    "username=alice&password=alicepassword1",
                    Some(&admin_cookie),
                ),
            )
            .await
            .status(),
            StatusCode::SEE_OTHER
        );
        let alice_login = send(
            &app,
            post_form("/login", "username=alice&password=alicepassword1", None),
        )
        .await;
        let alice_cookie = extract_cookie_pair(&alice_login);

        assert_eq!(
            send(
                &app,
                post_form(
                    &format!("/libraries/{}/edit", lib.id),
                    "name=Hacked&root_path=%2Ftmp&kind=movie",
                    Some(&alice_cookie),
                ),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(
                &app,
                post_form(
                    &format!("/libraries/{}/delete", lib.id),
                    "",
                    Some(&alice_cookie),
                ),
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );

        // Admin edits library name and path
        let edit_resp = send(
            &app,
            post_form(
                &format!("/libraries/{}/edit", lib.id),
                "name=4K+Movies&root_path=%2Fmedia%2F4k&kind=movie",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(edit_resp.status(), StatusCode::SEE_OTHER);
        let updated = db.get_library(lib.id).await.unwrap().unwrap();
        assert_eq!(updated.name, "4K Movies");
        assert_eq!(updated.root_path, "/media/4k");

        // Populate library with a catalog entity and media asset, then delete library
        let now = OffsetDateTime::now_utc();
        let entity_id = new_id();
        let entity = CatalogItem::Movie(Movie {
            entry: CatalogEntry {
                id: entity_id,
                library_id: Some(lib.id),
                title: "Arrival".to_owned(),
                monitored: true,
                external_ids: std::collections::BTreeMap::new(),
                metadata: oxarr_types::EntityMetadata::default(),
                created_at: now,
                updated_at: now,
            },
            details: MovieDetails {
                year: Some(2016),
                ..MovieDetails::default()
            },
        });
        db.insert_entity(&entity).await.unwrap();

        let asset = MediaAsset {
            id: new_id(),
            entity_ids: vec![entity_id],
            path: "/media/4k/Arrival.2016.mkv".to_owned(),
            size_bytes: 5_000_000,
            hash_blake3: None,
            matched_classifier_ids: Vec::new(),
            quality_score: None,
            media_info: None,
            imported_at: now,
        };
        db.insert_media_asset(&asset).await.unwrap();

        let delete_resp = send(
            &app,
            post_form(
                &format!("/libraries/{}/delete", lib.id),
                "",
                Some(&admin_cookie),
            ),
        )
        .await;
        assert_eq!(delete_resp.status(), StatusCode::SEE_OTHER);
        assert!(db.get_library(lib.id).await.unwrap().is_none());
        assert!(db.get_entity(entity.id()).await.unwrap().is_none());
        assert!(db.get_media_asset(asset.id).await.unwrap().is_none());
    }
}
