//! A call of each HTTP/JSON client, answered by a server on this machine that stands in for its
//! endpoint or emulator: the path, the service account's token, and the decoded answer.

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::testing::prelude::*;
use laravel_gcp::aiplatform::model::{Content, Part};
use laravel_gcp::bigquery::model::QueryRequest;
use laravel_gcp::logging::model::LogEntry;
use serde_json::Value;

use common::{ACCOUNT, Received, configure, serve_once};

/// An application whose `variable`, an endpoint or emulator variable, is `url`.
fn sending_to(variable: &str, url: &str) -> Application {
    configure().with_env(variable, url).create()
}

/// The claims of the service account's self-signed token in the request's `authorization`.
fn token_claims(request: &Received) -> Value {
    let token = request.header("authorization").unwrap();
    let jwt = token.strip_prefix("Bearer ").unwrap();
    let claims = jwt.split('.').nth(1).unwrap();

    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap()
}

fn assert_signed_by_the_service_account(request: &Received) {
    let claims = token_claims(request);

    assert_eq!(claims["iss"], ACCOUNT, "{claims}");
    assert_eq!(
        claims["scope"], "https://www.googleapis.com/auth/cloud-platform",
        "{claims}"
    );
}

#[laravel::test]
async fn secret_manager_reads_a_secret_with_the_service_accounts_token() {
    let (url, server) = serve_once(
        200,
        r#"{"name": "projects/test-project/secrets/db-password/versions/3", "payload": {"data": "aHVudGVyMg=="}}"#,
    );
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_SECRETMANAGER", &url);

    let secret = app
        .scope(async || {
            let secrets = laravel_gcp::secretmanager().await.unwrap();
            secrets
                .access_secret_version()
                .set_name("projects/test-project/secrets/db-password/versions/latest")
                .send()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(secret.payload.unwrap().data, "hunter2");
    let request = server.join().unwrap();
    assert_eq!(
        request.target(),
        "GET /v1/projects/test-project/secrets/db-password/versions/latest:access"
    );
    assert_signed_by_the_service_account(&request);
}

#[laravel::test]
async fn kms_encrypts_with_the_service_accounts_token() {
    let key = "projects/test-project/locations/global/keyRings/app/cryptoKeys/sessions";
    let (url, server) = serve_once(
        200,
        &format!(r#"{{"name": "{key}", "ciphertext": "Y2lwaGVy"}}"#),
    );
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_KMS", &url);

    let encrypted = app
        .scope(async || {
            let kms = laravel_gcp::kms().await.unwrap();
            kms.encrypt()
                .set_name(key)
                .set_plaintext("secret")
                .send()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(encrypted.ciphertext, "cipher");
    let request = server.join().unwrap();
    assert_eq!(request.target(), format!("POST /v1/{key}:encrypt"));
    assert!(
        request.body.contains(r#""plaintext":"c2VjcmV0""#),
        "{}",
        request.body
    );
    assert_signed_by_the_service_account(&request);
}

#[laravel::test]
async fn cloud_tasks_reads_a_queue_with_the_service_accounts_token() {
    let queue = "projects/test-project/locations/europe-west1/queues/emails";
    let (url, server) = serve_once(200, &format!(r#"{{"name": "{queue}"}}"#));
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_TASKS", &url);

    let found = app
        .scope(async || {
            let tasks = laravel_gcp::tasks().await.unwrap();
            tasks.get_queue().set_name(queue).send().await.unwrap()
        })
        .await;

    assert_eq!(found.name, queue);
    let request = server.join().unwrap();
    assert_eq!(request.target(), format!("GET /v2/{queue}"));
    assert_signed_by_the_service_account(&request);
}

#[laravel::test]
async fn vertex_ai_generates_content_at_its_regional_endpoint() {
    let model =
        "projects/test-project/locations/europe-west4/publishers/google/models/gemini-2.5-flash";
    let (url, server) = serve_once(
        200,
        r#"{"candidates": [{"content": {"role": "model", "parts": [{"text": "Bonjour"}]}}]}"#,
    );
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_AIPLATFORM", &url);

    let response = app
        .scope(async || {
            let vertex = laravel_gcp::aiplatform().await.unwrap();
            vertex
                .generate_content()
                .set_model(model)
                .set_contents([Content::new()
                    .set_role("user")
                    .set_parts([Part::new().set_text("Say hello in French")])])
                .send()
                .await
                .unwrap()
        })
        .await;

    let parts = &response.candidates[0].content.as_ref().unwrap().parts;
    assert_eq!(parts[0].text(), Some(&"Bonjour".to_owned()));
    let request = server.join().unwrap();
    assert_eq!(
        request.target(),
        format!("POST /v1/{model}:generateContent")
    );
    assert_signed_by_the_service_account(&request);
}

#[laravel::test]
async fn bigquery_runs_a_query_with_the_service_accounts_token() {
    let (url, server) = serve_once(200, r#"{"jobComplete": true, "totalRows": "1"}"#);
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_BIGQUERY", &url);

    app.scope(async || {
        let bigquery = laravel_gcp::bigquery().await.unwrap();
        bigquery
            .query()
            .set_project_id("test-project")
            .set_query_request(QueryRequest::new().set_query("SELECT 1"))
            .send()
            .await
            .unwrap()
    })
    .await;

    let request = server.join().unwrap();
    assert_eq!(
        request.target(),
        "POST /bigquery/v2/projects/test-project/queries"
    );
    assert!(
        request.body.contains(r#""query":"SELECT 1""#),
        "{}",
        request.body
    );
    assert_signed_by_the_service_account(&request);
}

#[laravel::test]
async fn cloud_logging_writes_entries_with_the_service_accounts_token() {
    let (url, server) = serve_once(200, "{}");
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_LOGGING", &url);

    app.scope(async || {
        let logging = laravel_gcp::logging().await.unwrap();
        logging
            .write_log_entries()
            .set_log_name("projects/test-project/logs/app")
            .set_entries([LogEntry::new().set_text_payload("order shipped")])
            .send()
            .await
            .unwrap()
    })
    .await;

    let request = server.join().unwrap();
    assert_eq!(request.target(), "POST /v2/entries:write");
    assert!(request.body.contains("order shipped"), "{}", request.body);
    assert_signed_by_the_service_account(&request);
}

#[laravel::test]
async fn translation_translates_with_the_service_accounts_token() {
    let (url, server) = serve_once(200, r#"{"translations": [{"translatedText": "Bonjour"}]}"#);
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_TRANSLATION", &url);

    let translated = app
        .scope(async || {
            let translation = laravel_gcp::translation().await.unwrap();
            translation
                .translate_text()
                .set_parent("projects/test-project")
                .set_contents(["Hello"])
                .set_target_language_code("fr")
                .send()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(translated.translations[0].translated_text, "Bonjour");
    let request = server.join().unwrap();
    assert_eq!(
        request.target(),
        "POST /v3/projects/test-project:translateText"
    );
    assert_signed_by_the_service_account(&request);
}

#[laravel::test]
async fn the_pubsub_emulator_gets_the_calls_without_credentials() {
    let (url, server) = serve_once(200, r#"{"name": "projects/test-project/topics/orders"}"#);
    let host = url.strip_prefix("http://").unwrap();
    let app = sending_to("PUBSUB_EMULATOR_HOST", host);

    let topic = app
        .scope(async || {
            let topics = laravel_gcp::pubsub_topic_admin().await.unwrap();
            topics
                .create_topic()
                .set_name("projects/test-project/topics/orders")
                .send()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(topic.name, "projects/test-project/topics/orders");
    let request = server.join().unwrap();
    assert_eq!(
        request.target(),
        "PUT /v1/projects/test-project/topics/orders"
    );
    assert_eq!(request.header("authorization"), None, "{}", request.head);
}

#[laravel::test]
async fn the_storage_emulator_wins_over_the_storage_endpoint() {
    let (url, server) = serve_once(
        200,
        r#"{"bucket": "invoices", "name": "2026/42.txt", "generation": "1", "size": "5"}"#,
    );
    let app = configure()
        .with_env("STORAGE_EMULATOR_HOST", &url)
        .with_env("GOOGLE_CLOUD_ENDPOINT_STORAGE", "http://127.0.0.1:9")
        .create();

    let object = app
        .scope(async || {
            let storage = laravel_gcp::storage().await.unwrap();
            storage
                .write_object("projects/_/buckets/invoices", "2026/42.txt", "hello")
                .send_buffered()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(object.name, "2026/42.txt");
    let request = server.join().unwrap();
    assert_eq!(request.target(), "POST /upload/storage/v1/b/invoices/o");
    assert_eq!(request.header("authorization"), None, "{}", request.head);
}

#[laravel::test]
async fn an_endpoint_that_isnt_a_url_fails_the_client() {
    let app = sending_to("GOOGLE_CLOUD_ENDPOINT_SECRETMANAGER", "not a url");

    let error = app
        .scope(async || laravel_gcp::secretmanager().await.unwrap_err())
        .await;

    assert!(!error.to_string().is_empty());
}

#[laravel::test(app = common::app)]
async fn the_service_account_key_signs_cloud_storage_urls() {
    use laravel_gcp::storage::builder::storage::SignedUrlBuilder;

    let gcp = laravel::resolve::<laravel_gcp::Gcp>().await.unwrap();
    let url = SignedUrlBuilder::for_object("projects/_/buckets/invoices", "2026/42.pdf")
        .sign_with(gcp.signer().unwrap())
        .await
        .unwrap();

    assert!(
        url.starts_with("https://storage.googleapis.com/invoices/2026/42.pdf?"),
        "{url}"
    );
    assert!(
        url.contains("X-Goog-Credential=app%40test-project.iam.gserviceaccount.com"),
        "{url}"
    );
    assert!(url.contains("X-Goog-Signature="), "{url}");
}
