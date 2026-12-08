//! The spans of a Secret Manager call with `GOOGLE_CLOUD_RUST_LOGGING=true`, through the README's
//! filter, around a layer that takes every `debug` span, as Laravel's OpenTelemetry exporter does.
//! Alone in its test binary, since `tracing` caches which spans are on across threads.

mod common;

use tracing::Level;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::layer::SubscriberExt;

use common::{Spans, configure, serve_once};

#[laravel::test]
async fn the_readme_filter_keeps_each_calls_span_and_its_attempts() {
    let spans = Spans::default();
    let google_cloud_info_only = filter_fn(|metadata| {
        !metadata.target().starts_with("google_cloud_") || *metadata.level() <= Level::INFO
    });
    let exporter = spans.clone().with_filter(filter_fn(|metadata| {
        metadata.is_span() && *metadata.level() <= Level::DEBUG
    }));
    let _subscriber = tracing::subscriber::set_default(
        tracing_subscriber::registry()
            .with(google_cloud_info_only)
            .with(exporter),
    );
    let (url, _server) = serve_once(
        200,
        r#"{"name": "projects/test-project/secrets/db-password/versions/3", "payload": {"data": "aHVudGVyMg=="}}"#,
    );
    let app = configure()
        .with_env("GOOGLE_CLOUD_RUST_LOGGING", "true")
        .with_env("GOOGLE_CLOUD_ENDPOINT_SECRETMANAGER", url)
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

    assert_eq!(
        spans.paths(),
        ["client_request", "client_request > http_request"]
    );
}
