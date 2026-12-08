//! `gcp:whoami` in an application: a service account key that names its account, and a user's
//! login whose token Google's token info, answered by Laravel's HTTP fake, says is whose.

mod common;

use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

use common::{ACCOUNT, app, configure, serve_once, user_login};

const TOKEN_INFO: &str = "https://oauth2.googleapis.com/tokeninfo";

#[laravel::test(app = app)]
async fn whoami_prints_the_project_and_account_of_a_service_account_key(app: Application) {
    let http = client::fake().prevent_stray_requests();

    app.command("gcp:whoami")
        .await
        .assert_successful()
        .assert_output_contains("Project: test-project")
        .assert_output_contains(&format!("Principal: {ACCOUNT}"));
    // The key signs its own token, so nothing leaves the machine.
    http.assert_nothing_sent();
}

#[laravel::test]
async fn whoami_asks_google_whose_a_users_token_is() {
    let (token_uri, token_server) = serve_once(
        200,
        r#"{"access_token": "ya29.test-access-token", "expires_in": 3600, "token_type": "Bearer"}"#,
    );
    let app = configure()
        .with_env("GOOGLE_CLOUD_KEY_FILE", user_login(&token_uri))
        .with_env("GOOGLE_CLOUD_PROJECT", "my-project")
        .create();

    app.scope(async || {
        let http = client::fake()
            .with(
                TOKEN_INFO,
                json!({"email": "alice@example.com", "email_verified": "true"}),
            )
            .prevent_stray_requests();

        app.command("gcp:whoami")
            .await
            .assert_successful()
            .assert_output_contains("Project: my-project")
            .assert_output_contains("Principal: alice@example.com");
        http.assert_sent_count(1).assert_sent(|request| {
            request.method() == "POST"
                && request.url() == TOKEN_INFO
                && String::from_utf8_lossy(request.body()) == "access_token=ya29.test-access-token"
        });
    })
    .await;

    let refresh = token_server.join().unwrap();
    assert!(
        refresh
            .body
            .contains(r#""refresh_token":"test-refresh-token""#),
        "{}",
        refresh.body
    );
}

#[laravel::test]
async fn whoami_fails_when_google_refuses_the_token() {
    let (token_uri, _token_server) = serve_once(
        200,
        r#"{"access_token": "ya29.revoked-access-token", "expires_in": 3600, "token_type": "Bearer"}"#,
    );
    let app = configure()
        .with_env("GOOGLE_CLOUD_KEY_FILE", user_login(&token_uri))
        .create();

    app.scope(async || {
        let _http = client::fake().with(
            TOKEN_INFO,
            client::response()
                .status(400)
                .body(r#"{"error": "invalid_token", "error_description": "Invalid Value"}"#),
        );

        app.command("gcp:whoami")
            .await
            .assert_failed()
            .assert_error_output_contains("couldn't be checked")
            .assert_error_output_contains("invalid_token");
    })
    .await;
}

#[laravel::test]
async fn whoami_fails_when_the_token_cant_be_fetched() {
    let (token_uri, _token_server) = serve_once(
        400,
        r#"{"error": "invalid_grant", "error_description": "Bad Request"}"#,
    );
    let app = configure()
        .with_env("GOOGLE_CLOUD_KEY_FILE", user_login(&token_uri))
        .create();

    app.scope(async || {
        let http = client::fake().prevent_stray_requests();

        app.command("gcp:whoami")
            .await
            .assert_failed()
            .assert_error_output_contains("couldn't be checked");
        http.assert_nothing_sent();
    })
    .await;
}
