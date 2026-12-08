# laravel-gcp

[Google Cloud client libraries for Rust](https://github.com/googleapis/google-cloud-rust) in [Laravel Rust](https://laravel.com/rust), the Google Cloud counterpart of [laravel-aws](https://github.com/riseno/laravel-aws). This crate packages the Google Cloud services an application calls most, and gives each one a client built from one shared set of credentials, read from the variables Google's own tools read: `laravel_gcp::storage().await?`. The credentials come from a key, a `gcloud` login or the metadata server, as Application Default Credentials find them, and each service can go to its own endpoint or its emulator.

Requires Rust 1.99 or newer and `laravel-rust` 0.2.0. It isn't on crates.io yet, so add it from git, with a feature for each [service](#services) you call:

```toml
laravel-gcp = { git = "https://github.com/riseno/laravel-gcp", features = ["storage", "pubsub"] }
```

Then register the provider in `src/app.rs`:

```rust
.with_providers(|providers| {
    providers.add(laravel_gcp::GcpServiceProvider);
})
```

## Configuration

| Variable | Default | What it sets |
| --- | --- | --- |
| `GOOGLE_CLOUD_KEY_FILE` | *none* | A credentials file, or its JSON itself, such as a service account key. It wins over `GOOGLE_APPLICATION_CREDENTIALS` |
| `GOOGLE_APPLICATION_CREDENTIALS` | *none* | The path of a credentials file, as Google's tools read it. Without either, [Application Default Credentials](#credentials) |
| `GOOGLE_CLOUD_PROJECT`, or `GCLOUD_PROJECT` | the key's `project_id` | The project, which `gcp.project()` returns |
| `GOOGLE_CLOUD_ENDPOINT_<SERVICE>`, such as `GOOGLE_CLOUD_ENDPOINT_AIPLATFORM` | the service's own | One service's endpoint, by the name of its feature, such as Vertex AI in one region |
| `PUBSUB_EMULATOR_HOST` | *none* | The [Pub/Sub emulator](#emulators), such as `localhost:8085` |
| `STORAGE_EMULATOR_HOST` | *none* | A Cloud Storage emulator, such as [fake-gcs-server](#emulators) |
| `GOOGLE_CLOUD_RUST_LOGGING` | `false` | The SDK's [spans](#tracing), as the SDK reads the variable itself |

`GcpConfig` is an ordinary [configuration section](https://laravel.com/rust/docs/configuration), so `with_config` can change any of it:

```rust
.with_config(|config, _env| {
    config.section_mut::<laravel_gcp::GcpConfig>().project = Some("my-project".into());
})
```

The credentials are loaded the first time a client is asked for, so an application that never calls Google Cloud never looks for them. A key file that can't be read, or isn't JSON, fails that call, saying which file, but never what's in it. `GcpConfig`'s `Debug` output leaves out a key given as JSON.

### Credentials

The clients authenticate with the first of these that's there, which is Application Default Credentials' order with `GOOGLE_CLOUD_KEY_FILE` in front:

1. `GOOGLE_CLOUD_KEY_FILE`: a path, or the JSON itself, for a platform that holds secrets as variables.
2. `GOOGLE_APPLICATION_CREDENTIALS`: a path.
3. The login of `gcloud auth application-default login`, in `~/.config/gcloud/application_default_credentials.json`.
4. The metadata server: the attached service account on Cloud Run, Cloud Functions, App Engine and Compute Engine, and Workload Identity on GKE.

A credentials file can be a service account key, a user's login (`authorized_user`), an impersonated service account, or a workload identity federation config (`external_account`), for AWS, Azure, GitHub Actions or any OIDC provider. `google-cloud-auth` caches the token and refreshes it before it expires, for every client together. Both variables are read from the application's environment, so `.env` and `with_env` set them too.

To check which credentials the application ends up with, run:

```sh
cargo run -- gcp:whoami
```

```text
Project: my-project
Principal: app@my-project.iam.gserviceaccount.com
```

It fetches a token first, so it fails when the credentials don't work. The principal of a service account key, an impersonated account or the metadata server is the account itself. A user's login, or a federated identity, asks Google's token info endpoint whose token it is, through Laravel's HTTP client, with the token in the body. A service account key signs its own token, so for one, `gcp:whoami` checks the key only on this machine: a deleted key shows up at the first call.

## Getting clients

Ask `laravel_gcp` for the service's client, from anywhere in the application:

```rust
let secrets = laravel_gcp::secretmanager().await?;
let secret = secrets
    .access_secret_version()
    .set_name("projects/my-project/secrets/db-password/versions/latest")
    .send()
    .await?;
```

Or take the `Gcp` service as an argument of a handler, a command or a job, and ask it:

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

Each client is built once, the first time it's asked for, and later calls return a clone of it. A client that fails to build, say for an endpoint that isn't a URL, is built again on the next call. Google's clients are cheap to clone, and every clone shares the connections and the cached token.

The service's SDK crate comes along under the same name, so its types need no dependency of your own:

```rust
use laravel_gcp::aiplatform::model::{Content, Part};
use laravel_gcp::storage::model::Object;
```

`laravel_gcp::auth` and `laravel_gcp::gax` are `google-cloud-auth` and `google-cloud-gax`, for credentials, errors and retry policies.

### Services

| Feature | Service | Clients | Transport |
| --- | --- | --- | --- |
| `aiplatform` | Vertex AI, with Gemini | `aiplatform()`: `PredictionService` | HTTP/JSON, and gRPC for streaming |
| `bigquery` | BigQuery | `bigquery()`: `JobService`, for queries | HTTP/JSON |
| `kms` | Cloud KMS | `kms()`: `KeyManagementService` | HTTP/JSON |
| `logging` | Cloud Logging | `logging()`: `LoggingServiceV2` | HTTP/JSON, and gRPC for tailing |
| `pubsub` | Pub/Sub | `pubsub_publisher()`: `BasePublisher` | gRPC |
| | | `pubsub_subscriber()`: `Subscriber` | gRPC |
| | | `pubsub_topic_admin()`: `TopicAdmin` | HTTP/JSON |
| | | `pubsub_subscription_admin()`: `SubscriptionAdmin` | HTTP/JSON |
| `secretmanager` | Secret Manager | `secretmanager()`: `SecretManagerService` | HTTP/JSON |
| `storage` | Cloud Storage | `storage()`: `Storage`, for objects' data | HTTP/JSON, and gRPC for bidirectional reads |
| | | `storage_control()`: `StorageControl`, for buckets, listings and metadata | gRPC |
| `tasks` | Cloud Tasks | `tasks()`: `CloudTasks` | HTTP/JSON |
| `translation` | Cloud Translation | `translation()`: `TranslationService` | HTTP/JSON |

Each client is a method of `Gcp`, such as `gcp.kms()`, and a helper, such as `laravel_gcp::kms()`. Each feature compiles one SDK crate, without its default features, which compile aws-lc: the clients use the `ring` TLS provider that Laravel installs when the application starts. Vertex AI has a Cargo feature for each of its services, and this crate turns on the one that serves predictions and Gemini. Turn on others in your own dependency on `google-cloud-aiplatform-v1`, and they're in `laravel_gcp::aiplatform` too.

All nine have the same API, which one macro generates. [docs.rs](https://docs.rs) would show all nine, which its rustdoc checks in 3.6 GiB of its 6 GiB, where laravel-aws's fourteen ran out. `Cargo.toml` names each feature for it, rather than all of them, so a new service is measured before docs.rs gets it.

For a client this crate doesn't package, add its SDK crate, without its default features, and pass `Gcp::configure` its builder, with the name of the service whose endpoint and emulator it takes:

```toml
google-cloud-speech-v2 = { version = "1", default-features = false }
```

```rust
let speech = laravel_gcp::client(|gcp| {
    gcp.configure("speech", google_cloud_speech_v2::client::Speech::builder()).build()
})
.await?;
```

The same works for the other clients of a packaged crate, such as `laravel_gcp::kms::client::Autokey`. `configure` takes any generated client's builder, and the Cloud Storage and Pub/Sub ones: it sets the shared credentials, the service's endpoint or emulator, and tracing. A service whose name isn't a feature, such as `speech`, gets its endpoint from `endpoints` in `with_config`.

### One service's settings

Build that service's client from `configure`, which returns its builder, and set the rest there:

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

`gcp.kms()` returns whichever KMS client was built first, so build it this way in one function that the application calls instead. For a second client of the same service, such as Cloud Storage in a second project, build it from `configure` without `client`, and keep it yourself.

## Emulators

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

As with Google's tools, a host without a scheme is plain HTTP, and the clients of a service with an emulator send to it without credentials, whatever its endpoint. Both Pub/Sub's gRPC clients and its HTTP admin clients use the emulator. Cloud Storage's `storage_control()` speaks gRPC, which fake-gcs-server may not serve, so make the emulator's buckets with its JSON API, as `tests/emulators.rs` does.

## Signed URLs

`gcp.signer()` signs as the shared credentials, for Cloud Storage's signed URLs:

```rust
use laravel_gcp::storage::builder::storage::SignedUrlBuilder;

let url = SignedUrlBuilder::for_object("projects/_/buckets/invoices", "2026/42.pdf")
    .with_expiration(std::time::Duration::from_secs(15 * 60))
    .sign_with(gcp.signer().expect("credentials that can sign"))
    .await?;
```

A service account key signs on this machine, and an impersonated account and the metadata server's account through the IAM API, which needs the account to have the Service Account Token Creator role on itself. A user's `gcloud` login can't sign, so `signer()` is `None` for it. Don't log the URL: its query string is the signature. Laravel's HTTP client leaves query strings out of its spans and logs, should you send it there.

## The SDK's transports

laravel-aws sends every AWS request through Laravel's HTTP client, because the AWS SDK takes an HTTP client of the application's. Google's clients don't: `google-cloud-gax-internal` builds its own `reqwest` client for HTTP/JSON services and its own `tonic` channel for gRPC ones, and no builder takes another. So, whichever the service:

- `laravel::http::client::fake()` doesn't answer the SDK's requests. Test them as [Testing](#testing) says.
- They have no `http_client` span. Turn on [the SDK's own spans](#tracing) instead.
- They work anywhere, including in a task started with `tokio::spawn`, outside the application, and stream request and response bodies.
- The application's `before_sending` hooks never see them, so a hook can't add a header Google would reject, or send a token for another API to Google.

`gcp:whoami`'s token info lookup is this crate's own request, so it does go through Laravel's HTTP client, with its `http_client` span, and `client::fake()` answers it.

## Tracing

`GOOGLE_CLOUD_RUST_LOGGING=true` turns on the SDK's spans, for every client:

- An `info` span for each call, `client_request`, with the `rpc.method`, `gcp.client.service` and `gcp.resource.destination.id` attributes, and an `info` span for each attempt inside it, `http_request` or gRPC's, with the method, the URL template and the status. Signatures in URLs are redacted.
- A `debug` span for each call, named after its method, such as `access_secret_version`, and a `debug` event with its result. **These hold the whole request and response**, such as a secret's payload, a KMS plaintext or a Gemini prompt.

The credentials' `Debug` output leaves out tokens and keys, and `tests/leaks.rs` checks that no token, refresh token, client secret or key reaches a span or a log line, at any level. But the `debug` spans do hold the data, which is why the spans are off by default. This filter keeps each call's `info` spans and leaves out the SDK's `debug` ones:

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

A call's spans are then `client_request > http_request`, as `tests/tracing.rs` checks. Laravel Rust 0.2.0's own logger can't take the filter yet: `with_logging` adds a layer next to the exporter rather than around it, and the exporter takes every `debug` span. So with Laravel's OpenTelemetry exporter, keep `GOOGLE_CLOUD_RUST_LOGGING` off outside development.

With the spans off, the SDK still sends the current span's trace context, as `traceparent`, on each request, so Google's side of a call can join the application's trace.

## Testing

`client::fake()` can't answer Google's clients, so give a test one of these instead:

- **A server of the test's own on `127.0.0.1`**, for an HTTP/JSON service, at `GOOGLE_CLOUD_ENDPOINT_<SERVICE>`. It answers with the JSON the service would send, and the test checks the request, as `tests/services.rs` does for each service.
- **An emulator**, for Pub/Sub and Cloud Storage, which the test's environment points at.
- **The SDK's mocks**, for a unit test of a function that takes a client: each generated client has `from_stub`, which takes a [`mockall`](https://docs.rs/mockall) mock of its `stub` trait. See Google's [mocking guide](https://docs.cloud.google.com/rust/mock-a-client).

```rust
use laravel::testing::prelude::*;

#[laravel::test]
async fn reads_the_password() {
    let (url, server) = serve_once(200, r#"{"payload": {"data": "aHVudGVyMg=="}}"#);
    let app = configure().with_env("GOOGLE_CLOUD_ENDPOINT_SECRETMANAGER", url).create();

    let password = app.scope(async || database_password().await.unwrap()).await;

    assert_eq!(password, "hunter2");
}
```

`serve_once` is in [`tests/common/mod.rs`](tests/common/mod.rs). Give the test environment a throwaway service account key in `with_envs` in `src/testing.rs`, so the tests never reach your own credentials. The key signs its own tokens, so nothing leaves the machine. Make one with `openssl genpkey -algorithm RSA`, and put it in the key's JSON:

```rust
("GOOGLE_CLOUD_KEY_FILE", r#"{"type": "service_account", "client_email": "test@test.iam.gserviceaccount.com", "private_key": "-----BEGIN PRIVATE KEY-----\n...", "project_id": "test"}"#),
```

This crate's unit tests sit next to the code they test: the variables and their order, the key files and their types, the client cache, and a client of every packaged service. `tests/services.rs` makes a call of each HTTP/JSON client against a server on `127.0.0.1`, checking the path, the service account's self-signed token and the decoded answer, sends Pub/Sub's and Cloud Storage's calls to their emulators without credentials, and signs a Cloud Storage URL. `tests/whoami.rs` runs `gcp:whoami` for a service account key, for a user's login whose token info `client::fake()` answers, and when Google refuses the token or the login. `tests/tracing.rs` checks the spans through the filter above, and `tests/leaks.rs` reads every span and log line of those calls. `tests/emulators.rs` publishes and receives through the Pub/Sub emulator, and writes and reads an object through fake-gcs-server. CI starts both, and the tests skip, saying so, where nothing answers. Nothing in them reaches Google.

## A test against Google Cloud

The tests reach no Google service. To try the crate against the real thing, you need:

1. A project with billing, and the APIs of the services you call turned on, such as `gcloud services enable secretmanager.googleapis.com pubsub.googleapis.com storage.googleapis.com`.
2. A service account with a role for each, such as Secret Manager Secret Accessor, Pub/Sub Editor, Storage Object Admin, Cloud KMS CryptoKey Encrypter/Decrypter, Cloud Tasks Viewer and Vertex AI User.
3. Credentials for it: on Google Cloud, attach it to the service. On your machine, impersonate it from your login with `gcloud auth application-default login --impersonate-service-account=<email>`, or use a key, if your organization allows them.
4. `GOOGLE_CLOUD_PROJECT` in `.env`, and `cargo run -- gcp:whoami` to check the account.

## What's reused from Laravel Rust

- **The configuration, container and console**: a derived `Section`, a singleton, and a `#[command]`.
- **Laravel's HTTP client** (`laravel::http::client`), for `gcp:whoami`'s token info lookup, with a `Client::new()` of this crate's own, so the application's `before_sending` hooks never see the token.
- **Laravel's TLS provider**: Laravel installs `ring` as the process's rustls provider when the application starts, and Google's clients, without their default features, use it.

## Not supported yet

- Sending the SDK's requests through Laravel's HTTP client, and so `client::fake()` and the `http_client` span for them: `google-cloud-rust` takes no other transport.
- Firestore: `google-cloud-rust` has no Firestore client yet, only `google-cloud-firestore-admin-v1`, so `FIRESTORE_EMULATOR_HOST` has nothing to point.
- BigQuery's own client, `google-cloud-bigquery`, which is still 0.x and reads results with Arrow. The `bigquery` feature is the generated `google-cloud-bigquery-v2`, 1.x, whose `JobService::query` returns rows as JSON.
- The project from `gcloud config set project` or from the metadata server. Set `GOOGLE_CLOUD_PROJECT`, which Cloud Run and GKE don't set for you.
- `GOOGLE_CLOUD_QUOTA_PROJECT` for a key given in `GOOGLE_CLOUD_KEY_FILE` or `GOOGLE_APPLICATION_CREDENTIALS`, a universe other than `googleapis.com`, and scopes other than `cloud-platform`.
- Spanner, Bigtable and Datastore. Spanner's crate reads `SPANNER_EMULATOR_HOST` itself.
- A filter for the SDK's `debug` spans in Laravel's own exporter, which Laravel Rust 0.2.0 can't wrap.

## License

MIT. See [LICENSE](LICENSE).
