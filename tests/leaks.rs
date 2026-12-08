//! What the calls put in spans and logs, with the SDK's spans on: never a token, a refresh token,
//! a client secret or a key. Alone in its test binary, with one test, since `tracing` caches which
//! callsites are on across threads.

mod common;

use std::fmt;
use std::sync::{Arc, Mutex};

use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

use common::{RSA_KEY, configure, serve_once, user_login};

/// Every span and event, as `span|event target name field=value ...` lines, at every level.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<String>>>);

impl Captured {
    fn lines(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    fn push(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }
}

struct Fields(String);

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.push_str(&format!(" {}={value:?}", field.name()));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.push_str(&format!(" {}={value}", field.name()));
    }
}

impl<S: Subscriber> Layer<S> for Captured {
    fn on_new_span(&self, attributes: &Attributes<'_>, _id: &Id, _context: Context<'_, S>) {
        let metadata = attributes.metadata();
        let mut fields = Fields(format!("span {} {}", metadata.target(), metadata.name()));
        attributes.record(&mut fields);
        self.push(fields.0);
    }

    fn on_record(&self, _span: &Id, values: &Record<'_>, _context: Context<'_, S>) {
        let mut fields = Fields("record".to_owned());
        values.record(&mut fields);
        self.push(fields.0);
    }

    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let metadata = event.metadata();
        let mut fields = Fields(format!("event {} {}", metadata.target(), metadata.level()));
        event.record(&mut fields);
        self.push(fields.0);
    }
}

#[laravel::test]
async fn no_token_or_key_reaches_a_span_or_a_log_line() {
    let captured = Captured::default();
    let _subscriber =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(captured.clone()));

    // A user's login: its token from the token endpoint, then Google's token info about it.
    let (token_uri, _token_server) = serve_once(
        200,
        r#"{"access_token": "ya29.test-access-token", "expires_in": 3600, "token_type": "Bearer"}"#,
    );
    let app = configure()
        .with_env("GOOGLE_CLOUD_KEY_FILE", user_login(&token_uri))
        .with_env("GOOGLE_CLOUD_RUST_LOGGING", "true")
        .create();
    app.scope(async || {
        let _http = client::fake().with(
            "https://oauth2.googleapis.com/tokeninfo",
            json!({"email": "alice@example.com"}),
        );

        app.command("gcp:whoami").await.assert_successful();
    })
    .await;

    // A service account key's self-signed token, on a Secret Manager call.
    let (url, server) = serve_once(
        200,
        r#"{"name": "projects/test-project/secrets/db-password/versions/3", "payload": {"data": "aHVudGVyMg=="}}"#,
    );
    let app = configure()
        .with_env("GOOGLE_CLOUD_ENDPOINT_SECRETMANAGER", url)
        .with_env("GOOGLE_CLOUD_RUST_LOGGING", "true")
        .create();
    app.scope(async || {
        let secrets = laravel_gcp::secretmanager().await.unwrap();
        secrets
            .access_secret_version()
            .set_name("projects/test-project/secrets/db-password/versions/latest")
            .send()
            .await
            .unwrap();
    })
    .await;
    let request = server.join().unwrap();
    let jwt = request
        .header("authorization")
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap();
    let signature = jwt.rsplit('.').next().unwrap().to_owned();

    let lines = captured.lines();
    let has = |needle: &str| lines.iter().any(|line| line.contains(needle));
    // Both calls were traced...
    assert!(
        has(
            "span laravel::http::client http_client method=POST url=https://oauth2.googleapis.com/tokeninfo"
        ),
        "{lines:#?}"
    );
    assert!(
        has("span google_cloud_secretmanager_v1::tracing client_request"),
        "{lines:#?}"
    );
    // ...and the SDK's `debug` spans hold the response, which is why they're off by default.
    assert!(has("hunter2"), "{lines:#?}");
    // ...without a token, the refresh token, the client secret, or the key.
    let key_line = RSA_KEY.lines().nth(1).unwrap();
    for secret in [
        "ya29.test-access-token",
        "test-refresh-token",
        "test-client-secret",
        "PRIVATE KEY",
        key_line,
        &signature,
    ] {
        let leaks: Vec<_> = lines.iter().filter(|line| line.contains(secret)).collect();
        assert!(leaks.is_empty(), "{secret} leaked: {leaks:#?}");
    }
}
