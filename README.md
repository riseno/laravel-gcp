# laravel-gcp

[Google Cloud client libraries for Rust](https://github.com/googleapis/google-cloud-rust) in [Laravel Rust](https://laravel.com/rust), built from one set of credentials read from the application's environment.

## Why

- Every client shares one set of credentials, found the way Google's own tools find them: a key, a `gcloud` login or the metadata server.
- Each service is one Cargo feature and one call, `laravel_gcp::storage().await?`, with its endpoint or emulator from the environment.
- It's the Google Cloud counterpart of [laravel-aws](https://github.com/riseno/laravel-aws) and [laravel-azure](https://github.com/riseno/laravel-azure).

## Requirements

- Rust 1.99 or newer.
- `laravel-rust` 0.7.0. For `laravel-rust` 0.5, use laravel-gcp 0.4; for 0.4, use 0.3; for 0.3, use 0.2; for 0.2, use 0.1.

## Install

Turn on a feature for each [service](#services) you call:

```toml
laravel-gcp = { version = "0.5", features = ["storage", "pubsub"] }
```

Then register the provider in `src/app.rs`:

```rust
.with_providers(|providers| {
    providers.add(laravel_gcp::GcpServiceProvider);
})
```

## At a glance

```rust
// Get a service's client from anywhere in the application, one Cargo feature each
let storage = laravel_gcp::storage().await?;            // "storage": Storage
let publisher = laravel_gcp::pubsub_publisher().await?; // "pubsub": BasePublisher
let secrets = laravel_gcp::secretmanager().await?;      // "secretmanager": SecretManagerService
let kms = laravel_gcp::kms().await?;                    // "kms": KeyManagementService
let vertex = laravel_gcp::aiplatform().await?;          // "aiplatform": PredictionService

// Or ask the injected service, in a handler, command or job
async fn archive(gcp: Inject<Gcp>) -> laravel::Result<()> { gcp.storage().await?; Ok(()) }

// Call the SDK's own API. Its crate is re-exported under the feature's name
let secret = secrets.access_secret_version().set_name(name).send().await?;
use laravel_gcp::storage::model::Object;

// Any other google-cloud-* client, built once from the shared credentials
let speech = laravel_gcp::client(|gcp| gcp.configure("speech", Speech::builder()).build()).await?;

// The same clients for a customer's service account key, kept once per key
let customer = laravel_gcp::service_account(&tenant.gcp_key).await?;
let policy = customer.resourcemanager_projects().await?.get_iam_policy().set_resource("projects/acme-prod").send().await.advise()?;

// The project, a token for a call of your own, and a signer for signed URLs
let project = gcp.project().unwrap_or_default();
let token = gcp.credentials().access_token().await?.token;
let url = SignedUrlBuilder::for_object("projects/_/buckets/invoices", "2026/42.pdf").sign_with(gcp.signer().unwrap()).await?;

// Check whose credentials they are: `cargo run -- gcp:whoami`
// In tests, send a service to a server of the test's own, or to its emulator
let app = configure().with_env("GOOGLE_CLOUD_ENDPOINT_SECRETMANAGER", endpoint).create();
```

## Contents

- [Configuration](#configuration)
- [Credentials](#credentials)
- [Getting a client](#getting-a-client)
- [Services](#services)
- [A client of your own](#a-client-of-your-own)
- [A customer's service account](#a-customers-service-account)
- [Local emulators](#local-emulators)
- [Signed URLs](#signed-urls)
- [Tracing](#tracing)
- [Testing](#testing)
- [Trying it against Google Cloud](#trying-it-against-google-cloud)
- [Limits](#limits)
- [Not supported yet](#not-supported-yet)

The [API reference](docs/api.md) lists every public item, variable, feature and error.

## Configuration

Set the project in `.env`, and a key if the application doesn't use [Application Default Credentials](#credentials):

```ini
GOOGLE_CLOUD_PROJECT=my-project
GOOGLE_CLOUD_KEY_FILE=/etc/secrets/my-project-key.json
```

[docs/api.md](docs/api.md#configuration) lists every variable, with its default and its `GcpConfig` field. `GcpConfig` is an ordinary [configuration section](https://laravel.com/rust/docs/configuration), so `with_config` can change any of it:

```rust
.with_config(|config, _env| {
    config.section_mut::<laravel_gcp::GcpConfig>().project = Some("my-project".into());
})
```

The credentials are loaded the first time a client is asked for, so an application that never calls Google Cloud never looks for them. A key file that can't be read, or isn't JSON, fails that call, saying which file but never what's in it. `GcpConfig`'s `Debug` output leaves out a key given as JSON.

## Credentials

The clients authenticate with the first of these that's there, which is Application Default Credentials' order with `GOOGLE_CLOUD_KEY_FILE` in front:

1. `GOOGLE_CLOUD_KEY_FILE`: a path, or the JSON itself, for a platform that holds secrets as variables.
2. `GOOGLE_APPLICATION_CREDENTIALS`: a path.
3. The login of `gcloud auth application-default login`, in `~/.config/gcloud/application_default_credentials.json`.
4. The metadata server: the attached service account on Cloud Run, Cloud Functions, App Engine and Compute Engine, and Workload Identity on GKE.

A key file can be a service account key, a user's login, an impersonated service account, or a workload identity federation config, for AWS, Azure, GitHub Actions or any OIDC provider ([key types](docs/api.md#key-types)). The credentials cache their token and refresh it before it expires, for every client together. For a call of your own, take a token from them:

```rust
let token = gcp.credentials().access_token().await?.token;
```

To check which credentials the application ends up with, run:

```sh
cargo run -- gcp:whoami
```

```text
Project: my-project
Principal: app@my-project.iam.gserviceaccount.com
```

It fetches a token first, so it fails when the credentials don't work. [docs/api.md](docs/api.md#the-gcpwhoami-command) says how it finds the principal.

## Getting a client

Ask `laravel_gcp` for a service's client, from anywhere in the application:

```rust
let secrets = laravel_gcp::secretmanager().await?;
let secret = secrets
    .access_secret_version()
    .set_name("projects/my-project/secrets/db-password/versions/latest")
    .send()
    .await?;
```

Or take the `Gcp` service as an argument of a handler, a command or a job:

```rust
use laravel::container::Inject;
use laravel_gcp::Gcp;
use laravel_gcp::pubsub::model::Message;

async fn ship(gcp: Inject<Gcp>) -> laravel::Result<()> {
    let topic = format!("projects/{}/topics/orders", gcp.project().unwrap_or_default());
    let publisher = gcp.pubsub_publisher().await?.publisher(topic).build();
    publisher.publish(Message::new().set_data("shipped")).await?;

    Ok(())
}
```

Each client is built once, the first time it's asked for, and later calls return a clone of it, which shares its connections and the cached token. A client that fails to build, such as for an endpoint that isn't a URL, is built again on the next call.

Each service's SDK crate is re-exported under its feature's name, so its types need no dependency of your own. `laravel_gcp::auth` and `laravel_gcp::gax` are `google-cloud-auth` and `google-cloud-gax`, for credentials, errors and retry policies:

```rust
use laravel_gcp::aiplatform::model::{Content, Part};
use laravel_gcp::storage::model::Object;
```

## Services

Each feature packages one Google Cloud service and compiles one SDK crate, so turn on only the ones you call:

| Feature | Service | Clients | Transport |
| --- | --- | --- | --- |
| `aiplatform` | Vertex AI, with Gemini | `aiplatform()`: `PredictionService` | HTTP/JSON, and gRPC for streaming |
| `asset` | Cloud Asset Inventory | `asset()`: `AssetService`, for searching resources and IAM policies | HTTP/JSON |
| `bigquery` | BigQuery | `bigquery()`: `JobService`, for queries | HTTP/JSON |
| `iam` | IAM | `iam()`: `Iam`, for roles, permissions and service accounts | HTTP/JSON |
| `kms` | Cloud KMS | `kms()`: `KeyManagementService` | HTTP/JSON |
| `logging` | Cloud Logging | `logging()`: `LoggingServiceV2` | HTTP/JSON, and gRPC for tailing |
| `pubsub` | Pub/Sub | `pubsub_publisher()`: `BasePublisher`, `pubsub_subscriber()`: `Subscriber` | gRPC |
| | | `pubsub_topic_admin()`: `TopicAdmin`, `pubsub_subscription_admin()`: `SubscriptionAdmin` | HTTP/JSON |
| `resourcemanager` | Resource Manager | `resourcemanager_projects()`: `Projects`, `resourcemanager_folders()`: `Folders`, `resourcemanager_organizations()`: `Organizations`, with their IAM policies | HTTP/JSON |
| `secretmanager` | Secret Manager | `secretmanager()`: `SecretManagerService` | HTTP/JSON |
| `storage` | Cloud Storage | `storage()`: `Storage`, for objects' data | HTTP/JSON, and gRPC for bidirectional reads |
| | | `storage_control()`: `StorageControl`, for buckets, listings and metadata | gRPC |
| `tasks` | Cloud Tasks | `tasks()`: `CloudTasks` | HTTP/JSON |
| `translation` | Cloud Translation | `translation()`: `TranslationService` | HTTP/JSON |

The IAM policies that `asset`, `iam` and `resourcemanager` take and return, such as `Binding`, are in `laravel_gcp::iam_policy`, which is `google-cloud-iam-v1`. Vertex AI has a Cargo feature for each of its services, and this crate turns on the one that serves predictions and Gemini. Turn on others in your own dependency on `google-cloud-aiplatform-v1`, and they're in `laravel_gcp::aiplatform` too. [docs/api.md](docs/api.md#features) has each feature's crate and what it compiles.

## A client of your own

Build a client of a service this crate doesn't package, or with settings of your own, from the shared credentials. Add its SDK crate without its default features:

```toml
google-cloud-speech-v2 = { version = "1", default-features = false }
```

Then pass `Gcp::configure` its builder, with the name of the service whose endpoint and emulator it takes, in a closure for `laravel_gcp::client`, or for `gcp.client`:

```rust
let speech = laravel_gcp::client(|gcp| {
    gcp.configure("speech", google_cloud_speech_v2::client::Speech::builder()).build()
})
.await?;
```

`configure` sets the shared credentials, the service's endpoint or emulator, and tracing, on any generated client's builder and on the Cloud Storage and Pub/Sub ones. It works for the other clients of a packaged crate too, such as `laravel_gcp::kms::client::Autokey`. A service whose name isn't a feature, such as `speech`, gets its endpoint from `endpoints` in `with_config`.

`configure` returns the builder, so set the rest there, such as a retry policy:

```rust
use laravel_gcp::gax::retry_policy::{Aip194Strict, RetryPolicyExt};
use laravel_gcp::kms::client::KeyManagementService;

let kms = gcp
    .client(|gcp| {
        gcp.configure("kms", KeyManagementService::builder())
            .with_retry_policy(Aip194Strict.with_attempt_limit(3))
            .build()
    })
    .await?;
```

`client` keeps one client of each type, whichever is built first, in the same place as the packaged methods, so `gcp.kms()` would return this client, or this would return `kms()`'s. Build it this way in one function that the application calls instead of `kms()`. For a second client of one type, such as Cloud Storage in a second project, build it from `configure` without `client`, and keep it yourself.

## A customer's service account

To act in a customer's Google Cloud organization with a service account key they gave you, such as one stored for each tenant, ask for that key's clients. They're the same clients as the application's, with the key's credentials and its project:

```rust
use laravel_gcp::Advise;
use laravel_gcp::iam_policy::model::Binding;

let customer = laravel_gcp::service_account(&tenant.gcp_key).await?; // the key's JSON
let projects = customer.resourcemanager_projects().await?;

let project = "projects/acme-prod";
let mut policy = projects.get_iam_policy().set_resource(project).send().await.advise()?;
policy.bindings.push(Binding::new().set_role("roles/viewer").set_members(["user:alice@acme.com"]));
projects.set_iam_policy().set_resource(project).set_policy(policy).send().await.advise()?;
```

Or start from the injected service, with `gcp.service_account(key)`.

- The same key returns the same clients, from any request or job, and its token is refreshed before it expires. They're kept under the key's SHA-256, never the key, and no `Debug` output holds it. Two keys never share clients, even for one account.
- `key` is a service account key's JSON, never a path. One that isn't JSON, is of another type, lacks a field or can't sign fails `service_account`, saying what to store instead, without quoting the key.
- Google checks the key at its first call, so a deleted or disabled key fails there. `.advise()` on a call's result puts what to do in front of the SDK's error: a new key, when Google refuses the credentials, or a role, when the account lacks a permission, which it names when Google does.
- The key's clients take the application's endpoints, emulators and tracing, so a test sends them to a server of its own, as [Testing](#testing) shows. `tests/service_account.rs` has Google's answers to copy.

## Local emulators

Point the clients at Google's Pub/Sub emulator and [fake-gcs-server](https://github.com/fsouza/fake-gcs-server) in `.env`:

```ini
PUBSUB_EMULATOR_HOST=localhost:8085
STORAGE_EMULATOR_HOST=localhost:4443
```

```sh
docker run -d -p 8085:8085 gcr.io/google.com/cloudsdktool/google-cloud-cli:emulators \
  gcloud beta emulators pubsub start --host-port=0.0.0.0:8085 --project=my-project
docker run -d -p 4443:4443 fsouza/fake-gcs-server -scheme http -port 4443 -public-host localhost:4443
```

- As with Google's tools, a host without a scheme is plain HTTP.
- A client of a service with an emulator sends to it without credentials, whatever its endpoint. Pub/Sub's gRPC clients and its HTTP admin clients both use the emulator.
- Cloud Storage's `storage_control()` speaks gRPC, which fake-gcs-server may not serve, so make the emulator's buckets with its JSON API, as `tests/emulators.rs` does.

## Signed URLs

`gcp.signer()` signs as the shared credentials, for Cloud Storage's signed URLs:

```rust
use laravel_gcp::storage::builder::storage::SignedUrlBuilder;

let url = SignedUrlBuilder::for_object("projects/_/buckets/invoices", "2026/42.pdf")
    .with_expiration(std::time::Duration::from_secs(15 * 60))
    .sign_with(gcp.signer().expect("credentials that can sign"))
    .await?;
```

- A service account key signs on this machine. An impersonated account and the metadata server's account sign through the IAM API, which needs the account to have the Service Account Token Creator role on itself.
- A user's `gcloud` login can't sign, so `signer()` is `None` for it.
- Don't log the URL: its query string is the signature. Laravel's HTTP client leaves query strings out of its spans and logs, should you send it there.

## Tracing

Turn on the SDK's own spans, for every client, in `.env`:

```ini
GOOGLE_CLOUD_RUST_LOGGING=true
```

Each call then has `info` spans, `client_request > http_request`, and `debug` spans that **hold the whole request and response**, such as a secret's payload, a KMS plaintext or a Gemini prompt. That's why the spans are off by default. This filter keeps the `info` spans and leaves out the SDK's `debug` ones:

```rust
use tracing::Level;
use tracing_subscriber::filter::filter_fn;

let google_cloud_info_only = filter_fn(|metadata| {
    !metadata.target().starts_with("google_cloud_") || *metadata.level() <= Level::INFO
});
```

It has to wrap the layers it filters, as in a subscriber your application installs itself:

```rust
tracing_subscriber::registry().with(google_cloud_info_only).with(layers)
```

Laravel Rust 0.4.0's own logger can't take the filter yet: `with_logging` adds a layer next to the exporter rather than around it, and the exporter takes every `debug` span. So with Laravel's OpenTelemetry exporter, keep `GOOGLE_CLOUD_RUST_LOGGING` off outside development. With the spans off, the SDK still sends the current trace context as `traceparent`, so Google's side of a call joins the application's trace. [docs/api.md](docs/api.md#tracing-and-redaction) has each span's attributes and what's redacted.

## Testing

`client::fake()` can't answer Google's clients, so give a test one of these instead:

- **A server of the test's own on `127.0.0.1`**, for an HTTP/JSON service, at `GOOGLE_CLOUD_ENDPOINT_<SERVICE>`. It answers with the JSON the service would send, and the test checks the request, as `tests/services.rs` does for each service.
- **An emulator**, for Pub/Sub and Cloud Storage, which the test's environment points at.
- **The SDK's mocks**, for a unit test of a function that takes a client: each generated client has `from_stub`, which takes a [`mockall`](https://docs.rs/mockall) mock of its `stub` trait. See Google's [mocking guide](https://docs.cloud.google.com/rust/mock-a-client).

Given this function:

```rust
async fn database_password() -> laravel::Result<String> {
    let secret = laravel_gcp::secretmanager()
        .await?
        .access_secret_version()
        .set_name("projects/my-project/secrets/db-password/versions/latest")
        .send()
        .await?;

    Ok(String::from_utf8_lossy(&secret.payload.unwrap_or_default().data).into_owned())
}
```

A test answers it from a server of its own, with `serve_once` from [`tests/common/mod.rs`](tests/common/mod.rs):

```rust
use laravel::testing::prelude::*;

#[laravel::test]
async fn reads_the_password() {
    let (endpoint, _server) = serve_once(200, r#"{"payload": {"data": "aHVudGVyMg=="}}"#);
    let app = configure().with_env("GOOGLE_CLOUD_ENDPOINT_SECRETMANAGER", endpoint).create();

    let password = app.scope(async || database_password().await.unwrap()).await;

    assert_eq!(password, "hunter2");
}
```

Give the test environment a throwaway service account key in `with_envs` in `src/testing.rs`, so the tests never reach your own credentials. The key signs its own tokens, so nothing leaves the machine. Make one with `openssl genpkey -algorithm RSA`, and put it in the key's JSON:

```rust
("GOOGLE_CLOUD_KEY_FILE", r#"{"type": "service_account", "client_email": "test@test.iam.gserviceaccount.com", "private_key": "-----BEGIN PRIVATE KEY-----\n...", "project_id": "test"}"#),
```

This crate's own tests reach no Google service: the unit tests sit next to their code, and each file in `tests/` says what it checks in its first lines. `tests/emulators.rs` runs against the Pub/Sub emulator and fake-gcs-server where `PUBSUB_EMULATOR_HOST` and `STORAGE_EMULATOR_HOST` are set, as in CI, and skips, saying so, where they aren't.

## Trying it against Google Cloud

To try the crate against real Google Cloud services:

1. In a project with billing, turn on the APIs of the services you call, such as `gcloud services enable secretmanager.googleapis.com pubsub.googleapis.com storage.googleapis.com`.
2. Make a service account with a role for each, such as Secret Manager Secret Accessor, Pub/Sub Editor, Storage Object Admin, Cloud KMS CryptoKey Encrypter/Decrypter, Cloud Tasks Viewer and Vertex AI User.
3. Get credentials for it: on Google Cloud, attach it to the service. On your machine, impersonate it from your login with `gcloud auth application-default login --impersonate-service-account=<email>`, or use a key, if your organization allows them.
4. Put `GOOGLE_CLOUD_PROJECT` in `.env`, and run `cargo run -- gcp:whoami` to check the account.

## Limits

Google's clients send with their own `reqwest` client and `tonic` channel, and no builder takes another, unlike the AWS SDK that laravel-aws sends through Laravel's HTTP client. So:

- `laravel::http::client::fake()` doesn't answer the SDK's requests. Test them as [Testing](#testing) says.
- They have no `http_client` span. Turn on [the SDK's own spans](#tracing) instead.
- The application's `before_sending` hooks never see them, so a hook can't add a header Google would reject, or send a token for another API to Google.
- In return, they work anywhere, including in a task started with `tokio::spawn`, and they stream request and response bodies.

## Not supported yet

- Sending the SDK's requests through Laravel's HTTP client, and so `client::fake()` and `http_client` spans for them ([Limits](#limits)).
- Firestore: `google-cloud-rust` has only `google-cloud-firestore-admin-v1`, no Firestore client, so `FIRESTORE_EMULATOR_HOST` has nothing to point.
- BigQuery's own client, `google-cloud-bigquery`, which is still 0.x and reads results with Arrow. The `bigquery` feature is the generated `google-cloud-bigquery-v2`, 1.x, whose `JobService::query` returns rows as JSON.
- Spanner, Bigtable and Datastore. Spanner's crate reads `SPANNER_EMULATOR_HOST` itself.
- The project from `gcloud config set project` or from the metadata server. Set `GOOGLE_CLOUD_PROJECT`, which Cloud Run and GKE don't set for you.
- `GOOGLE_CLOUD_QUOTA_PROJECT` for a key in `GOOGLE_CLOUD_KEY_FILE` or `GOOGLE_APPLICATION_CREDENTIALS`, a universe other than `googleapis.com`, and scopes other than `cloud-platform`.
- A filter for the SDK's `debug` spans in Laravel's own exporter, which Laravel Rust 0.4.0 can't wrap.

## License

MIT. See [LICENSE](LICENSE).
